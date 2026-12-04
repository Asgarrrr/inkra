//! A layer switched with its feature: off drops its marks and its buffers, on colours the notes
//! shown again (decoration layer spec, D10 and deviation 12).

use std::time::Instant;

use gpui::{Focusable, TestAppContext, VisualTestContext};

use super::decorations::{DELAY, opened, warning_runs};
use super::features::{shell_with, switch};
use super::splits::{close, split};
use super::{at, editor, open};
use crate::decorations;
use crate::feature::Registry;
use crate::feature::fakes::wiring::{COUNT_CATALOG, COUNT_FAKE_VIEW, COUNT_LAYER};
use crate::feature::fakes::{self, TODO_CATALOG};
use crate::open::Open;
use crate::settings::Switches;
use crate::test_support;

#[gpui::test]
fn switching_off_removes_the_colours_and_on_restores_them(cx: &mut TestAppContext) {
    let (fs, window, mut visual) = opened(cx, &TODO_CATALOG, "a TODO b TODO\n");

    switch(&fs, "todo_fake", false, &mut visual);
    assert_eq!(warning_runs(window, &mut visual), [(13, false)]);

    fakes::heard();
    switch(&fs, "todo_fake", true, &mut visual);
    assert_eq!(fakes::heard().last(), Some(&"opened"));
    assert_eq!(
        warning_runs(window, &mut visual),
        [(2, false), (4, true), (3, false), (4, true)]
    );
}

/// The count fake's pane returns alone into the shown right dock, so its feature activates inside
/// the layout change, while its layer is still off (deviation 18): its new listener hears the note
/// once and colours it again.
#[gpui::test]
fn a_feature_woken_by_its_returning_pane_colours_the_note_again(cx: &mut TestAppContext) {
    let (fs, window, mut visual) = opened(cx, &COUNT_CATALOG, "a TODO b\n");
    let coloured = [(2, false), (4, true), (2, false)];
    let pane_shown = |visual: &mut VisualTestContext| {
        window
            .update(visual, |shell, _, _| shell.is_visible(COUNT_FAKE_VIEW))
            .unwrap()
    };
    assert!(pane_shown(&mut visual));
    assert_eq!(warning_runs(window, &mut visual), coloured);
    switch(&fs, "count_fake", false, &mut visual);
    assert_eq!(warning_runs(window, &mut visual), [(8, false)]);
    fakes::heard_on(COUNT_LAYER);

    switch(&fs, "count_fake", true, &mut visual);

    assert!(pane_shown(&mut visual));
    assert_eq!(fakes::heard_on(COUNT_LAYER), ["opened"]);
    assert_eq!(warning_runs(window, &mut visual), coloured);
}

/// The publish computed after `x` is typed outlives the switch off, which drops it (D10).
#[gpui::test]
fn a_late_publish_after_the_switch_off_draws_nothing(cx: &mut TestAppContext) {
    fakes::set_delay(Some(DELAY));
    let (fs, window, mut visual) = opened(cx, &TODO_CATALOG, "a TODO b\n");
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
    let (fs, window, mut visual) = opened(cx, &TODO_CATALOG, "a TODO b TODO c\n");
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

/// Four notes tracked, `b` and `d` shown in two groups. The switch off drops every entry and typing
/// makes none; the switch on lets each shown note hear one `opened` (deviation 12).
#[gpui::test]
fn the_last_switch_off_tracks_no_buffer(cx: &mut TestAppContext) {
    let (fs, window, mut visual) =
        shell_with(cx, Registry::new(&TODO_CATALOG, &Switches::default()));
    for name in ["a", "b", "c", "d"] {
        fs.insert_file(format!("/vault/{name}.md"), "a TODO b\n");
    }
    visual.run_until_parked();
    let notes = window
        .update(&mut visual, |shell, _, _| shell.notes.clone())
        .unwrap();
    let [a, b, c, d] =
        ["a", "b", "c", "d"].map(|name| test_support::entry_id(&notes, &mut visual, name));
    let new_tab = |id, visual: &mut VisualTestContext| {
        window
            .update(visual, |shell, _, cx| {
                shell.open(id, None, Open::NewTab, cx);
            })
            .unwrap();
        visual.run_until_parked();
    };
    open(&window, &mut visual, a);
    new_tab(b, &mut visual);
    split(&mut visual);
    new_tab(c, &mut visual);
    new_tab(d, &mut visual);
    let tracked = |visual: &mut VisualTestContext| visual.update(|_, cx| decorations::tracked(cx));
    assert_eq!(tracked(&mut visual), 4);

    switch(&fs, "todo_fake", false, &mut visual);
    assert_eq!(tracked(&mut visual), 0);
    let editor = editor(&window, &mut visual);
    window
        .update(&mut visual, |_, window, cx| {
            window.focus(&editor.focus_handle(cx), cx);
        })
        .unwrap();
    visual.simulate_input("x");
    visual.run_until_parked();
    assert_eq!(tracked(&mut visual), 0);

    fakes::heard();
    switch(&fs, "todo_fake", true, &mut visual);
    assert_eq!(fakes::heard(), ["opened", "opened"]);
    close(&mut visual);
}

/// Switched off before the note opens: `sync` leaves the buffer untracked, typing included.
#[gpui::test]
fn every_layer_off_tracks_no_buffer(cx: &mut TestAppContext) {
    let (fs, window, mut visual) =
        shell_with(cx, Registry::new(&TODO_CATALOG, &Switches::default()));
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
