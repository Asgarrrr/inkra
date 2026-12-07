//! Random call sequences on both backends: after every call the same answer and the same tree.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};

use futures::executor::block_on;
use inkra_vault::mem_fs::MemFs;
use inkra_vault::{FileIdentity, Fs, Kind, MAX_TEXT_BYTES, New, RealFs, VaultError};
use proptest::prelude::*;

use crate::{TempDir, absent};

/// Notes, folders, and names under a note: every lookup cell is a few calls away.
const PATHS: [&str; 6] = ["a.md", "f", "f/b.md", "f/g", "a.md/x", "f/g/c.md"];

/// Every `Fs` call but `trash` and `watch`. `read_bytes` reads with a cap no folder's size
/// passes: `MemFs` does not model a folder's size.
#[derive(Debug, Clone, Copy)]
enum Call {
    CreateNote(usize),
    CreateDir(usize),
    CreateParents(usize),
    /// With the stamp `load` reports, or `absent` when the load fails.
    Save(usize),
    /// With `absent`: a conflict when a file is there.
    SaveStale(usize),
    Load(usize),
    ReadBytes(usize),
    ReplaceBytes(usize),
    Rename(usize, usize),
    RemoveFile(usize),
    ReadDir(usize),
    CheckDir(usize),
    ListFiles(usize),
}

fn call() -> impl Strategy<Value = Call> {
    let path = || 0..PATHS.len();
    let on_one_path = prop_oneof![
        path().prop_map(Call::CreateNote),
        path().prop_map(Call::CreateDir),
        path().prop_map(Call::CreateParents),
        path().prop_map(Call::Save),
        path().prop_map(Call::SaveStale),
        path().prop_map(Call::Load),
        path().prop_map(Call::ReadBytes),
        path().prop_map(Call::ReplaceBytes),
        path().prop_map(Call::RemoveFile),
        path().prop_map(Call::ReadDir),
        path().prop_map(Call::CheckDir),
        path().prop_map(Call::ListFiles),
    ];
    // A rename has two paths, so a quarter of the calls: most moves meet a taken or bad name.
    prop_oneof![
        3 => on_one_path,
        1 => (path(), path()).prop_map(|(from, to)| Call::Rename(from, to)),
    ]
}

/// A node as `read_dir` lists it, bytes read for a file.
struct Node {
    kind: Kind,
    bytes: Option<Vec<u8>>,
    identity: FileIdentity,
}

/// Every node under `root`, walked through `Fs`.
fn walk(fs: &dyn Fs, root: &Path) -> BTreeMap<PathBuf, Node> {
    let mut nodes = BTreeMap::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in block_on(fs.read_dir(&folder)).expect("read_dir of a listed folder") {
            assert_eq!(
                entry.path.parent(),
                Some(folder.as_path()),
                "listed outside its folder"
            );
            let bytes = entry.kind.is_file().then(|| {
                block_on(fs.read_bytes(&entry.path, u64::MAX)).expect("read_bytes of a listed file")
            });
            if entry.kind == Kind::Dir {
                folders.push(entry.path.clone());
            }
            let (kind, identity) = (entry.kind, entry.identity);
            nodes.insert(
                entry.path,
                Node {
                    kind,
                    bytes,
                    identity,
                },
            );
        }
    }
    nodes
}

/// `path` below `root`, a temp or a conflict copy by role: their names carry a counter or a clock.
fn role(root: &Path, path: &Path) -> String {
    let relative = path.strip_prefix(root).unwrap_or(path).to_string_lossy();
    if let Some((note, _)) = relative.split_once(".inkra-") {
        return format!("{note} (temp)");
    }
    if let Some((stem, _)) = relative.split_once(" (conflict ") {
        return format!("{stem} (conflict).md");
    }
    relative.into_owned()
}

fn failed(root: &Path, error: &VaultError) -> String {
    match error {
        VaultError::Io { path, source } => format!("{:?} at {}", source.kind(), role(root, path)),
        VaultError::NotUtf8 { path } => format!("NotUtf8 at {}", role(root, path)),
        VaultError::Unwritten {
            preserved, source, ..
        } => format!(
            "{}, kept at {}",
            failed(root, source),
            role(root, preserved)
        ),
    }
}

/// What one call answered, and the identity it reported for a path.
fn answer(
    fs: &dyn Fs,
    root: &Path,
    call: Call,
    step: usize,
) -> (String, Option<(PathBuf, FileIdentity)>) {
    let at = |index: usize| root.join(PATHS[index]);
    let text = format!("text {step}");
    let reply = |result: inkra_vault::Result<(String, Option<(PathBuf, FileIdentity)>)>| {
        result.unwrap_or_else(|error| (failed(root, &error), None))
    };
    let done = |result: inkra_vault::Result<()>| reply(result.map(|()| ("done".to_owned(), None)));
    let created = |i: usize, new: New| {
        let identity = block_on(fs.create(&at(i), new));
        reply(identity.map(|identity| ("created".to_owned(), Some((at(i), identity)))))
    };
    match call {
        Call::CreateNote(i) => created(i, New::Note),
        Call::CreateDir(i) => created(i, New::Dir),
        Call::CreateParents(i) => done(block_on(fs.create_parents(&at(i)))),
        Call::Save(i) | Call::SaveStale(i) => {
            let fresh = block_on(fs.load(&at(i))).map(|loaded| loaded.stamp);
            let stamp = match (call, fresh) {
                (Call::Save(_), Ok(stamp)) => stamp,
                _ => absent(),
            };
            reply(block_on(fs.save(&at(i), &text, stamp)).map(|saved| {
                let preserved = saved.preserved.map(|copy| role(root, &copy));
                let answer = format!("saved, preserved {preserved:?}");
                (answer, Some((at(i), saved.identity)))
            }))
        }
        Call::Load(i) => reply(block_on(fs.load(&at(i))).map(|loaded| {
            let answer = format!("loaded {:?}, {} bytes", loaded.text, loaded.stamp.size);
            (answer, Some((at(i), loaded.identity)))
        })),
        Call::ReadBytes(i) => reply(
            block_on(fs.read_bytes(&at(i), MAX_TEXT_BYTES))
                .map(|bytes| (format!("read {bytes:?}"), None)),
        ),
        Call::ReplaceBytes(i) => done(block_on(fs.replace_bytes(&at(i), text.as_bytes()))),
        Call::Rename(from, to) => done(block_on(fs.rename(&at(from), &at(to)))),
        Call::RemoveFile(i) => done(block_on(fs.remove_file(&at(i)))),
        // As sets: `read_dir` lists in no order.
        Call::ReadDir(i) => reply(block_on(fs.read_dir(&at(i))).map(|entries| {
            let listed: BTreeSet<_> = entries
                .iter()
                .map(|entry| {
                    let size = entry.kind.is_file().then_some(entry.size);
                    (role(root, &entry.path), format!("{:?}", entry.kind), size)
                })
                .collect();
            (format!("listed {listed:?}"), None)
        })),
        Call::CheckDir(i) => done(block_on(fs.check_dir(&at(i)))),
        Call::ListFiles(i) => reply(block_on(fs.list_files(&at(i))).map(|files| {
            let files: Vec<_> = files.iter().map(|file| role(root, file)).collect();
            (format!("files {files:?}"), None)
        })),
    }
}

/// One call's trace: its answer, whether the identity it reported is the one listed after, the
/// tree after it, and the paths that kept their identity across it.
fn step(
    fs: &dyn Fs,
    root: &Path,
    call: Call,
    step: usize,
) -> (String, Option<bool>, Vec<String>, Vec<String>) {
    let before = walk(fs, root);
    let (answer, reported) = answer(fs, root, call, step);
    let after = walk(fs, root);
    let reported_is_listed = reported
        .map(|(path, identity)| after.get(&path).map(|node| node.identity) == Some(identity));
    let mut tree: Vec<String> = after
        .iter()
        .map(|(path, node)| format!("{} {:?} {:?}", role(root, path), node.kind, node.bytes))
        .collect();
    tree.sort();
    let mut kept: Vec<String> = after
        .iter()
        .filter(|(path, node)| {
            before
                .get(*path)
                .is_some_and(|old| old.identity == node.identity)
        })
        .map(|(path, _)| role(root, path))
        .collect();
    kept.sort();
    let identities: HashSet<_> = after.values().map(|node| node.identity).collect();
    assert_eq!(
        identities.len(),
        after.len(),
        "two live nodes share an identity: {tree:?}"
    );
    (answer, reported_is_listed, tree, kept)
}

/// `a.md`, folder `f`, `f/b.md`, made through `fs` alone.
fn seed(fs: &dyn Fs, root: &Path) {
    block_on(fs.save(&root.join("a.md"), "hi", absent())).expect("save a.md");
    block_on(fs.create(&root.join("f"), New::Dir)).expect("create f");
    block_on(fs.save(&root.join("f/b.md"), "bee", absent())).expect("save f/b.md");
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 1024, ..ProptestConfig::default() })]

    /// Each rule in this suite pins one call; this pins their sequences, where a fake drifts
    /// unseen. Two live nodes never share an identity, on either backend.
    #[test]
    fn both_backends_answer_every_call_sequence_alike(
        seeded in any::<bool>(),
        calls in prop::collection::vec(call(), 1..9),
    ) {
        let dir = TempDir::new("rule-differential");
        let mem = MemFs::new();
        mem.insert_dir("/vault");
        let backends: [(&dyn Fs, &Path); 2] = [(&RealFs, &dir.0), (&mem, Path::new("/vault"))];
        if seeded {
            for (fs, root) in backends {
                seed(fs, root);
            }
        }
        for (index, &call) in calls.iter().enumerate() {
            let [real, fake] = backends.map(|(fs, root)| step(fs, root, call, index));
            prop_assert_eq!(real, fake, "call {}: {:?}", index, call);
        }
    }
}
