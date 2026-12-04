//! The test feature colours a note from its listener, which hears each change once (decoration
//! layer spec, D4).

use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{AppContext, Focusable, TestAppContext, VisualTestContext, WindowHandle};
use inkra_text::Buffer;
use inkra_vault::mem_fs::MemFs;

use super::features::{shell_with, switch};
use super::{at, editor, open};
use crate::decorations::{self, LayerDecl, LayerId};
use crate::feature::fakes::{self, CATALOG, TODO_CATALOG, TODO_DECL, TODO_FAKE, TODO_LAYER};
use crate::feature::{FeatureId, Manifest, Registry};
use crate::settings::Switches;
use crate::shell::AppShell;
use crate::test_support;

/// `/vault/a.md` holding `text`, open and focused behind a launched shell with `catalog`, and its disk.
pub(super) fn opened(
    cx: &mut TestAppContext,
    catalog: &'static [&'static Manifest],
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

const DELAY: Duration = Duration::from_millis(50);

fn warning_runs(window: WindowHandle<AppShell>, cx: &mut VisualTestContext) -> Vec<(usize, bool)> {
    let editor = editor(&window, cx);
    cx.update(|_, cx| editor.read(cx).warning_runs(cx))
}

#[gpui::test]
fn the_test_feature_colours_its_words_once_launched(cx: &mut TestAppContext) {
    let (_, window, mut visual) = opened(cx, TODO_CATALOG, "a TODO b TODO\n");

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
    let (_, window, mut visual) = opened(cx, TODO_CATALOG, "TODO a TODO\n");

    assert_eq!(fakes::heard(), ["opened+fresh"]);
    assert_eq!(
        warning_runs(window, &mut visual),
        [(4, true), (3, false), (4, true)]
    );
}

#[gpui::test]
fn each_change_is_heard_once(cx: &mut TestAppContext) {
    let (_, _window, mut visual) = opened(cx, TODO_CATALOG, "a TODO b TODO\n");
    assert_eq!(fakes::heard(), ["opened+fresh"]);

    visual.simulate_input("x");
    visual.run_until_parked();
    assert_eq!(fakes::heard(), ["edited"]);
}

#[gpui::test]
fn a_change_outside_the_gates_is_heard(cx: &mut TestAppContext) {
    let (_, window, mut visual) = opened(cx, TODO_CATALOG, "a TODO b TODO\n");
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
    let (_, _window, mut visual) = opened(cx, CATALOG, "a TODO b TODO\n");

    visual.simulate_input("x");
    visual.run_until_parked();
    assert_eq!(visual.update(|_, cx| decorations::tracked(cx)), 0);
}

/// The publish computed after `T` lands after `!` is typed, mapped past it; the one after `!` has
/// not landed yet.
#[gpui::test]
fn a_late_publish_lands_mapped(cx: &mut TestAppContext) {
    fakes::set_delay(Some(DELAY));
    let (_, window, mut visual) = opened(cx, TODO_CATALOG, "ODO\n");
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
    let (_, window, mut visual) = opened(cx, TODO_CATALOG, "a TODO b TODO\n");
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
    cx.update(fakes::declare_todo);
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

#[gpui::test]
fn switching_off_removes_the_colours_and_on_restores_them(cx: &mut TestAppContext) {
    let (fs, window, mut visual) = opened(cx, TODO_CATALOG, "a TODO b TODO\n");

    switch(&fs, "todo_fake", false, &mut visual);
    assert_eq!(warning_runs(window, &mut visual), [(13, false)]);

    fakes::heard();
    switch(&fs, "todo_fake", true, &mut visual);
    assert_eq!(fakes::heard().last(), Some(&"lost"));
    assert_eq!(
        warning_runs(window, &mut visual),
        [(2, false), (4, true), (3, false), (4, true)]
    );
}

/// The publish computed after `x` is typed outlives the switch off, which drops it (D10).
#[gpui::test]
fn a_late_publish_after_the_switch_off_draws_nothing(cx: &mut TestAppContext) {
    fakes::set_delay(Some(DELAY));
    let (fs, window, mut visual) = opened(cx, TODO_CATALOG, "a TODO b\n");
    visual.executor().advance_clock(DELAY);
    visual.simulate_keystrokes("cmd-up");

    visual.simulate_input("x");
    switch(&fs, "todo_fake", false, &mut visual);
    visual.executor().advance_clock(DELAY);
    visual.run_until_parked();

    assert_eq!(warning_runs(window, &mut visual), [(9, false)]);
    let buffer =
        editor(&window, &mut visual).read_with(&visual, |editor, _| editor.buffer().clone());
    let colors = visual.update(|_, cx| {
        let len = buffer.read(cx).len();
        decorations::drawn(&buffer, cx).colors_in(at(0)..len).len()
    });
    assert_eq!(colors, 0);
}

/// Pins that a publish from before an off/on switch needs no generation: the edits made while off
/// reached its chunk, so it lands nothing (code highlighting spec, S2b deviation 1), and the
/// republish on `Lost` then draws the current text (D10).
#[gpui::test]
fn a_late_publish_across_an_off_on_switch_skips_the_chunk_an_edit_reached(cx: &mut TestAppContext) {
    fakes::set_delay(Some(DELAY));
    let (fs, window, mut visual) = opened(cx, TODO_CATALOG, "a TODO b TODO c\n");
    visual.executor().advance_clock(DELAY);
    visual.simulate_keystrokes("cmd-up");

    visual.simulate_input("x");
    switch(&fs, "todo_fake", false, &mut visual);
    let buffer =
        editor(&window, &mut visual).read_with(&visual, |editor, _| editor.buffer().clone());
    buffer.update(&mut visual, |buffer, cx| {
        buffer.transact_at(Instant::now(), |buffer| {
            buffer.insert(at(3), "TODO ");
            buffer.delete(at(15)..at(19));
        });
        cx.notify();
    });
    visual.executor().advance_clock(DELAY / 2);
    switch(&fs, "todo_fake", true, &mut visual);

    visual.executor().advance_clock(DELAY / 2);
    visual.run_until_parked();
    assert_eq!(warning_runs(window, &mut visual), [(17, false)]);

    visual.executor().advance_clock(DELAY / 2);
    visual.run_until_parked();
    assert_eq!(
        warning_runs(window, &mut visual),
        [(3, false), (4, true), (1, false), (4, true), (5, false)]
    );
}

/// A layer of a feature no catalog holds, declared by hand.
static OTHER: LayerDecl = LayerDecl {
    id: LayerId::new(FeatureId::new("other_fake"), "other"),
    open: None,
};

/// `todo` moves from rank 0 to rank 1 and keeps its listener and its switch; `other`, new, starts
/// off with none.
#[gpui::test]
fn a_layer_declared_again_keeps_its_listener_and_its_switch(cx: &mut TestAppContext) {
    let (_, window, mut visual) = opened(cx, TODO_CATALOG, "a TODO b\n");
    fakes::heard();

    visual.update(|_, cx| decorations::install([&OTHER, &TODO_DECL], [TODO_FAKE.id], cx));
    visual.simulate_input("x");
    visual.run_until_parked();

    assert_eq!(fakes::heard(), ["opened", "edited"]);
    assert_eq!(
        warning_runs(window, &mut visual),
        [(2, false), (4, true), (2, false)]
    );
}

/// Left out, `todo` loses its listener: declared and switched on again, it hears nothing.
#[gpui::test]
fn a_layer_left_out_loses_its_listener(cx: &mut TestAppContext) {
    let (_, window, mut visual) = opened(cx, TODO_CATALOG, "a TODO b\n");
    fakes::heard();

    for (layers, typed) in [([&OTHER], "x"), ([&TODO_DECL], "y")] {
        visual.update(|_, cx| decorations::install(layers, [TODO_FAKE.id], cx));
        visual.simulate_input(typed);
        visual.run_until_parked();
    }

    assert_eq!(fakes::heard(), Vec::<&str>::new());
    assert_eq!(warning_runs(window, &mut visual), [(8, false)]);
}

/// Switched off before the note opens: `sync` leaves the buffer untracked, typing included.
#[gpui::test]
fn every_layer_off_tracks_no_buffer(cx: &mut TestAppContext) {
    let (fs, window, mut visual) =
        shell_with(cx, Registry::new(TODO_CATALOG, &Switches::default()));
    visual.run_until_parked();
    switch(&fs, "todo_fake", false, &mut visual);
    fs.insert_file("/vault/b.md", "a TODO b\n");
    visual.run_until_parked();
    let notes = window
        .update(&mut visual, |shell, _, _| shell.notes.clone())
        .unwrap();
    let b = test_support::entry_id(&notes, &mut visual, "b");
    open(&window, &mut visual, b);
    let editor = editor(&window, &mut visual);
    window
        .update(&mut visual, |_, window, cx| {
            window.focus(&editor.focus_handle(cx), cx);
        })
        .unwrap();
    visual.simulate_input("x");
    visual.run_until_parked();

    assert_eq!(visual.update(|_, cx| decorations::tracked(cx)), 0);
}
