//! A write `MemFs` answers with `Err` leaves the fake as it was, but for what the refusal spends:
//! the one-shot failure or the gate it met, and the copy a conflicting save kept. One rule over
//! every writer, every injected fault and every gate, where a table of refusal points misses the
//! next writer. The steps set every `State` field but `unreadable`, `unwatchable` and `reads`,
//! which no writer reads: the property does not cover those three.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use futures::FutureExt as _;
use futures::executor::block_on;
use futures::future::BoxFuture;
use proptest::prelude::*;
use proptest::test_runner::TestCaseError;

use super::identity_tests::{NAMES, Op, ROOT, absent, at, op, run, writer};
use super::tree::{Node, Slot, Tree};
use super::{MemFs, State};
use crate::fs::{Fs, Result, VaultError};
use crate::watch::Watch;

/// Every fault a writer reads. `make_unreadable` and `make_unwatchable` refuse a read and a watch,
/// never a write.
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

/// Every gate `MemFs` sets.
#[derive(Debug, Clone, Copy)]
enum Gated {
    Load,
    HeldLoads,
    ReadBytes,
    Save,
    Replace,
    Create,
    ReadDir,
    AfterSave,
    AfterRename,
}

fn gated() -> impl Strategy<Value = Gated> {
    prop_oneof![
        Just(Gated::Load),
        Just(Gated::HeldLoads),
        Just(Gated::ReadBytes),
        Just(Gated::Save),
        Just(Gated::Replace),
        Just(Gated::Create),
        Just(Gated::ReadDir),
        Just(Gated::AfterSave),
        Just(Gated::AfterRename),
    ]
}

/// Sets a gate and drops it at once: the call that meets it spends it and runs on, never parks.
fn gate(fs: &MemFs, gated: Gated, name: usize) {
    let path = at(name);
    drop(match gated {
        Gated::Load => fs.block_load(path),
        Gated::HeldLoads => fs.hold_loads(path),
        Gated::ReadBytes => fs.block_read_bytes(path),
        Gated::Save => fs.block_save(path),
        Gated::Replace => fs.block_replace(path),
        Gated::Create => fs.block_create(path),
        Gated::ReadDir => fs.block_read_dir(path),
        Gated::AfterSave => fs.block_after_save(path),
        Gated::AfterRename => fs.block_after_rename(path),
    });
}

/// The gate a refused `step` met: an after-gate parks only a call that wrote.
fn gate_met(step: &Step) -> Option<(&'static str, PathBuf)> {
    let (table, name) = match *step {
        Step::Op(Op::Save(name)) | Step::SaveStale(name) => ("blocked_saves", name),
        Step::Op(Op::ReplaceBytes(name)) => ("blocked_replaces", name),
        Step::Op(Op::Create(name, _)) => ("blocked_creates", name),
        Step::Op(
            Op::Insert(_)
            | Op::Remove(_)
            | Op::HardLink(..)
            | Op::Rename(..)
            | Op::RemoveFile(_)
            | Op::Trash(_),
        )
        | Step::CreateParents(_)
        | Step::Fault(..)
        | Step::Gate(..)
        | Step::Watch => return None,
    };
    Some((table, at(name)))
}

/// The identity property's ops, the two writers it does not draw, a fault, a gate and a watch.
#[derive(Debug, Clone)]
enum Step {
    Op(Op),
    CreateParents(usize),
    /// A save whose stamp is never the file's: a conflict wherever a file is.
    SaveStale(usize),
    Fault(Fault, usize),
    Gate(Gated, usize),
    /// A watch of the root, held to the case's end: a dropped one is pruned by the next event.
    Watch,
}

fn step() -> impl Strategy<Value = Step> {
    let name = || 0..NAMES.len();
    prop_oneof![
        4 => op().prop_map(Step::Op),
        1 => name().prop_map(Step::CreateParents),
        1 => name().prop_map(Step::SaveStale),
        2 => (fault(), name()).prop_map(|(fault, name)| Step::Fault(fault, name)),
        2 => (gated(), name()).prop_map(|(gated, name)| Step::Gate(gated, name)),
        1 => Just(Step::Watch),
    ]
}

/// The writer `step` calls, not yet run; a fixture, a fault, a gate or a watch runs at once and
/// answers `None`.
fn call<'a>(
    fs: &'a MemFs,
    step: &Step,
    watching: &mut Vec<Watch>,
) -> Option<BoxFuture<'a, Result<()>>> {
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
        Step::Gate(gated, name) => {
            gate(fs, gated, name);
            None
        }
        Step::Watch => {
            watching.push(
                fs.watch(Path::new(ROOT))
                    .expect("no root is unwatchable here"),
            );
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
/// one count of it. A gate parks the call that meets it, refused or not: that call spends it. A
/// save that preserved the bytes, then failed, keeps the copy, as `RealFs::save` does.
fn allowed(
    step: &Step,
    before: &Snapshot,
    after: &Snapshot,
    error: &VaultError,
) -> std::result::Result<Snapshot, TestCaseError> {
    let mut expected = before.clone();
    if let Some((table, path)) = gate_met(step) {
        expected.gates.entry(table).or_default().remove(&path);
    }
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
        // Storing the copy is one mint: one inode, the copy's, and one tick of the clock.
        expected.last_inode = before.last_inode + 1;
        expected.clock = before.clock + 1;
        prop_assert_eq!(
            copy.identity.inode,
            expected.last_inode,
            "the copy holds the inode minted"
        );
        let stamped = (copy.mtime, copy.identity);
        expected.tree.store(preserved, copy.body.clone(), stamped);
    }
    Ok(expected)
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 512, ..ProptestConfig::default() })]

    #[test]
    fn a_refused_write_leaves_the_fake_as_it_was(steps in prop::collection::vec(step(), 1..40)) {
        let fs = MemFs::new();
        fs.insert_dir(ROOT);
        let mut watching = Vec::new();
        for step in &steps {
            let Some(call) = call(&fs, step, &mut watching) else {
                continue;
            };
            let before = Snapshot::of(&fs);
            let Err(error) = block_on(call) else {
                continue;
            };
            let after = Snapshot::of(&fs);
            let expected = allowed(step, &before, &after, &error)?;
            prop_assert_eq!(after, expected, "{:?} answered {}", step, error);
        }
    }
}
