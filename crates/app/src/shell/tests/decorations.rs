//! The test feature colours a note from its listener, which hears each change once (decoration
//! layer spec, D4).

use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{AppContext, Focusable, TestAppContext, VisualTestContext, WindowHandle};
use inkra_markdown::ParsedText;
use inkra_text::Buffer;
use inkra_vault::mem_fs::MemFs;

use super::features::shell_with;
use super::{at, editor, open};
use crate::decorations;
use crate::feature::fakes::{self, CATALOG, TODO_CATALOG, TODO_DECL, TODO_LAYER};
use crate::feature::{Catalog, Registry};
use crate::settings::Switches;
use crate::shell::AppShell;
use crate::test_support;

/// `/vault/a.md` holding `text`, open and focused behind a launched shell with `catalog`, and its disk.
pub(super) fn opened(
    cx: &mut TestAppContext,
    catalog: &'static Catalog,
    text: &str,
) -> (Arc<MemFs>, WindowHandle<AppShell>, VisualTestContext) {
    let (fs, window, mut visual) = shell_with(cx, Registry::new(catalog, &Switches::default()));
    fs.insert_file("/vault/a.md", text);
    visual.run_until_parked();
    let notes = window
        .update(&mut visual, |shell, _, _| shell.notes.clone())
        .unwrap();
    let a = test_support::entry_id(&notes, &mut visual, "a");
    open(&window, &mut visual, a);
    let editor = editor(&window, &mut visual);
    window
        .update(&mut visual, |_, window, cx| {
            window.focus(&editor.focus_handle(cx), cx);
        })
        .unwrap();
    visual.run_until_parked();
    (fs, window, visual)
}

pub(super) const DELAY: Duration = Duration::from_millis(50);

pub(super) fn warning_runs(
    window: WindowHandle<AppShell>,
    cx: &mut VisualTestContext,
) -> Vec<(usize, bool)> {
    let editor = editor(&window, cx);
    cx.update(|_, cx| editor.read(cx).warning_runs(cx))
}

#[gpui::test]
fn the_test_feature_colours_its_words_once_launched(cx: &mut TestAppContext) {
    let (_, window, mut visual) = opened(cx, &TODO_CATALOG, "a TODO b TODO\n");

    assert_eq!(
        warning_runs(window, &mut visual),
        [(2, false), (4, true), (3, false), (4, true)]
    );
}

/// The listener publishes nothing: every colour comes from the open function's chunks.
#[gpui::test]
fn a_note_opens_with_the_colours_and_seed_from_its_open_function(cx: &mut TestAppContext) {
    fakes::set_silent(true);
    fakes::set_unbounded(true);
    let (_, window, mut visual) = opened(cx, &TODO_CATALOG, "TODO a TODO\n");

    assert_eq!(fakes::heard(), ["opened+fresh"]);
    assert_eq!(
        warning_runs(window, &mut visual),
        [(4, true), (3, false), (4, true)]
    );
}

#[gpui::test]
fn each_change_is_heard_once(cx: &mut TestAppContext) {
    let (_, _window, mut visual) = opened(cx, &TODO_CATALOG, "a TODO b TODO\n");
    assert_eq!(fakes::heard(), ["opened+fresh"]);

    visual.simulate_input("x");
    visual.run_until_parked();
    assert_eq!(fakes::heard(), ["edited"]);
}

#[gpui::test]
fn a_change_outside_the_gates_is_heard(cx: &mut TestAppContext) {
    let (_, window, mut visual) = opened(cx, &TODO_CATALOG, "a TODO b TODO\n");
    fakes::heard();

    let buffer =
        editor(&window, &mut visual).read_with(&visual, |editor, _| editor.buffer().clone());
    buffer.update(&mut visual, |buffer, cx| {
        buffer.transact_at(Instant::now(), |buffer| buffer.insert(at(0), "TODO "));
        cx.notify();
    });
    visual.run_until_parked();

    assert_eq!(fakes::heard(), ["edited"]);
    assert_eq!(
        warning_runs(window, &mut visual),
        [(4, true), (3, false), (4, true), (3, false), (4, true)]
    );
}

#[gpui::test]
fn a_feature_without_layers_tracks_no_buffer(cx: &mut TestAppContext) {
    let (_, _window, mut visual) = opened(cx, &CATALOG, "a TODO b TODO\n");

    visual.simulate_input("x");
    visual.run_until_parked();
    assert_eq!(visual.update(|_, cx| decorations::tracked(cx)), 0);
}

/// The publish computed after `T` lands after `!` is typed, mapped past it; the one after `!` has
/// not landed yet.
#[gpui::test]
fn a_late_publish_lands_mapped(cx: &mut TestAppContext) {
    fakes::set_delay(Some(DELAY));
    let (_, window, mut visual) = opened(cx, &TODO_CATALOG, "ODO\n");
    visual.executor().advance_clock(DELAY);
    visual.simulate_keystrokes("cmd-up");

    visual.simulate_input("T");
    visual.executor().advance_clock(DELAY / 2);
    visual.simulate_keystrokes("cmd-up");
    visual.simulate_input("!");
    visual.executor().advance_clock(DELAY / 2);
    visual.run_until_parked();
    assert_eq!(warning_runs(window, &mut visual), [(1, false), (4, true)]);

    visual.executor().advance_clock(DELAY);
    visual.run_until_parked();
    assert_eq!(warning_runs(window, &mut visual), [(1, false), (4, true)]);
}

/// The publish computed at open lands past the log, after the listener republished on `Lost`.
#[gpui::test]
fn an_overflow_sends_lost_and_a_full_publish_restores_the_colours(cx: &mut TestAppContext) {
    fakes::set_delay(Some(DELAY));
    let (_, window, mut visual) = opened(cx, &TODO_CATALOG, "a TODO b TODO\n");
    fakes::set_delay(None);

    let buffer =
        editor(&window, &mut visual).read_with(&visual, |editor, _| editor.buffer().clone());
    buffer.update(&mut visual, |buffer, cx| {
        buffer.transact_at(Instant::now(), |buffer| {
            for _ in 0..300 {
                buffer.insert(at(14), "x");
            }
        });
        cx.notify();
    });
    visual.executor().advance_clock(DELAY);
    visual.run_until_parked();

    assert_eq!(fakes::heard().last(), Some(&"lost"));
    assert_eq!(
        warning_runs(window, &mut visual),
        [(2, false), (4, true), (3, false), (4, true)]
    );
}

/// The release drops the entry, and the delayed publish, holding the buffer weakly, brings none
/// back (D9).
#[gpui::test]
fn a_released_buffer_drops_its_entry_and_a_late_publish_is_a_no_op(cx: &mut TestAppContext) {
    fakes::set_delay(Some(DELAY));
    cx.update(fakes::install_todo);
    let _listening =
        cx.update(|cx| decorations::listen(TODO_LAYER, Rc::new(fakes::todo_listener), cx));
    let released = cx.new(|_| Buffer::new("TODO\n"));
    cx.update(|cx| decorations::sync(&released, cx));
    assert_eq!(cx.update(|cx| decorations::tracked(cx)), 1);

    // gpui releases a dropped entity when an update ends.
    cx.update(|_| drop(released));
    assert_eq!(cx.update(|cx| decorations::tracked(cx)), 0);

    cx.executor().advance_clock(DELAY);
    cx.run_until_parked();
    assert_eq!(cx.update(|cx| decorations::tracked(cx)), 0);
}

/// The layer goes off between the open functions' read and the landing, as a note's load may
/// straddle a switch: the landing makes no entry (deviation 12).
#[gpui::test]
fn a_landing_after_the_switch_off_tracks_no_buffer(cx: &mut TestAppContext) {
    cx.update(fakes::install_todo);
    let buffer = cx.new(|_| Buffer::new("TODO\n"));
    let opened = cx.update(|cx| {
        decorations::run_openers(&ParsedText::new("TODO\n".into()), &decorations::openers(cx))
    });

    cx.update(|cx| decorations::install([&TODO_DECL], [], cx));
    cx.update(|cx| decorations::seed(&buffer, opened, cx));

    assert_eq!(cx.update(|cx| decorations::tracked(cx)), 0);
}
