//! Every failed operation on a note reports the note it was queued for (quit-and-failures spec, Q9).

use std::cell::RefCell;
use std::io::ErrorKind;
use std::rc::Rc;
use std::sync::Arc;

use gpui::TestAppContext;
use inkra_vault::mem_fs::MemFs;

use crate::test_support::{edit, opened, two_notes};
use crate::vault::store::AUTOSAVE_DELAY;
use crate::vault::{Cause, Failed, Failure, NoteStore, Op};

type Report = (Op, Option<String>, Option<ErrorKind>);

/// How a row fails `a`: an operation the store reports as `Failed`, or the store's `close`.
#[derive(Debug, Clone, Copy)]
enum Row {
    Reported(Op),
    Flushed,
}

/// What a failure says: its op, its title, and its cause's io kind (`None` for `NoPath` and `Unsaved`).
pub(super) fn report(failure: &Failure) -> Report {
    let kind = match failure.cause() {
        Cause::Fs(error) => error.io_kind(),
        Cause::NoPath | Cause::Unsaved => None,
    };
    (failure.op(), failure.title().map(str::to_owned), kind)
}

/// Fails `a` as `row` says in a fresh vault; what the store reported.
async fn reports_of(row: Row, cx: &mut TestAppContext) -> Vec<Report> {
    let fs = Arc::new(MemFs::new());
    let (notes, a, _b) = two_notes(cx, &fs);
    let reports = Rc::new(RefCell::new(Vec::new()));
    let _guard = cx.update(|cx| {
        let reports = Rc::clone(&reports);
        cx.subscribe(&notes, move |_, event: &Failed, _| {
            reports.borrow_mut().push(report(&event.failure));
        })
    });

    let Row::Reported(op) = row else {
        let buffer = opened(&notes, cx, a).await;
        fs.make_unwritable("/vault/a.md");
        edit(&buffer, cx, "x");
        let failures = notes.update(cx, NoteStore::close).await;
        reports.borrow_mut().extend(failures.iter().map(report));
        return reports.take();
    };
    match op {
        Op::Save => {
            let buffer = opened(&notes, cx, a).await;
            fs.make_unwritable("/vault/a.md");
            edit(&buffer, cx, "x");
            cx.executor().advance_clock(AUTOSAVE_DELAY);
        }
        Op::Rename => {
            fs.make_uncreatable("/vault/z.md");
            let renamed = notes.update(cx, |notes, cx| notes.rename(a, "z", cx));
            cx.run_until_parked();
            assert!(!renamed.await);
        }
        Op::Open => {
            fs.make_unreadable("/vault/a.md");
            let opened = notes.update(cx, |notes, cx| notes.open_note(a, cx));
            cx.run_until_parked();
            assert!(opened.await.is_none());
        }
        Op::Trash => {
            fs.make_untrashable("/vault/a.md");
            let trashed = notes.update(cx, |notes, cx| notes.trash(a, cx));
            cx.run_until_parked();
            assert!(!trashed.await);
        }
    }
    cx.run_until_parked();
    reports.take()
}

#[gpui::test]
async fn every_failed_operation_names_the_note_it_was_queued_for(cx: &mut TestAppContext) {
    let rows = [Op::Save, Op::Rename, Op::Open, Op::Trash]
        .map(|op| (Row::Reported(op), op))
        .into_iter()
        .chain([(Row::Flushed, Op::Save)]);
    for (row, op) in rows {
        assert_eq!(
            reports_of(row, cx).await,
            [(op, Some("a".to_owned()), Some(ErrorKind::PermissionDenied))],
            "{row:?}"
        );
    }
}
