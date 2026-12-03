//! Our own rename: written into the live vault, and a walk based before it dropped at its swap
//! (open-first spec, O2; quit-and-failures spec, Q7).

use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};

use futures::channel::oneshot::Canceled;
use futures::executor::block_on;

use super::test_helpers::{ROOT, run, vault, walked};
use super::*;
use crate::mem_fs::MemFs;
use crate::vault::test_helpers::{assert_consistent, id_of, paths, rel, scan};
use crate::{Fs, RelPath};

fn path(name: &str) -> PathBuf {
    Path::new(ROOT).join(name)
}

fn disk_rename(fs: &MemFs, from: &str, to: &str) {
    block_on(fs.rename(&path(from), &path(to))).expect("rename");
}

/// `Scans::renamed` for `id`, listed or not, then the vault's consistency.
fn renamed(scans: &mut Scans, live: &mut Vault, id: EntryId, from: &str, to: &str) -> Swapped {
    let swapped = scans.renamed(live, id, &rel(from), &rel(to));
    assert_consistent(live);
    swapped
}

/// Swaps and walks until no scan runs.
fn settle(scans: &mut Scans, live: &mut Vault, mut next: Option<Scan>, fs: &MemFs) {
    while let Some(scan) = next {
        next = run(scans, live, scan, fs).1;
        assert_consistent(live);
    }
}

fn path_of(live: &Vault, id: EntryId) -> Option<RelPath> {
    live.entry(id).map(|entry| entry.path.clone())
}

#[test]
fn a_rename_with_no_scan_changes_the_live_vault_and_the_next_base() {
    let fs = vault(&["a.md", "b.md"]);
    let mut live = scan(&fs);
    let a = id_of(&live, "a.md").expect("a");
    let mut scans = Scans::default();

    disk_rename(&fs, "a.md", "z.md");
    let swapped = renamed(&mut scans, &mut live, a, "a.md", "z.md");

    assert!(swapped.notify);
    let Ok(Some(previous)) = swapped.replaced else {
        panic!("the state before the rename");
    };
    assert_eq!(path_of(&previous, a), Some(rel("a.md")));
    assert_eq!(path_of(&live, a), Some(rel("z.md")));
    let (_, running) = scans.request(&live);
    let (swapped, _) = run(&mut scans, &mut live, running.expect("started"), &fs);
    assert!(matches!(swapped.replaced, Ok(Some(_))));
    assert!(!swapped.notify, "the walk equals its base");
}

#[test]
fn a_rename_during_a_scan_drops_its_walk_and_reads_everything_again() {
    let fs = vault(&["a.md", "g/b.md"]);
    let mut live = scan(&fs);
    let a = id_of(&live, "a.md").expect("a");
    let mut scans = Scans::default();

    let (mut wait, running) = scans.request(&live);
    let scanned = walked(running.expect("started"), &fs);
    disk_rename(&fs, "a.md", "z.md");
    renamed(&mut scans, &mut live, a, "a.md", "z.md");
    let (swapped, next) = scans.swap(&mut live, scanned, &Claims::default());

    assert!(matches!(swapped.replaced, Ok(None)), "the walk is dropped");
    assert!(!swapped.notify);
    assert_eq!(path_of(&live, a), Some(rel("z.md")));
    assert_eq!(wait.try_recv(), Ok(None), "answered by the scan after");
    let (swapped, next) = run(&mut scans, &mut live, next.expect("a whole read"), &fs);
    assert!(matches!(swapped.replaced, Ok(Some(_))));
    assert!(next.is_none());
    assert_eq!(wait.try_recv(), Ok(Some(())));
    assert_eq!(path_of(&live, a), Some(rel("z.md")));
}

#[test]
fn a_batch_dropped_by_a_rename_is_followed_by_a_whole_read() {
    let fs = vault(&["a.md", "g/b.md", "h/c.md"]);
    let mut live = scan(&fs);
    let a = id_of(&live, "a.md").expect("a");
    let mut scans = Scans::default();

    let batch = Pending::Folders(BTreeSet::from([rel("g")]));
    let running = scans.batch(batch, &live).expect("started");
    disk_rename(&fs, "a.md", "z.md");
    renamed(&mut scans, &mut live, a, "a.md", "z.md");
    let (swapped, next) = run(&mut scans, &mut live, running, &fs);
    let before = fs.read_dirs(Path::new("/vault/h"));
    let (_, after) = run(&mut scans, &mut live, next.expect("a whole read"), &fs);

    assert!(matches!(swapped.replaced, Ok(None)));
    assert_eq!(
        fs.read_dirs(Path::new("/vault/h")),
        before + 1,
        "a folder the batch did not name"
    );
    assert!(after.is_none());
}

/// Instance 1: the rename's own rescan fails; the vault keeps the rename all the same.
#[test]
fn a_failed_walk_after_a_rename_keeps_the_rename() {
    let fs = vault(&["a.md"]);
    let mut live = scan(&fs);
    let a = id_of(&live, "a.md").expect("a");
    let mut scans = Scans::default();

    disk_rename(&fs, "a.md", "z.md");
    renamed(&mut scans, &mut live, a, "a.md", "z.md");
    let (mut wait, running) = scans.request(&live);
    fs.make_unreadable(ROOT);
    let (swapped, next) = run(&mut scans, &mut live, running.expect("started"), &fs);

    assert!(swapped.replaced.is_err());
    assert!(next.is_none());
    assert_eq!(wait.try_recv(), Err(Canceled));
    assert_eq!(path_of(&live, a), Some(rel("z.md")));
}

/// A walk whose base predates the rename fails: dropped like any stale walk; the scan after it fails too.
#[test]
fn a_failed_walk_based_before_a_rename_keeps_the_rename() {
    let fs = vault(&["a.md"]);
    let mut live = scan(&fs);
    let a = id_of(&live, "a.md").expect("a");
    let mut scans = Scans::default();

    let (_, running) = scans.request(&live);
    disk_rename(&fs, "a.md", "z.md");
    renamed(&mut scans, &mut live, a, "a.md", "z.md");
    fs.make_unreadable(ROOT);
    let (swapped, next) = run(&mut scans, &mut live, running.expect("started"), &fs);
    assert!(matches!(swapped.replaced, Ok(None)));
    let (swapped, _) = run(&mut scans, &mut live, next.expect("read again"), &fs);

    assert!(swapped.replaced.is_err());
    assert_eq!(path_of(&live, a), Some(rel("z.md")));
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Op {
    Save,
    Rename,
}

/// Red-team finding 1's sequence: a save and a rename in one session, the walk reading anywhere.
#[test]
fn a_save_and_a_rename_in_one_session_leave_the_note_at_the_new_path() {
    for order in [[Op::Save, Op::Rename], [Op::Rename, Op::Save]] {
        for read_after in 0..=2 {
            let fs = vault(&["a.md", "b.md"]);
            let mut live = scan(&fs);
            let a = id_of(&live, "a.md").expect("a");
            let mut scans = Scans::default();

            let (_, running) = scans.request(&live);
            let mut running = running;
            let mut scanned = None;
            for (done, op) in order.into_iter().enumerate() {
                if done == read_after {
                    scanned = running.take().map(|scan| walked(scan, &fs));
                }
                match op {
                    Op::Save => {
                        let at = path(
                            &path_of(&live, a)
                                .expect("listed")
                                .as_path()
                                .to_string_lossy(),
                        );
                        let stamp = block_on(fs.load(&at)).expect("load").stamp;
                        let saved = block_on(fs.save(&at, "saved", stamp)).expect("save");
                        let _ = scans.reidentify(&mut live, a, saved.identity, saved.stamp);
                    }
                    Op::Rename => {
                        disk_rename(&fs, "a.md", "z.md");
                        renamed(&mut scans, &mut live, a, "a.md", "z.md");
                    }
                }
            }
            let scanned = scanned.unwrap_or_else(|| walked(running.expect("not read yet"), &fs));
            let (_, next) = scans.swap(&mut live, scanned, &Claims::default());
            assert_consistent(&live);
            settle(&mut scans, &mut live, next, &fs);

            let disk = block_on(fs.load(&path("z.md"))).expect("load");
            let entry = live.entry(a).expect("listed");
            let case = format!("{order:?}, read after {read_after}");
            assert_eq!(entry.path, rel("z.md"), "{case}");
            assert_eq!(entry.identity, disk.identity, "{case}");
            assert_eq!(entry.mtime, disk.stamp.mtime, "{case}");
            assert_eq!(id_of(&live, "a.md"), None, "{case}");
        }
    }
}

/// Instance 6: the walk's base lists the note at its old path, where a stranger now is (watcher spec, F5).
#[test]
fn a_rename_then_an_outside_replace_at_the_old_path_leaves_the_note_gone() {
    let fs = vault(&["a.md", "b.md"]);
    let mut live = scan(&fs);
    let a = id_of(&live, "a.md").expect("a");
    let mut scans = Scans::default();
    let open = Claims {
        open: HashSet::from([a]),
        claimants: [(a, None)].into_iter().collect(),
    };

    let (_, running) = scans.request(&live);
    disk_rename(&fs, "a.md", "z.md");
    renamed(&mut scans, &mut live, a, "a.md", "z.md");
    fs.remove(&path("z.md"));
    fs.insert_file(path("a.md"), "theirs");
    let mut next = running;
    while let Some(scan) = next {
        next = scans.swap(&mut live, walked(scan, &fs), &open).1;
        assert_consistent(&live);
    }

    assert_eq!(live.entry(a), None);
    let stranger = id_of(&live, "a.md").expect("the new file is listed");
    assert_ne!(stranger, a);
    assert_eq!(id_of(&live, "z.md"), None);
}

/// First pass finding 3: a walk that read before an outside delete lists a stale row at the destination.
#[test]
fn a_rename_onto_a_stale_entry_evicts_it_through_the_replaced_state() {
    let fs = vault(&["a.md", "z.md"]);
    let mut live = scan(&fs);
    let (a, y) = (
        id_of(&live, "a.md").expect("a"),
        id_of(&live, "z.md").expect("z"),
    );
    let mut scans = Scans::default();

    let (_, running) = scans.request(&live);
    let scanned = walked(running.expect("started"), &fs);
    fs.remove(&path("z.md"));
    disk_rename(&fs, "a.md", "z.md");
    let (swapped, next) = scans.swap(&mut live, scanned, &Claims::default());
    assert!(matches!(swapped.replaced, Ok(Some(_))));
    assert_consistent(&live);
    assert_eq!(
        path_of(&live, y),
        Some(rel("z.md")),
        "the walk read before the delete"
    );
    let swapped = renamed(&mut scans, &mut live, a, "a.md", "z.md");

    assert!(swapped.notify);
    let Ok(Some(previous)) = swapped.replaced else {
        panic!("the state before the rename");
    };
    assert_eq!(path_of(&previous, y), Some(rel("z.md")));
    assert_eq!(path_of(&live, a), Some(rel("z.md")));
    assert_eq!(live.entry(y), None);
    settle(&mut scans, &mut live, next, &fs);
    let (_, running) = scans.request(&live);
    settle(&mut scans, &mut live, running, &fs);
    assert_eq!(path_of(&live, a), Some(rel("z.md")));
    assert_eq!(live.entry(y), None);
}

#[derive(Debug, Clone, Copy)]
enum Read {
    BeforeTheRename,
    AfterIt,
    AfterAnOutsideMove,
}

/// Second pass item 3: a swap lands between `Fs::rename` and `Scans::renamed`. A scan begun
/// after that swap is dropped only when the update changed the paths its base holds.
#[test]
fn a_swap_between_the_rename_call_and_its_update_is_covered() {
    for (read, swapped_in, moved) in [
        (Read::BeforeTheRename, "a.md", true),
        (Read::AfterIt, "z.md", false),
        (Read::AfterAnOutsideMove, "w.md", false),
    ] {
        let fs = vault(&["a.md", "b.md"]);
        let mut live = scan(&fs);
        let a = id_of(&live, "a.md").expect("a");
        let mut scans = Scans::default();

        let (_, running) = scans.request(&live);
        let running = running.expect("started");
        if matches!(read, Read::BeforeTheRename) {
            let scanned = walked(running, &fs);
            disk_rename(&fs, "a.md", "z.md");
            scans.swap(&mut live, scanned, &Claims::default());
        } else {
            disk_rename(&fs, "a.md", "z.md");
            if matches!(read, Read::AfterAnOutsideMove) {
                disk_rename(&fs, "z.md", "w.md");
            }
            run(&mut scans, &mut live, running, &fs);
        }
        assert_eq!(path_of(&live, a), Some(rel(swapped_in)), "{read:?}");
        let (_, later) = scans.request(&live);
        let swapped = renamed(&mut scans, &mut live, a, "a.md", "z.md");
        let (after, next) = run(&mut scans, &mut live, later.expect("started"), &fs);
        settle(&mut scans, &mut live, next, &fs);

        assert_eq!(swapped.notify, moved, "{read:?}");
        assert_eq!(matches!(swapped.replaced, Ok(Some(_))), moved, "{read:?}");
        assert_eq!(
            matches!(after.replaced, Ok(None)),
            moved,
            "{read:?}: dropped"
        );
        let landed = if moved { "z.md" } else { swapped_in };
        assert_eq!(path_of(&live, a), Some(rel(landed)), "{read:?}");
    }
}

/// The initial full pass dropped by a rename leaves the vault unscanned: the next scan's root pass rebases.
#[test]
fn a_rename_during_a_root_pass_rebases_the_full_pass() {
    let fs = vault(&["a.md", "b.md", "f/c.md"]);
    let mut live = Vault::new(Path::new(ROOT));
    let mut scans = Scans::default();

    let (_, root) = scans.request(&live);
    let listed = block_on(root.expect("started").list_root(&fs));
    let (_, full) = scans.swap_root(&mut live, listed, &Claims::default());
    let a = id_of(&live, "a.md").expect("listed by the root pass");
    disk_rename(&fs, "a.md", "z.md");
    renamed(&mut scans, &mut live, a, "a.md", "z.md");
    let (swapped, root) = run(&mut scans, &mut live, full, &fs);
    assert!(matches!(swapped.replaced, Ok(None)));
    let root = root.expect("read again");
    assert!(root.is_initial(), "no full pass has applied");

    let b = id_of(&live, "b.md").expect("b");
    disk_rename(&fs, "b.md", "y.md");
    renamed(&mut scans, &mut live, b, "b.md", "y.md");
    fs.insert_file(path("n.md"), "");
    let listed = block_on(root.list_root(&fs));
    let (swapped, full) = scans.swap_root(&mut live, listed, &Claims::default());
    assert!(matches!(swapped.replaced, Ok(None)));
    assert_eq!(id_of(&live, "n.md"), None, "the listing is dropped");
    let (swapped, next) = run(&mut scans, &mut live, full, &fs);

    assert!(
        matches!(swapped.replaced, Ok(Some(_))),
        "the full pass's base holds both renames"
    );
    assert!(next.is_none());
    assert!(live.is_scanned());
    assert_eq!(paths(&live), ["f", "f/c.md", "n.md", "y.md", "z.md"]);
    assert_eq!(
        (id_of(&live, "z.md"), id_of(&live, "y.md")),
        (Some(a), Some(b))
    );
}

/// The stale row's file moved outside before our rename took its name: the next walk finds the
/// inode and lists it under its id, as a walk alone would.
#[test]
fn a_row_displaced_by_a_rename_comes_back_where_its_file_moved() {
    let fs = vault(&["a.md", "c.md"]);
    let mut live = scan(&fs);
    let (a, c) = (
        id_of(&live, "a.md").expect("a"),
        id_of(&live, "c.md").expect("c"),
    );
    let mut scans = Scans::default();

    disk_rename(&fs, "a.md", "w.md");
    disk_rename(&fs, "c.md", "a.md");
    renamed(&mut scans, &mut live, c, "c.md", "a.md");
    assert_eq!(live.entry(a), None, "a lost its path");
    let (_, running) = scans.request(&live);
    settle(&mut scans, &mut live, running, &fs);

    assert_eq!(path_of(&live, a), Some(rel("w.md")));
    assert_eq!(path_of(&live, c), Some(rel("a.md")));
}

/// A save recorded during the scan re-keys the note before the rename that displaces it: the
/// moved file's new inode still answers to the note.
#[test]
fn a_save_recorded_before_a_rename_that_displaces_its_note_keeps_its_id() {
    let fs = vault(&["a.md", "c.md"]);
    let mut live = scan(&fs);
    let (a, c) = (
        id_of(&live, "a.md").expect("a"),
        id_of(&live, "c.md").expect("c"),
    );
    let mut scans = Scans::default();

    let (_, running) = scans.request(&live);
    let stamp = block_on(fs.load(&path("a.md"))).expect("load").stamp;
    let saved = block_on(fs.save(&path("a.md"), "saved", stamp)).expect("save");
    let _ = scans.reidentify(&mut live, a, saved.identity, saved.stamp);
    disk_rename(&fs, "a.md", "w.md");
    disk_rename(&fs, "c.md", "a.md");
    renamed(&mut scans, &mut live, c, "c.md", "a.md");
    settle(&mut scans, &mut live, running, &fs);

    assert_eq!(path_of(&live, a), Some(rel("w.md")));
    assert_eq!(live.id_for(saved.identity), Some(a));
}

/// A rename that moves nothing leaves the recorded saves to the swap's replay.
#[test]
fn a_rename_that_moves_nothing_keeps_the_saves_recorded() {
    let fs = vault(&["a.md"]);
    let mut live = scan(&fs);
    let a = id_of(&live, "a.md").expect("a");
    let mut scans = Scans::default();

    let (_, running) = scans.request(&live);
    let scanned = walked(running.expect("started"), &fs);
    let stamp = block_on(fs.load(&path("a.md"))).expect("load").stamp;
    let saved = block_on(fs.save(&path("a.md"), "saved", stamp)).expect("save");
    let _ = scans.reidentify(&mut live, a, saved.identity, saved.stamp);
    let before = live.clone();
    let swapped = renamed(&mut scans, &mut live, a, "b.md", "z.md");
    assert!(matches!(swapped.replaced, Ok(None)));
    assert!(live == before, "nothing applied");
    let (swapped, _) = scans.swap(&mut live, scanned, &Claims::default());

    assert!(
        matches!(swapped.replaced, Ok(Some(_))),
        "the base is still current"
    );
    assert_eq!(live.id_for(saved.identity), Some(a));
    assert_eq!(live.entry(a).expect("listed").mtime, saved.stamp.mtime);
}
