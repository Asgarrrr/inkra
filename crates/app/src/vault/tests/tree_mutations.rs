//! Our rename, trash and create in the order the disk saw them, under `NoteStore::tree_mutations`,
//! and the quit flush that closes the store to renames (quit-and-failures spec, Q7).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use futures::FutureExt as _;
use futures::executor::block_on;
use gpui::TestAppContext;
use inkra_vault::mem_fs::MemFs;
use inkra_vault::{Fs, New};

use super::moves::listed;
use crate::test_support::{autosave, edit, entry_id, failures, opened, scan_notes, two_notes};
use crate::vault::{Created, NoteStore};

#[gpui::test]
async fn a_create_under_a_note_is_refused(cx: &mut TestAppContext) {
    let fs = Arc::new(MemFs::new());
    let (store, a, _) = two_notes(cx, &fs);

    let created = store.update(cx, |store, cx| store.create(Some(a), New::Note, "d", cx));

    assert!(matches!(created.await, Ok(Created::Refused)));
    assert_eq!(disk(&fs), ["/vault/a.md", "/vault/b.md"].map(PathBuf::from));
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
