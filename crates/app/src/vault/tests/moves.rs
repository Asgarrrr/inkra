use std::path::Path;
use std::sync::Arc;

use gpui::TestAppContext;
use inkra_vault::mem_fs::MemFs;
use inkra_vault::{Fs, New};

use crate::test_support::{edit, entry_id, opened, scan_notes, two_notes};
use crate::vault::store::AUTOSAVE_DELAY;
use crate::vault::{Cause, Created, NoteStore, Op};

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
        "the vault still lists a.md: the flush must not recreate it"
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
async fn the_move_is_dropped_once_the_rename_rescan_lands(cx: &mut TestAppContext) {
    let fs = Arc::new(MemFs::new());
    let (store, a, _b) = two_notes(cx, &fs);
    opened(&store, cx, a).await;
    let gate = fs.block_read_dir("/vault");

    drop(store.update(cx, |store, cx| store.rename(a, "z", cx)));
    gate.release();
    cx.run_until_parked();

    assert!(
        store.read_with(cx, |store, _| store.moves.is_empty()),
        "a dropped rename task must not skip the cleanup"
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
