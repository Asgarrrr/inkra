//! A write `MemFs` answers with `Err` leaves the fake as it was: one rule over every writer and every
//! injected fault, where a table of refusal points misses the next writer.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::io::ErrorKind;
use std::path::PathBuf;

use futures::FutureExt as _;
use futures::executor::block_on;
use futures::future::BoxFuture;
use proptest::prelude::*;
use proptest::test_runner::TestCaseError;

use super::identity_tests::{NAMES, Op, ROOT, absent, at, op, run, writer};
use super::tree::{Node, Slot, Tree};
use super::{MemFs, State};
use crate::fs::{Fs, Result, VaultError};

/// Every fault a writer reads. `make_unreadable` and `make_unwatchable` refuse a read and a watch,
/// never a write; a gate parks a call and refuses none.
#[derive(Debug, Clone, Copy)]
enum Fault {
    Unwritable,
    Uncreatable,
    Untrashable,
    FailSaves(u32),
    FailSavesAfterPreserve(u32),
    FailReplaces(u32),
    FailRemoves(u32),
}

fn fault() -> impl Strategy<Value = Fault> {
    let count = || 1u32..3;
    prop_oneof![
        Just(Fault::Unwritable),
        Just(Fault::Uncreatable),
        Just(Fault::Untrashable),
        count().prop_map(Fault::FailSaves),
        count().prop_map(Fault::FailSavesAfterPreserve),
        count().prop_map(Fault::FailReplaces),
        count().prop_map(Fault::FailRemoves),
    ]
}

fn inject(fs: &MemFs, fault: Fault, name: usize) {
    let (path, kind) = (at(name), ErrorKind::Interrupted);
    match fault {
        Fault::Unwritable => fs.make_unwritable(path),
        Fault::Uncreatable => fs.make_uncreatable(path),
        Fault::Untrashable => fs.make_untrashable(path),
        Fault::FailSaves(count) => fs.fail_next_saves(path, count, kind),
        Fault::FailSavesAfterPreserve(count) => {
            fs.fail_next_saves_after_preserve(path, count, kind);
        }
        Fault::FailReplaces(count) => fs.fail_next_replaces(path, count, kind),
        Fault::FailRemoves(count) => fs.fail_next_removes(path, count, kind),
    }
}

/// The identity property's ops, the two writers it does not draw, and a fault.
#[derive(Debug, Clone)]
enum Step {
    Op(Op),
    CreateParents(usize),
    /// A save whose stamp is never the file's: a conflict wherever a file is.
    SaveStale(usize),
    Fault(Fault, usize),
}

fn step() -> impl Strategy<Value = Step> {
    let name = || 0..NAMES.len();
    prop_oneof![
        4 => op().prop_map(Step::Op),
        1 => name().prop_map(Step::CreateParents),
        1 => name().prop_map(Step::SaveStale),
        2 => (fault(), name()).prop_map(|(fault, name)| Step::Fault(fault, name)),
    ]
}

/// The writer `step` calls, not yet run; a fixture or a fault runs at once and answers `None`.
fn call<'a>(fs: &'a MemFs, step: &Step) -> Option<BoxFuture<'a, Result<()>>> {
    match *step {
        Step::Op(ref op) => {
            let call = writer(fs, op);
            if call.is_none() {
                run(fs, op, &HashSet::new(), &mut HashSet::new());
            }
            call
        }
        Step::CreateParents(name) => {
            let path = at(name);
            Some(async move { fs.create_parents(&path).await }.boxed())
        }
        Step::SaveStale(name) => {
            let path = at(name);
            Some(async move { fs.save(&path, "stale", absent()).await.map(drop) }.boxed())
        }
        Step::Fault(fault, name) => {
            inject(fs, fault, name);
            None
        }
    }
}

type Failing = BTreeMap<PathBuf, (u32, ErrorKind)>;

/// Everything `State` holds, as a value: a gate by its path, a watch by its count.
#[derive(Clone, Debug, PartialEq)]
struct Snapshot {
    tree: Tree,
    last_inode: u64,
    clock: u64,
    trashed: BTreeMap<PathBuf, Node>,
    refusing: BTreeMap<&'static str, BTreeSet<PathBuf>>,
    failing: BTreeMap<&'static str, Failing>,
    gates: BTreeMap<&'static str, BTreeSet<PathBuf>>,
    started: BTreeMap<&'static str, BTreeMap<PathBuf, usize>>,
    watches: usize,
}

fn keys<V>(map: &BTreeMap<PathBuf, V>) -> BTreeSet<PathBuf> {
    map.keys().cloned().collect()
}

impl Snapshot {
    fn of(fs: &MemFs) -> Self {
        let state = fs.state();
        // No `..`: a field added to `State` stops this compiling until the snapshot holds it.
        let State {
            tree,
            last_inode,
            unreadable,
            unwritable,
            clock,
            uncreatable,
            blocked_loads,
            held_loads,
            blocked_read_bytes,
            blocked_saves,
            blocked_replaces,
            blocked_creates,
            untrashable,
            trashed,
            loads,
            reads,
            blocked_read_dirs,
            blocked_after_saves,
            blocked_after_renames,
            read_dirs,
            watches,
            unwatchable,
            failing_saves,
            failing_after_preserve,
            failing_replaces,
            failing_removes,
        } = &*state;
        Self {
            tree: tree.clone(),
            last_inode: *last_inode,
            clock: *clock,
            trashed: trashed.clone(),
            refusing: BTreeMap::from([
                ("unreadable", unreadable.clone()),
                ("unwritable", unwritable.clone()),
                ("uncreatable", uncreatable.clone()),
                ("untrashable", untrashable.clone()),
                ("unwatchable", unwatchable.clone()),
            ]),
            failing: BTreeMap::from([
                ("failing_saves", failing_saves.clone()),
                ("failing_after_preserve", failing_after_preserve.clone()),
                ("failing_replaces", failing_replaces.clone()),
                ("failing_removes", failing_removes.clone()),
            ]),
            gates: BTreeMap::from([
                ("blocked_loads", keys(blocked_loads)),
                ("held_loads", keys(held_loads)),
                ("blocked_read_bytes", keys(blocked_read_bytes)),
                ("blocked_saves", keys(blocked_saves)),
                ("blocked_replaces", keys(blocked_replaces)),
                ("blocked_creates", keys(blocked_creates)),
                ("blocked_read_dirs", keys(blocked_read_dirs)),
                ("blocked_after_saves", keys(blocked_after_saves)),
                ("blocked_after_renames", keys(blocked_after_renames)),
            ]),
            started: BTreeMap::from([
                ("loads", loads.clone()),
                ("reads", reads.clone()),
                ("read_dirs", read_dirs.clone()),
            ]),
            watches: watches.len(),
        }
    }
}

/// `before` with what a refusal may change. An injected failure is the refusal: answering spends
/// one count of it. A save that preserved the bytes, then failed, keeps the copy, as
/// `RealFs::save` does: there every inode the call minted is the copy's.
fn allowed(
    before: &Snapshot,
    after: &Snapshot,
    error: &VaultError,
) -> std::result::Result<Snapshot, TestCaseError> {
    let mut expected = before.clone();
    let mut spent = Vec::new();
    for (table, was) in &mut expected.failing {
        let now = &after.failing[table];
        let changed = was
            .iter()
            .find(|(path, entry)| now.get(*path) != Some(entry))
            .map(|(path, entry)| (path.clone(), *entry));
        let Some((path, (count, kind))) = changed else {
            continue;
        };
        prop_assert_eq!(error.io_kind(), Some(kind), "{} spent", table);
        if count > 1 {
            was.insert(path, (count - 1, kind));
        } else {
            was.remove(&path);
        }
        spent.push(*table);
    }
    prop_assert!(spent.len() <= 1, "one refusal spent {:?}", spent);

    if let VaultError::Unwritten { preserved, .. } = error {
        let Ok(Slot::Taken(copy)) = after.tree.resolve(preserved) else {
            return Err(TestCaseError::fail("no copy at the preserved path"));
        };
        prop_assert!(
            matches!(before.tree.resolve(preserved), Ok(Slot::Free)),
            "the copy took a taken name"
        );
        let minted = before.last_inode + 1..=after.last_inode;
        prop_assert!(
            minted.clone().all(|inode| inode == copy.identity.inode),
            "{:?} minted, the copy holds {:?}",
            minted,
            copy.identity
        );
        let stamped = (copy.mtime, copy.identity);
        expected.tree.store(preserved, copy.body.clone(), stamped);
        expected.last_inode = after.last_inode;
        expected.clock = after.clock;
    }
    Ok(expected)
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 512, ..ProptestConfig::default() })]

    #[test]
    fn a_refused_write_leaves_the_fake_as_it_was(steps in prop::collection::vec(step(), 1..40)) {
        let fs = MemFs::new();
        fs.insert_dir(ROOT);
        for step in &steps {
            let Some(call) = call(&fs, step) else {
                continue;
            };
            let before = Snapshot::of(&fs);
            let Err(error) = block_on(call) else {
                continue;
            };
            let after = Snapshot::of(&fs);
            let expected = allowed(&before, &after, &error)?;
            prop_assert_eq!(after, expected, "{:?} answered {}", step, error);
        }
    }
}
