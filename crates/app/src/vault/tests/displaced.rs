//! A row our rename displaces: the note listed at the destination, whose file left outside (watcher spec, F9).

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use futures::executor::block_on;
use gpui::{Entity, Subscription, TestAppContext};
use inkra_text::Buffer;
use inkra_vault::mem_fs::{Gate, MemFs};
use inkra_vault::{Departures, EntryId, Fs};

use super::gone::{gone_events, gone_path, ids_at, is_gone, text};
use crate::test_support::{autosave, conflicts, edit, entry_id, opened, scan_notes};
use crate::vault::{GoneChanged, NoteStore};

/// `z.md` (Y) and `a.md` (A), scanned; `z.md` deleted outside while the walk that would see it is
/// held, so the vault's row for Y is stale; then A renamed onto `z`.
struct Displaced {
    fs: Arc<MemFs>,
    notes: Entity<NoteStore>,
    y: EntryId,
    a: EntryId,
    y_buffer: Option<Entity<Buffer>>,
    /// The vault's `departures` before the rename.
    departures: Departures,
    scan: Gate,
    events: Rc<RefCell<Vec<GoneChanged>>>,
    _events: Subscription,
}

/// Which of Y and A are open before the rename.
struct Open {
    y: bool,
    a: bool,
}

/// With A open, A is edited and autosaved while the follow-up scan is held: a save of ours in the window.
async fn displaced(cx: &mut TestAppContext, open: Open) -> Displaced {
    let fs = Arc::new(MemFs::new());
    fs.insert_file("/vault/z.md", "zeta");
    fs.insert_file("/vault/a.md", "alpha");
    let notes = scan_notes(cx, Arc::clone(&fs) as Arc<dyn Fs>);
    let (y, a) = (entry_id(&notes, cx, "z"), entry_id(&notes, cx, "a"));
    let y_buffer = if open.y {
        Some(opened(&notes, cx, y).await)
    } else {
        None
    };
    let a_buffer = if open.a {
        Some(opened(&notes, cx, a).await)
    } else {
        None
    };
    cx.run_until_parked();
    let (events, subscription) = gone_events(&notes, cx);
    let scan = fs.block_read_dir("/vault");
    fs.remove(Path::new("/vault/z.md"));
    cx.run_until_parked();
    let departures = notes.read_with(cx, |notes, cx| {
        notes
            .vault()
            .expect("a vault")
            .read(cx)
            .departures()
            .clone()
    });

    assert!(notes.update(cx, |notes, cx| notes.rename(a, "z", cx)).await);
    if let Some(buffer) = a_buffer {
        edit(&buffer, cx, "X");
        autosave(cx);
    }
    Displaced {
        fs,
        notes,
        y,
        a,
        y_buffer,
        departures,
        scan,
        events,
        _events: subscription,
    }
}

#[gpui::test]
async fn a_displaced_open_note_turns_gone_like_a_vanished_file(cx: &mut TestAppContext) {
    let Displaced {
        fs,
        notes,
        y,
        y_buffer,
        scan,
        events,
        ..
    } = displaced(cx, Open { y: true, a: true }).await;
    let (preserved, _conflicts) = conflicts(&notes, cx);

    assert_eq!(*events.borrow(), [GoneChanged(y)], "at the rename's update");
    assert_eq!(gone_path(&notes, cx, y), Some(PathBuf::from("/vault/z.md")));
    assert_eq!(
        fs.read_to_string(Path::new("/vault/z.md")).as_deref(),
        Some("Xalpha")
    );
    assert_eq!(fs.read_to_string(Path::new("/vault/a.md")), None);
    scan.release();
    cx.run_until_parked();
    assert!(is_gone(&notes, cx, y), "its reclaim is refused: A is open");

    edit(&y_buffer.expect("Y is open"), cx, "Y");
    autosave(cx);
    let [copy] = &preserved.borrow()[..] else {
        panic!("A's bytes are preserved: {:?}", preserved.borrow());
    };
    assert_eq!(fs.read_to_string(copy).as_deref(), Some("Xalpha"));
    assert_eq!(
        fs.read_to_string(Path::new("/vault/z.md")).as_deref(),
        Some("Yzeta")
    );
}

#[gpui::test]
async fn a_displaced_closed_note_just_leaves(cx: &mut TestAppContext) {
    let Displaced {
        fs,
        notes,
        y,
        departures,
        events,
        scan,
        ..
    } = displaced(cx, Open { y: false, a: true }).await;
    let (listed, now) = notes.read_with(cx, |notes, cx| {
        let vault = notes.vault().expect("a vault").read(cx);
        (vault.entry(y).is_some(), vault.departures().clone())
    });

    assert!(!listed, "Y's id has no entry");
    assert_ne!(now, departures);
    assert!(events.borrow().is_empty(), "{:?}", events.borrow());
    assert_eq!(
        fs.read_to_string(Path::new("/vault/z.md")).as_deref(),
        Some("Xalpha")
    );
    assert_eq!(fs.read_to_string(Path::new("/vault/a.md")), None);
    scan.release();
}

/// F9's recorded limit: with ours closed, nothing tells the gone note the file at its path is not its own.
#[gpui::test]
async fn a_displaced_open_note_reclaims_the_path_when_ours_is_closed(cx: &mut TestAppContext) {
    let Displaced {
        fs,
        notes,
        y,
        a,
        y_buffer,
        scan,
        ..
    } = displaced(cx, Open { y: true, a: false }).await;
    let identity = block_on(fs.load(Path::new("/vault/z.md")))
        .expect("A's file")
        .identity;
    scan.release();
    cx.run_until_parked();

    assert!(!is_gone(&notes, cx, y));
    assert_eq!(ids_at(&notes, cx, "z.md"), [y]);
    notes.read_with(cx, |notes, cx| {
        let vault = notes.vault().expect("a vault").read(cx);
        assert_eq!(vault.id_for(identity), Some(y), "Y holds A's inode");
        assert!(vault.entry(a).is_none(), "A's id has no entry");
    });
    assert_eq!(text(&y_buffer.expect("Y is open"), cx), "alpha");
}

#[gpui::test]
async fn trashing_a_displaced_gone_note_leaves_the_file_at_its_path(cx: &mut TestAppContext) {
    let Displaced {
        fs, notes, y, scan, ..
    } = displaced(cx, Open { y: true, a: true }).await;
    assert!(is_gone(&notes, cx, y));

    assert!(notes.update(cx, |notes, cx| notes.trash(y, cx)).await);
    scan.release();
    cx.run_until_parked();

    assert!(notes.read_with(cx, |notes, _| notes.buffer_for(y).is_none()));
    assert_eq!(
        fs.read_to_string(Path::new("/vault/z.md")).as_deref(),
        Some("Xalpha")
    );
    assert_eq!(fs.trashed(Path::new("/vault/z.md")), None);
}
