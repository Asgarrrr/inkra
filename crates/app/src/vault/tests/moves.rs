use std::path::{Path, PathBuf};
use std::sync::Arc;

use futures::FutureExt as _;
use futures::executor::block_on;
use gpui::{Entity, TestAppContext};
use inkra_vault::mem_fs::MemFs;
use inkra_vault::{EntryId, Fs, New};

use crate::test_support::{edit, entry_id, failures, opened, scan_notes, two_notes};
use crate::vault::store::AUTOSAVE_DELAY;
use crate::vault::{Cause, Created, NoteStore, Op};

fn path_of(store: &Entity<NoteStore>, cx: &mut TestAppContext, id: EntryId) -> Option<PathBuf> {
    store.read_with(cx, |store, cx| store.path_of(id, cx))
}

/// The path the vault lists for `id`, under the vault root.
fn listed(store: &Entity<NoteStore>, cx: &mut TestAppContext, id: EntryId) -> Option<PathBuf> {
    store.read_with(cx, |store, cx| {
        let entry = store.vault()?.read(cx).entry(id)?;
        Some(entry.path.as_path().to_path_buf())
    })
}

fn autosave(cx: &mut TestAppContext) {
    cx.executor().advance_clock(AUTOSAVE_DELAY);
    cx.run_until_parked();
}

#[gpui::test]
async fn an_autosave_after_a_rename_lands_before_its_rescan(cx: &mut TestAppContext) {
    let fs = Arc::new(MemFs::new());
    let (store, a, _b) = two_notes(cx, &fs);
    let buffer = opened(&store, cx, a).await;
    let gate = fs.block_read_dir("/vault");

    let renamed = store.update(cx, |store, cx| store.rename(a, "z", cx));
    cx.run_until_parked();
    edit(&buffer, cx, "X");
    cx.executor().advance_clock(AUTOSAVE_DELAY);
    cx.run_until_parked();

    assert_eq!(
        fs.read_to_string(Path::new("/vault/z.md")).as_deref(),
        Some("Xalpha"),
        "the autosave must not wait for the rename's rescan"
    );
    assert_eq!(fs.read_to_string(Path::new("/vault/a.md")), None);

    gate.release();
    assert!(renamed.await);
}

#[gpui::test]
async fn the_quit_flush_during_a_rename_rescan_writes_the_new_name_only(cx: &mut TestAppContext) {
    let fs = Arc::new(MemFs::new());
    let (store, a, _b) = two_notes(cx, &fs);
    let buffer = opened(&store, cx, a).await;
    let gate = fs.block_read_dir("/vault");

    let renamed = store.update(cx, |store, cx| store.rename(a, "z", cx));
    cx.run_until_parked();
    edit(&buffer, cx, "X");
    let errors = store.update(cx, NoteStore::flush_all).await;

    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(
        fs.read_to_string(Path::new("/vault/z.md")).as_deref(),
        Some("Xalpha")
    );
    assert_eq!(
        fs.read_to_string(Path::new("/vault/a.md")),
        None,
        "the vault lists z.md from the rename on: the flush must not recreate a.md"
    );

    gate.release();
    assert!(renamed.await);
}

/// The unwritten text is reported as `write` reports it: the note has no path (`Cause::NoPath`).
#[gpui::test]
async fn the_quit_flush_while_the_rename_runs_writes_nothing_and_reports_it(
    cx: &mut TestAppContext,
) {
    let fs = Arc::new(MemFs::new());
    let (store, a, _b) = two_notes(cx, &fs);
    let buffer = opened(&store, cx, a).await;
    let gate = fs.block_after_rename("/vault/a.md");

    let renamed = store.update(cx, |store, cx| store.rename(a, "z", cx));
    cx.run_until_parked();
    edit(&buffer, cx, "X");
    let failures = store.update(cx, NoteStore::flush_all).await;

    let [failure] = &failures[..] else {
        panic!("the unwritten note is reported: {failures:?}");
    };
    assert!(matches!(failure.cause(), Cause::NoPath), "{failure:?}");
    let title = store.read_with(cx, |store, cx| store.title(a, cx));
    assert_eq!(
        (failure.op(), failure.title()),
        (Op::Save, title.as_deref())
    );
    assert_eq!(
        fs.read_to_string(Path::new("/vault/a.md")),
        None,
        "no path is safe while the rename runs"
    );
    assert_eq!(
        fs.read_to_string(Path::new("/vault/z.md")).as_deref(),
        Some("alpha")
    );

    gate.release();
    assert!(renamed.await);
}

#[gpui::test]
async fn a_trash_behind_a_rename_trashes_the_new_name_before_its_rescan(cx: &mut TestAppContext) {
    let fs = Arc::new(MemFs::new());
    let (store, a, _b) = two_notes(cx, &fs);
    opened(&store, cx, a).await;
    let gate = fs.block_read_dir("/vault");

    let renamed = store.update(cx, |store, cx| store.rename(a, "z", cx));
    let trashed = store.update(cx, |store, cx| store.trash(a, cx));
    cx.run_until_parked();

    assert_eq!(
        fs.trashed(Path::new("/vault/z.md")).as_deref(),
        Some("alpha"),
        "the trash must not wait for the rename's rescan"
    );

    gate.release();
    assert!(renamed.await);
    assert!(trashed.await);
}

#[gpui::test]
async fn opening_a_renamed_note_before_its_rescan_loads_the_new_name(cx: &mut TestAppContext) {
    let fs = Arc::new(MemFs::new());
    let (store, a, _b) = two_notes(cx, &fs);
    let gate = fs.block_read_dir("/vault");

    let renamed = store.update(cx, |store, cx| store.rename(a, "z", cx));
    cx.run_until_parked();
    let buffer = store
        .update(cx, |store, cx| store.open_note(a, cx))
        .await
        .expect("the note opens at its new name");

    assert_eq!(
        buffer.read_with(cx, |buffer, _| buffer.text().to_owned()),
        "alpha"
    );

    gate.release();
    assert!(renamed.await);
}

#[gpui::test]
async fn two_renames_before_the_rescan_land_at_the_last_name(cx: &mut TestAppContext) {
    let fs = Arc::new(MemFs::new());
    let (store, a, _b) = two_notes(cx, &fs);
    opened(&store, cx, a).await;
    let gate = fs.block_read_dir("/vault");

    let first = store.update(cx, |store, cx| store.rename(a, "z", cx));
    let second = store.update(cx, |store, cx| store.rename(a, "y", cx));
    cx.run_until_parked();
    gate.release();
    cx.run_until_parked();

    assert!(first.await);
    assert!(second.await);
    for gone in ["/vault/a.md", "/vault/z.md"] {
        assert_eq!(fs.read_to_string(Path::new(gone)), None, "{gone}");
    }
    assert_eq!(
        fs.read_to_string(Path::new("/vault/y.md")).as_deref(),
        Some("alpha")
    );
}

#[gpui::test]
async fn a_note_removed_after_its_rename_is_gone_at_the_new_name(cx: &mut TestAppContext) {
    let fs = Arc::new(MemFs::new());
    let (store, a, _b) = two_notes(cx, &fs);
    let buffer = opened(&store, cx, a).await;
    let gate = fs.block_read_dir("/vault");

    let renamed = store.update(cx, |store, cx| store.rename(a, "z", cx));
    cx.run_until_parked();
    fs.remove(Path::new("/vault/z.md"));
    gate.release();
    let _ = renamed.await;
    cx.run_until_parked();
    edit(&buffer, cx, "X");
    cx.executor().advance_clock(AUTOSAVE_DELAY);
    cx.run_until_parked();

    assert_eq!(fs.read_to_string(Path::new("/vault/a.md")), None);
    assert_eq!(
        fs.read_to_string(Path::new("/vault/z.md")).as_deref(),
        Some("Xalpha")
    );
}

/// The batch's walk reads the root, then waits on `sub`: its swap lists their text at the old name.
#[gpui::test]
async fn a_change_whose_walk_ran_before_a_rename_reloads_from_the_new_name(
    cx: &mut TestAppContext,
) {
    let fs = Arc::new(MemFs::new());
    fs.insert_file("/vault/a.md", "alpha");
    fs.insert_file("/vault/sub/c.md", "gamma");
    let store = scan_notes(cx, Arc::clone(&fs) as Arc<dyn Fs>);
    let a = entry_id(&store, cx, "a");
    let buffer = opened(&store, cx, a).await;
    cx.run_until_parked();
    let gate = fs.block_read_dir("/vault/sub");

    fs.insert_file("/vault/a.md", "theirs");
    fs.insert_file("/vault/sub/c.md", "gamma!");
    cx.run_until_parked();
    let renamed = store.update(cx, |store, cx| store.rename(a, "z", cx));
    cx.run_until_parked();
    gate.release();
    cx.run_until_parked();

    assert!(renamed.await);
    assert_eq!(
        buffer.read_with(cx, |buffer, _| buffer.text().to_owned()),
        "theirs"
    );
}

#[gpui::test]
async fn a_note_created_in_a_folder_renamed_before_its_rescan_lands_in_the_new_folder(
    cx: &mut TestAppContext,
) {
    let fs = Arc::new(MemFs::new());
    fs.insert_file("/vault/sub/c.md", "gamma");
    let store = scan_notes(cx, Arc::clone(&fs) as Arc<dyn Fs>);
    let sub = entry_id(&store, cx, "sub");
    let gate = fs.block_read_dir("/vault");

    let renamed = store.update(cx, |store, cx| store.rename(sub, "dir", cx));
    cx.run_until_parked();
    let created = store.update(cx, |store, cx| store.create(Some(sub), New::Note, "d", cx));
    cx.run_until_parked();
    gate.release();

    assert!(renamed.await);
    assert!(matches!(created.await, Ok(Created::Listed(_))));
    assert_eq!(
        fs.read_to_string(Path::new("/vault/dir/d.md")).as_deref(),
        Some("")
    );
}

#[gpui::test]
async fn a_create_under_a_note_is_refused(cx: &mut TestAppContext) {
    let fs = Arc::new(MemFs::new());
    let (store, a, _) = two_notes(cx, &fs);

    let created = store.update(cx, |store, cx| store.create(Some(a), New::Note, "d", cx));

    assert!(matches!(created.await, Ok(Created::Refused)));
    assert_eq!(disk(&fs), ["/vault/a.md", "/vault/b.md"].map(PathBuf::from));
}

/// The rename's own rescan fails: the vault already lists the new name, and the next walk follows the file.
#[gpui::test]
async fn a_save_after_a_rename_whose_rescan_failed_follows_an_outside_move(
    cx: &mut TestAppContext,
) {
    let fs = Arc::new(MemFs::new());
    let (store, a, _b) = two_notes(cx, &fs);
    let buffer = opened(&store, cx, a).await;
    let gate = fs.block_read_dir("/vault");

    let renamed = store.update(cx, |store, cx| store.rename(a, "z", cx));
    cx.run_until_parked();
    fs.make_unreadable("/vault");
    gate.release();
    cx.run_until_parked();
    fs.make_readable("/vault");
    assert_eq!(renamed.now_or_never(), Some(true));
    assert_eq!(path_of(&store, cx, a), Some(PathBuf::from("/vault/z.md")));

    block_on(fs.rename(Path::new("/vault/z.md"), Path::new("/vault/w.md"))).expect("moved");
    drop(store.update(cx, NoteStore::rescan));
    cx.run_until_parked();
    edit(&buffer, cx, "X");
    autosave(cx);

    assert_eq!(fs.read_to_string(Path::new("/vault/z.md")), None);
    assert_eq!(
        fs.read_to_string(Path::new("/vault/w.md")).as_deref(),
        Some("Xalpha")
    );
}

#[gpui::test]
fn a_rename_lists_its_new_path_in_the_vault_before_its_rescan(cx: &mut TestAppContext) {
    let fs = Arc::new(MemFs::new());
    let (store, a, _b) = two_notes(cx, &fs);
    let gate = fs.block_read_dir("/vault");

    let renamed = store.update(cx, |store, cx| store.rename(a, "z", cx));
    cx.run_until_parked();

    assert_eq!(renamed.now_or_never(), Some(true));
    assert_eq!(listed(&store, cx, a), Some(PathBuf::from("z.md")));
    assert_eq!(path_of(&store, cx, a), Some(PathBuf::from("/vault/z.md")));
    gate.release();
}

#[gpui::test]
async fn a_note_in_a_folder_renamed_before_its_rescan_saves_in_the_new_folder_at_once(
    cx: &mut TestAppContext,
) {
    let fs = Arc::new(MemFs::new());
    fs.insert_file("/vault/sub/c.md", "gamma");
    let store = scan_notes(cx, Arc::clone(&fs) as Arc<dyn Fs>);
    let (sub, c) = (entry_id(&store, cx, "sub"), entry_id(&store, cx, "c"));
    let buffer = opened(&store, cx, c).await;
    let (failed, _failures) = failures(&store, cx);
    let gate = fs.block_read_dir("/vault");

    let renamed = store.update(cx, |store, cx| store.rename(sub, "dir", cx));
    cx.run_until_parked();
    edit(&buffer, cx, "X");
    autosave(cx);

    assert_eq!(
        fs.read_to_string(Path::new("/vault/dir/c.md")).as_deref(),
        Some("Xgamma")
    );
    assert!(block_on(fs.check_dir(Path::new("/vault/sub"))).is_err());
    assert!(failed.borrow().is_empty(), "{:?}", failed.borrow());
    gate.release();
    assert!(renamed.await);
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Read {
    /// A walk lists the note at its old name and swaps in; the update moves it.
    BeforeTheMove,
    /// A walk lists the note at its new name and swaps in; the update keeps it.
    AfterTheMove,
    /// A walk runs past the update: its base is stale, and a whole read follows.
    PastTheUpdate,
}

/// `block_after_rename` holds the link between `Fs::rename` and its update; a walk swaps in or
/// runs then.
#[gpui::test]
async fn a_swap_between_the_rename_and_its_update_is_dropped_or_kept(cx: &mut TestAppContext) {
    for read in [Read::BeforeTheMove, Read::AfterTheMove, Read::PastTheUpdate] {
        let fs = Arc::new(MemFs::new());
        fs.insert_file("/vault/a.md", "alpha");
        fs.insert_file("/vault/sub/c.md", "gamma");
        let store = scan_notes(cx, Arc::clone(&fs) as Arc<dyn Fs>);
        let a = entry_id(&store, cx, "a");
        let buffer = opened(&store, cx, a).await;
        cx.run_until_parked();

        // Parked past the root: its read of the root predates the move.
        let first = (read == Read::BeforeTheMove).then(|| {
            let gate = fs.block_read_dir("/vault/sub");
            drop(store.update(cx, NoteStore::rescan));
            cx.run_until_parked();
            gate
        });
        // Holds the walk the move's watch events start.
        let held = (read != Read::AfterTheMove).then(|| fs.block_read_dir("/vault"));
        let link = fs.block_after_rename("/vault/a.md");
        let renamed = store.update(cx, |store, cx| store.rename(a, "z", cx));
        cx.run_until_parked();
        if let Some(first) = first {
            first.release();
            cx.run_until_parked();
        }
        let before = if read == Read::AfterTheMove {
            "z.md"
        } else {
            "a.md"
        };
        assert_eq!(
            listed(&store, cx, a),
            Some(PathBuf::from(before)),
            "{read:?}"
        );

        link.release();
        cx.run_until_parked();
        assert_eq!(renamed.now_or_never(), Some(true), "{read:?}");
        assert_eq!(
            listed(&store, cx, a),
            Some(PathBuf::from("z.md")),
            "{read:?}"
        );
        drop(held);
        cx.run_until_parked();

        assert_eq!(
            path_of(&store, cx, a),
            Some(PathBuf::from("/vault/z.md")),
            "{read:?}"
        );
        edit(&buffer, cx, "X");
        autosave(cx);
        assert_eq!(
            fs.read_to_string(Path::new("/vault/z.md")).as_deref(),
            Some("Xalpha"),
            "{read:?}"
        );
        assert_eq!(
            fs.read_to_string(Path::new("/vault/a.md")),
            None,
            "{read:?}"
        );
    }
}

/// The folder's `Fs::rename` waits for the child's update: the vault applies our renames in the
/// order the disk saw them.
#[gpui::test]
async fn a_folder_renamed_while_a_child_is_renamed_lists_the_child_at_its_new_name(
    cx: &mut TestAppContext,
) {
    let fs = Arc::new(MemFs::new());
    fs.insert_file("/vault/f/b.md", "beta");
    let store = scan_notes(cx, Arc::clone(&fs) as Arc<dyn Fs>);
    let (f, b) = (entry_id(&store, cx, "f"), entry_id(&store, cx, "b"));
    let buffer = opened(&store, cx, b).await;
    cx.run_until_parked();
    let scan = fs.block_read_dir("/vault/f");
    let link = fs.block_after_rename("/vault/f/b.md");

    let child = store.update(cx, |store, cx| store.rename(b, "x", cx));
    cx.run_until_parked();
    let folder = store.update(cx, |store, cx| store.rename(f, "g", cx));
    cx.run_until_parked();
    link.release();
    cx.run_until_parked();
    edit(&buffer, cx, "X");
    autosave(cx);

    assert_eq!(child.now_or_never(), Some(true));
    assert_eq!(folder.now_or_never(), Some(true));
    assert_eq!(listed(&store, cx, b), Some(PathBuf::from("g/x.md")));
    assert_eq!(
        fs.read_to_string(Path::new("/vault/g/x.md")).as_deref(),
        Some("Xbeta")
    );
    assert_eq!(fs.read_to_string(Path::new("/vault/g/b.md")), None);
    scan.release();
}

/// The quit flush is the store's last write: a rename waiting on another's `Fs::rename` never
/// starts after the flush read its path, so the flush's write cannot land beside the moved file.
#[gpui::test]
async fn a_rename_waiting_when_the_quit_flush_runs_is_abandoned(cx: &mut TestAppContext) {
    let fs = Arc::new(MemFs::new());
    let (store, a, b) = two_notes(cx, &fs);
    let buffer = opened(&store, cx, a).await;
    cx.run_until_parked();
    let link = fs.block_after_rename("/vault/b.md");
    let held = store.update(cx, |store, cx| store.rename(b, "y", cx));
    cx.run_until_parked();
    let waiting = store.update(cx, |store, cx| store.rename(a, "z", cx));
    cx.run_until_parked();
    edit(&buffer, cx, "X");

    let flush = store.update(cx, NoteStore::flush_all);
    link.release();
    let failures = flush.await;
    cx.run_until_parked();

    assert!(failures.is_empty(), "{failures:?}");
    assert_eq!(held.now_or_never(), Some(true));
    assert_eq!(waiting.now_or_never(), Some(false));
    assert_eq!(
        fs.read_to_string(Path::new("/vault/a.md")).as_deref(),
        Some("Xalpha")
    );
    assert_eq!(fs.read_to_string(Path::new("/vault/z.md")), None);
}

/// Every path under the vault root on disk, sorted.
fn disk(fs: &MemFs) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut folders = vec![PathBuf::from("/vault")];
    while let Some(folder) = folders.pop() {
        for entry in block_on(fs.read_dir(&folder)).unwrap_or_default() {
            folders.push(entry.path.clone());
            found.push(entry.path);
        }
    }
    found.sort();
    found
}

/// A trash waits for the folder's rename to reach the vault, then trashes the moved file.
#[gpui::test]
async fn a_trash_inside_a_folder_whose_rename_runs_trashes_the_moved_file(cx: &mut TestAppContext) {
    let fs = Arc::new(MemFs::new());
    fs.insert_file("/vault/f/b.md", "beta");
    let store = scan_notes(cx, Arc::clone(&fs) as Arc<dyn Fs>);
    let (f, b) = (entry_id(&store, cx, "f"), entry_id(&store, cx, "b"));
    opened(&store, cx, b).await;
    cx.run_until_parked();
    let (failed, _failures) = failures(&store, cx);
    // Held, so no walk lists the move before the rename's update.
    let scan = fs.block_read_dir("/vault");
    let link = fs.block_after_rename("/vault/f");

    let renamed = store.update(cx, |store, cx| store.rename(f, "g", cx));
    cx.run_until_parked();
    let trashed = store.update(cx, |store, cx| store.trash(b, cx));
    cx.run_until_parked();
    link.release();
    cx.run_until_parked();

    assert_eq!(renamed.now_or_never(), Some(true));
    assert_eq!(trashed.now_or_never(), Some(true));
    assert!(failed.borrow().is_empty(), "{:?}", failed.borrow());
    assert_eq!(
        fs.trashed(Path::new("/vault/g/b.md")).as_deref(),
        Some("beta")
    );
    assert_eq!(disk(&fs), [PathBuf::from("/vault/g")]);
    scan.release();
}

/// A create reads its folder's path after the enclosing folder's rename reached the vault.
#[gpui::test]
fn a_create_inside_a_folder_whose_rename_runs_lands_in_the_moved_folder(cx: &mut TestAppContext) {
    let fs = Arc::new(MemFs::new());
    fs.insert_file("/vault/f/h/c.md", "gamma");
    let store = scan_notes(cx, Arc::clone(&fs) as Arc<dyn Fs>);
    let (f, h) = (entry_id(&store, cx, "f"), entry_id(&store, cx, "h"));
    // Held, so no walk lists the move before the rename's update.
    let scan = fs.block_read_dir("/vault");
    let link = fs.block_after_rename("/vault/f");

    let renamed = store.update(cx, |store, cx| store.rename(f, "g", cx));
    cx.run_until_parked();
    let created = store.update(cx, |store, cx| store.create(Some(h), New::Note, "d", cx));
    cx.run_until_parked();
    link.release();
    cx.run_until_parked();

    assert_eq!(
        disk(&fs),
        [
            "/vault/g",
            "/vault/g/h",
            "/vault/g/h/c.md",
            "/vault/g/h/d.md"
        ]
        .map(PathBuf::from)
    );
    scan.release();
    cx.run_until_parked();
    assert_eq!(renamed.now_or_never(), Some(true));
    let created = created.now_or_never();
    assert!(
        matches!(created, Some(Ok(Created::Listed(_)))),
        "{created:?}"
    );
}

/// The folder's rename runs first: the child's rename reads its path after the folder's update.
#[gpui::test]
async fn a_child_renamed_while_its_folders_rename_runs_moves_inside_the_new_folder(
    cx: &mut TestAppContext,
) {
    let fs = Arc::new(MemFs::new());
    fs.insert_file("/vault/f/b.md", "beta");
    let store = scan_notes(cx, Arc::clone(&fs) as Arc<dyn Fs>);
    let (f, b) = (entry_id(&store, cx, "f"), entry_id(&store, cx, "b"));
    let buffer = opened(&store, cx, b).await;
    cx.run_until_parked();
    // Held, so no walk lists the move before the rename's update.
    let scan = fs.block_read_dir("/vault");
    let link = fs.block_after_rename("/vault/f");

    let folder = store.update(cx, |store, cx| store.rename(f, "g", cx));
    cx.run_until_parked();
    let child = store.update(cx, |store, cx| store.rename(b, "x", cx));
    cx.run_until_parked();
    link.release();
    cx.run_until_parked();
    edit(&buffer, cx, "X");
    autosave(cx);

    assert_eq!(folder.now_or_never(), Some(true));
    assert_eq!(child.now_or_never(), Some(true));
    assert_eq!(listed(&store, cx, b), Some(PathBuf::from("g/x.md")));
    assert_eq!(disk(&fs), ["/vault/g", "/vault/g/x.md"].map(PathBuf::from));
    assert_eq!(
        fs.read_to_string(Path::new("/vault/g/x.md")).as_deref(),
        Some("Xbeta")
    );
    scan.release();
}

/// Three renames down one branch, issued in one update, the innermost folder first.
#[gpui::test]
async fn three_nested_renames_issued_at_once_land_in_order(cx: &mut TestAppContext) {
    let fs = Arc::new(MemFs::new());
    fs.insert_file("/vault/f/h/c.md", "gamma");
    let store = scan_notes(cx, Arc::clone(&fs) as Arc<dyn Fs>);
    let (f, h, c) = (
        entry_id(&store, cx, "f"),
        entry_id(&store, cx, "h"),
        entry_id(&store, cx, "c"),
    );
    let buffer = opened(&store, cx, c).await;
    cx.run_until_parked();
    let scan = fs.block_read_dir("/vault");

    let renames = store.update(cx, |store, cx| {
        [
            store.rename(h, "k", cx),
            store.rename(f, "g", cx),
            store.rename(c, "d", cx),
        ]
    });
    cx.run_until_parked();
    edit(&buffer, cx, "X");
    autosave(cx);

    for renamed in renames {
        assert_eq!(renamed.now_or_never(), Some(true));
    }
    assert_eq!(listed(&store, cx, c), Some(PathBuf::from("g/k/d.md")));
    assert_eq!(
        disk(&fs),
        ["/vault/g", "/vault/g/k", "/vault/g/k/d.md"].map(PathBuf::from)
    );
    assert_eq!(
        fs.read_to_string(Path::new("/vault/g/k/d.md")).as_deref(),
        Some("Xgamma")
    );
    scan.release();
}
