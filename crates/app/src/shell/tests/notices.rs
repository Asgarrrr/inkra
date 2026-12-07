//! The one line reporting a failure: failed saves, renames, opens and trashes, and a preserved conflict (quit-and-failures spec, Q9).

use std::io::ErrorKind;
use std::path::Path;
use std::time::Duration;

use gpui::{Modifiers, TestAppContext, VisualTestContext, WindowHandle};
use inkra_vault::mem_fs::MemFs;

use super::session_writes::wait;
use super::{ab_focused, open, shell_focused};
use crate::shell::AppShell;
use crate::test_support::conflicts;
use crate::vault::{AUTOSAVE_DELAY, Op};

pub(super) fn notice(
    window: &WindowHandle<AppShell>,
    cx: &mut VisualTestContext,
) -> Option<String> {
    window
        .update(cx, |shell, _, _| {
            shell.notice.as_ref().map(|notice| notice.text.to_string())
        })
        .unwrap()
}

/// `a` open and edited, its save failing for good.
fn failed_save(
    cx: &mut TestAppContext,
) -> (
    WindowHandle<AppShell>,
    VisualTestContext,
    std::sync::Arc<MemFs>,
) {
    let (fs, window, mut visual, a, _b) = ab_focused(cx);
    fs.make_unwritable("/vault/a.md");
    open(&window, &mut visual, a);
    visual.simulate_input("x");
    wait(&mut visual, AUTOSAVE_DELAY);
    (window, visual, fs)
}

#[gpui::test]
fn a_failed_save_shows_a_notice_with_the_note_and_the_reason(cx: &mut TestAppContext) {
    let (window, mut visual, _fs) = failed_save(cx);

    assert_eq!(
        notice(&window, &mut visual).as_deref(),
        Some("Couldn't save “a”: permission denied")
    );
    assert!(visual.debug_bounds("notice").is_some());
}

#[gpui::test]
fn the_dismiss_button_clears_the_notice(cx: &mut TestAppContext) {
    let (window, mut visual, _fs) = failed_save(cx);
    let button = visual
        .debug_bounds("notice-dismiss")
        .expect("the notice has a dismiss button");

    visual.simulate_click(button.center(), Modifiers::none());
    visual.run_until_parked();

    assert_eq!(notice(&window, &mut visual), None);
    assert_eq!(visual.debug_bounds("notice"), None);
}

#[gpui::test]
fn the_next_landed_save_of_that_note_clears_its_notice(cx: &mut TestAppContext) {
    let (fs, window, mut visual, a, _b) = ab_focused(cx);
    fs.fail_next_saves("/vault/a.md", 1, ErrorKind::PermissionDenied);
    open(&window, &mut visual, a);
    visual.simulate_input("x");
    wait(&mut visual, AUTOSAVE_DELAY);
    assert!(notice(&window, &mut visual).is_some(), "the save failed");

    visual.simulate_input("y");
    wait(&mut visual, AUTOSAVE_DELAY);

    assert_eq!(notice(&window, &mut visual), None);
}

#[gpui::test]
async fn a_failed_rename_shows_a_notice(cx: &mut TestAppContext) {
    let (fs, window, mut visual, a, _b) = ab_focused(cx);
    fs.make_uncreatable("/vault/z.md");
    let notes = window
        .update(&mut visual, |shell, _, _| shell.notes.clone())
        .unwrap();

    let renamed = notes.update(&mut visual, |notes, cx| notes.rename(a, "z", cx));
    visual.run_until_parked();
    assert!(!renamed.await);

    assert_eq!(
        notice(&window, &mut visual).as_deref(),
        Some("Couldn't rename “a”: permission denied")
    );
}

#[gpui::test]
async fn a_failed_trash_shows_a_notice_with_the_note_and_the_reason(cx: &mut TestAppContext) {
    let (fs, window, mut visual, a, b) = ab_focused(cx);
    let notes = window
        .update(&mut visual, |shell, _, _| shell.notes.clone())
        .unwrap();
    open(&window, &mut visual, a);
    fs.make_untrashable("/vault/a.md");
    fs.make_untrashable("/vault/b.md");

    let trashed = notes.update(&mut visual, |notes, cx| notes.trash(a, cx));
    visual.run_until_parked();
    assert!(!trashed.await);
    assert_eq!(
        notice(&window, &mut visual).as_deref(),
        Some("Couldn't move “a” to the Trash: permission denied")
    );

    let trashed = notes.update(&mut visual, |notes, cx| notes.trash(b, cx));
    visual.run_until_parked();
    assert!(!trashed.await);
    assert_eq!(
        notice(&window, &mut visual).as_deref(),
        Some("Couldn't move “b” to the Trash: permission denied"),
        "a note never opened reports too"
    );
}

#[gpui::test]
async fn a_trash_refused_after_a_failed_save_says_why(cx: &mut TestAppContext) {
    let (fs, window, mut visual, a, _b) = ab_focused(cx);
    let notes = window
        .update(&mut visual, |shell, _, _| shell.notes.clone())
        .unwrap();
    open(&window, &mut visual, a);
    visual.simulate_input("x");
    fs.make_unwritable("/vault/a.md");

    let trashed = notes.update(&mut visual, |notes, cx| notes.trash(a, cx));
    visual.run_until_parked();
    assert!(!trashed.await);
    assert_eq!(
        notice(&window, &mut visual).as_deref(),
        Some("Couldn't move “a” to the Trash: it has unsaved changes.")
    );
}

#[gpui::test]
async fn a_trash_refused_for_unsaved_changes_clears_its_notice_on_a_landed_save(
    cx: &mut TestAppContext,
) {
    let (fs, window, mut visual, a, _b) = ab_focused(cx);
    let notes = window
        .update(&mut visual, |shell, _, _| shell.notes.clone())
        .unwrap();
    open(&window, &mut visual, a);
    visual.simulate_input("x");
    fs.fail_next_saves("/vault/a.md", 1, ErrorKind::PermissionDenied);
    let trashed = notes.update(&mut visual, |notes, cx| notes.trash(a, cx));
    visual.run_until_parked();
    assert!(!trashed.await);
    assert!(
        notice(&window, &mut visual).is_some(),
        "the trash was refused"
    );

    visual.simulate_input("y");
    wait(&mut visual, AUTOSAVE_DELAY);

    assert_eq!(
        fs.read_to_string(Path::new("/vault/a.md")).as_deref(),
        Some("alphaxy")
    );
    assert_eq!(notice(&window, &mut visual), None);
}

/// `op` failed on `a`, then a save of `a` landed; the notice left.
async fn notice_after_a_landed_save(op: Op, cx: &mut TestAppContext) -> Option<String> {
    let (fs, window, mut visual, a, _b) = ab_focused(cx);
    let notes = window
        .update(&mut visual, |shell, _, _| shell.notes.clone())
        .unwrap();
    match op {
        Op::Save => fs.fail_next_saves("/vault/a.md", 1, ErrorKind::PermissionDenied),
        Op::Rename => {
            fs.make_uncreatable("/vault/z.md");
            let renamed = notes.update(&mut visual, |notes, cx| notes.rename(a, "z", cx));
            visual.run_until_parked();
            assert!(!renamed.await);
        }
        Op::Open => {
            fs.make_unreadable("/vault/a.md");
            open(&window, &mut visual, a);
            fs.make_readable("/vault/a.md");
        }
        Op::Trash => {
            fs.make_untrashable("/vault/a.md");
            let trashed = notes.update(&mut visual, |notes, cx| notes.trash(a, cx));
            visual.run_until_parked();
            assert!(!trashed.await);
        }
    }
    open(&window, &mut visual, a);
    for typed in ["x", "y"] {
        visual.simulate_input(typed);
        wait(&mut visual, AUTOSAVE_DELAY);
    }
    assert_ne!(
        fs.read_to_string(Path::new("/vault/a.md")).as_deref(),
        Some("alpha"),
        "a save of `a` landed"
    );
    notice(&window, &mut visual)
}

#[gpui::test]
async fn a_failed_save_notice_clears_on_a_landed_save(cx: &mut TestAppContext) {
    assert_eq!(notice_after_a_landed_save(Op::Save, cx).await, None);
}

#[gpui::test]
async fn a_failed_rename_notice_survives_a_landed_save(cx: &mut TestAppContext) {
    assert_eq!(
        notice_after_a_landed_save(Op::Rename, cx).await.as_deref(),
        Some("Couldn't rename “a”: permission denied")
    );
}

#[gpui::test]
async fn a_failed_open_notice_survives_a_landed_save(cx: &mut TestAppContext) {
    assert_eq!(
        notice_after_a_landed_save(Op::Open, cx).await.as_deref(),
        Some("Couldn't open “a”: permission denied")
    );
}

#[gpui::test]
async fn a_failed_trash_notice_survives_a_landed_save(cx: &mut TestAppContext) {
    assert_eq!(
        notice_after_a_landed_save(Op::Trash, cx).await.as_deref(),
        Some("Couldn't move “a” to the Trash: permission denied")
    );
}

#[gpui::test]
fn a_preserved_conflict_shows_a_notice_naming_the_copy(cx: &mut TestAppContext) {
    let (fs, window, mut visual, a, _b) = ab_focused(cx);
    let notes = window
        .update(&mut visual, |shell, _, _| shell.notes.clone())
        .unwrap();
    let (preserved, _guard) = conflicts(&notes, cx);
    open(&window, &mut visual, a);
    fs.insert_file("/vault/a.md", "theirs");

    visual.simulate_input("x");
    wait(&mut visual, AUTOSAVE_DELAY);

    visual.simulate_input("y");
    wait(&mut visual, AUTOSAVE_DELAY);

    let copy = preserved.borrow()[0]
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    assert_eq!(
        notice(&window, &mut visual),
        Some(format!(
            "“a” changed on disk while you edited it. The disk version is kept as “{copy}”."
        ))
    );
}

#[gpui::test]
fn a_kept_conflict_notice_survives_the_retry_that_follows_the_failure(cx: &mut TestAppContext) {
    let (fs, window, mut visual, a, _b) = ab_focused(cx);
    let notes = window
        .update(&mut visual, |shell, _, _| shell.notes.clone())
        .unwrap();
    let (preserved, _guard) = conflicts(&notes, cx);
    open(&window, &mut visual, a);
    fs.insert_file("/vault/a.md", "theirs");
    fs.fail_next_saves_after_preserve("/vault/a.md", 1, ErrorKind::Interrupted);

    visual.simulate_input("x");
    wait(&mut visual, AUTOSAVE_DELAY);
    wait(&mut visual, Duration::from_secs(1));

    assert_eq!(
        fs.read_to_string(Path::new("/vault/a.md")).as_deref(),
        Some("alphax")
    );
    let copy = preserved.borrow()[0]
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    assert_eq!(
        notice(&window, &mut visual),
        Some(format!(
            "“a” changed on disk while you edited it. The disk version is kept as “{copy}”."
        ))
    );
}

#[gpui::test]
fn a_note_that_cannot_be_read_shows_a_notice(cx: &mut TestAppContext) {
    let (fs, window, mut visual, a, _b) = ab_focused(cx);
    fs.make_unreadable("/vault/a.md");

    open(&window, &mut visual, a);

    assert_eq!(
        notice(&window, &mut visual).as_deref(),
        Some("Couldn't open “a”: permission denied")
    );
}

#[gpui::test]
fn a_refused_watch_shows_a_notice_at_start(cx: &mut TestAppContext) {
    let fs = std::sync::Arc::new(MemFs::new());
    fs.insert_file("/vault/a.md", "alpha");
    fs.make_unwatchable("/vault");

    let (window, _notes, mut visual) = shell_focused(cx, &fs);

    assert_eq!(
        notice(&window, &mut visual).as_deref(),
        Some("Inkra can't follow changes made outside the app: permission denied")
    );
}
