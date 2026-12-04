//! An identity is never minted again: not one a fixture gave, not one a removed file held.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use futures::FutureExt as _;
use futures::executor::block_on;
use futures::future::BoxFuture;
use proptest::prelude::*;

use super::MemFs;
use crate::fs::{FileIdentity, Fs, New, Result, Stamp};

pub(super) const ROOT: &str = "/vault";
pub(super) const NAMES: [&str; 5] = ["a.md", "b.md", "f", "f/c.md", "f/g"];
/// The fake's device, the one every mint is on (vault spec, `MemFs`).
const DEVICE: u64 = 1;

/// Every live node's identity, walked from the root through `Fs`.
fn live(fs: &MemFs) -> BTreeMap<PathBuf, FileIdentity> {
    let mut nodes = BTreeMap::new();
    let mut folders = vec![PathBuf::from(ROOT)];
    while let Some(folder) = folders.pop() {
        for entry in block_on(fs.read_dir(&folder)).unwrap_or_default() {
            assert_eq!(
                entry.path.parent(),
                Some(folder.as_path()),
                "listed outside its folder"
            );
            if !entry.kind.is_file() {
                folders.push(entry.path.clone());
            }
            nodes.insert(entry.path, entry.identity);
        }
    }
    nodes
}

pub(super) fn at(name: usize) -> PathBuf {
    Path::new(ROOT).join(NAMES[name])
}

/// A fixture's inode, on the fake's device or another: a mint must step past the first.
fn given() -> impl Strategy<Value = FileIdentity> {
    (prop::sample::select(vec![DEVICE, 7]), 1u64..24)
        .prop_map(|(device, inode)| FileIdentity { device, inode })
}

#[derive(Debug, Clone)]
pub(super) enum Insert {
    File(usize),
    Given(usize, FileIdentity),
    Dir(usize),
}

fn insert() -> impl Strategy<Value = Insert> {
    prop_oneof![
        (0..NAMES.len()).prop_map(Insert::File),
        (0..NAMES.len(), given()).prop_map(|(name, identity)| Insert::Given(name, identity)),
        (0..NAMES.len()).prop_map(Insert::Dir),
    ]
}

/// A fixture or an `Fs` call that can change the tree.
#[derive(Debug, Clone)]
pub(super) enum Op {
    Insert(Insert),
    Remove(usize),
    HardLink(usize, usize),
    Create(usize, bool),
    Save(usize),
    ReplaceBytes(usize),
    Rename(usize, usize),
    RemoveFile(usize),
    Trash(usize),
}

pub(super) fn op() -> impl Strategy<Value = Op> {
    let name = || 0..NAMES.len();
    prop_oneof![
        insert().prop_map(Op::Insert),
        name().prop_map(Op::Remove),
        (name(), name()).prop_map(|(from, to)| Op::HardLink(from, to)),
        (name(), any::<bool>()).prop_map(|(name, note)| Op::Create(name, note)),
        name().prop_map(Op::Save),
        name().prop_map(Op::ReplaceBytes),
        (name(), name()).prop_map(|(from, to)| Op::Rename(from, to)),
        name().prop_map(Op::RemoveFile),
        name().prop_map(Op::Trash),
    ]
}

/// Runs `insert` where the disk allows it: a fixture panics on a disk that cannot exist.
fn run_insert(fs: &MemFs, insert: &Insert, seen: &HashSet<FileIdentity>) {
    let free_or_file = |name| block_on(fs.read_dir(&at(name))).is_err() && fits(fs, name);
    match *insert {
        Insert::File(name) if free_or_file(name) => fs.insert_file(at(name), "text"),
        // A fixture that hands back a known identity makes a link on purpose: not this property.
        Insert::Given(name, identity) if free_or_file(name) && !seen.contains(&identity) => {
            fs.insert_file_with_identity(at(name), "given", identity);
        }
        Insert::Dir(name) if fs.read_to_string(&at(name)).is_none() && fits(fs, name) => {
            fs.insert_dir(at(name));
        }
        _ => {}
    }
}

/// Whether nothing above `name` is a file.
fn fits(fs: &MemFs, name: usize) -> bool {
    at(name)
        .ancestors()
        .skip(1)
        .all(|ancestor| fs.read_to_string(ancestor).is_none())
}

pub(super) fn run(
    fs: &MemFs,
    op: &Op,
    seen: &HashSet<FileIdentity>,
    linked: &mut HashSet<FileIdentity>,
) {
    if let Some(call) = writer(fs, op) {
        let _ = block_on(call);
        return;
    }
    match *op {
        Op::Insert(ref insert) => run_insert(fs, insert, seen),
        Op::Remove(name) => fs.remove(&at(name)),
        Op::HardLink(from, to) => {
            let free =
                block_on(fs.read_dir(&at(to))).is_err() && fs.read_to_string(&at(to)).is_none();
            if fs.read_to_string(&at(from)).is_some() && free && fits(fs, to) {
                fs.hard_link(&at(from), at(to));
                linked.extend(live(fs).get(&at(to)).copied());
            }
        }
        Op::Create(..)
        | Op::Save(_)
        | Op::ReplaceBytes(_)
        | Op::Rename(..)
        | Op::RemoveFile(_)
        | Op::Trash(_) => {}
    }
}

/// The `Fs` call `op` makes, not yet run: a save's stamp is loaded first. `None` for a fixture.
pub(super) fn writer<'a>(fs: &'a MemFs, op: &Op) -> Option<BoxFuture<'a, Result<()>>> {
    Some(match *op {
        Op::Insert(_) | Op::Remove(_) | Op::HardLink(..) => return None,
        Op::Create(name, note) => {
            let (path, new) = (at(name), if note { New::Note } else { New::Dir });
            async move { fs.create(&path, new).await.map(drop) }.boxed()
        }
        Op::Save(name) => {
            let path = at(name);
            let stamp = block_on(fs.load(&path)).map_or(absent(), |loaded| loaded.stamp);
            async move { fs.save(&path, "saved", stamp).await.map(drop) }.boxed()
        }
        Op::ReplaceBytes(name) => {
            let path = at(name);
            async move { fs.replace_bytes(&path, b"replaced").await }.boxed()
        }
        Op::Rename(from, to) => {
            let (from, to) = (at(from), at(to));
            async move { fs.rename(&from, &to).await }.boxed()
        }
        Op::RemoveFile(name) => {
            let path = at(name);
            async move { fs.remove_file(&path).await }.boxed()
        }
        Op::Trash(name) => {
            let path = at(name);
            async move { fs.trash(&path).await }.boxed()
        }
    })
}

pub(super) fn absent() -> Stamp {
    Stamp {
        mtime: crate::fs::Mtime(std::time::SystemTime::UNIX_EPOCH),
        size: 0,
    }
}

proptest! {
    #[test]
    fn a_given_identity_is_never_minted_again(inserts in prop::collection::vec(insert(), 1..24)) {
        let fs = MemFs::new();
        fs.insert_dir(ROOT);
        let mut seen: HashSet<FileIdentity> = live(&fs).into_values().collect();
        for insert in &inserts {
            let before: HashSet<FileIdentity> = live(&fs).into_values().collect();
            run_insert(&fs, insert, &seen);
            let given = match insert {
                Insert::Given(_, identity) => Some(*identity),
                Insert::File(_) | Insert::Dir(_) => None,
            };
            for identity in live(&fs).into_values() {
                let minted = !before.contains(&identity) && Some(identity) != given;
                prop_assert!(!(minted && seen.contains(&identity)), "{identity:?} minted again");
                prop_assert!(!minted || identity.device == DEVICE, "{identity:?} minted off the fake's device");
                seen.insert(identity);
            }
        }
    }

    /// The kernel may reuse a freed inode, so only the first half holds on `RealFs` too.
    #[test]
    fn live_nodes_share_an_identity_only_through_a_link_and_a_gone_one_never_returns(
        ops in prop::collection::vec(op(), 1..32),
    ) {
        let fs = MemFs::new();
        fs.insert_dir(ROOT);
        let mut seen: HashSet<FileIdentity> = HashSet::new();
        let (mut gone, mut linked): (HashSet<FileIdentity>, _) = (HashSet::new(), HashSet::new());
        let mut before = live(&fs);
        seen.extend(before.values().copied());
        for op in &ops {
            run(&fs, op, &seen, &mut linked);
            let after = live(&fs);
            let mut holders: HashMap<FileIdentity, usize> = HashMap::new();
            for identity in after.values() {
                *holders.entry(*identity).or_default() += 1;
            }
            for (identity, count) in &holders {
                prop_assert!(*count == 1 || linked.contains(identity), "{identity:?} held {count} times");
                prop_assert!(!gone.contains(identity), "{identity:?} came back");
            }
            gone.extend(before.values().filter(|identity| !holders.contains_key(identity)));
            seen.extend(after.values().copied());
            before = after;
        }
    }
}
