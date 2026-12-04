//! The test feature colours a note from its listener, which hears each change once (decoration
//! layer spec, D4).

use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{App, AppContext, Focusable, TestAppContext, VisualTestContext, WindowHandle};
use inkra_markdown::ParsedText;
use inkra_text::Buffer;
use inkra_vault::mem_fs::MemFs;

use super::features::{shell_with, switch};
use super::splits::{close, split};
use super::{at, editor, open};
use crate::decorations::{self, LayerDecl, LayerId};
use crate::feature::fakes::{self, CATALOG, TODO_CATALOG, TODO_DECL, TODO_FAKE, TODO_LAYER};
use crate::feature::{Catalog, FeatureId, Registry};
use crate::open::Open;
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

const DELAY: Duration = Duration::from_millis(50);

fn warning_runs(window: WindowHandle<AppShell>, cx: &mut VisualTestContext) -> Vec<(usize, bool)> {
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
        decorations::run_openers(
            &ParsedText::new("TODO\n".into()),
            &decorations::openers(cx),
            Instant::now(),
        )
    });

    cx.update(|cx| decorations::install([&TODO_DECL], [], cx));
    cx.update(|cx| decorations::seed(&buffer, opened, cx));

    assert_eq!(cx.update(|cx| decorations::tracked(cx)), 0);
}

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

/// A feature no catalog holds, its layers declared by hand.
const OTHER_FAKE: FeatureId = FeatureId::new("other_fake");

static OTHER: LayerDecl = LayerDecl {
    id: LayerId::new(OTHER_FAKE, "other"),
    open: None,
};

/// `todo` moves from rank 0 to rank 1 and keeps its listener, which then hears the note at once and
/// colours it; `other`, at rank 0, stays off.
#[gpui::test]
fn a_layer_declared_again_at_another_rank_keeps_its_listener(cx: &mut TestAppContext) {
    let (_, window, mut visual) = opened(cx, &TODO_CATALOG, "a TODO b\n");
    fakes::heard();

    visual.update(|_, cx| decorations::install([&OTHER, &TODO_DECL], [TODO_FAKE.id], cx));
    visual.run_until_parked();
    assert_eq!(fakes::heard(), ["opened"]);
    assert_eq!(
        warning_runs(window, &mut visual),
        [(2, false), (4, true), (2, false)]
    );

    visual.simulate_input("x");
    visual.run_until_parked();
    assert_eq!(fakes::heard(), ["edited"]);
}

/// `todo` and `other` swap ranks: another list, so `todo` keeps its own listener, which hears the
/// note at once and colours it again.
#[gpui::test]
fn the_same_layers_in_another_order_keep_their_own_listeners(cx: &mut TestAppContext) {
    let (_, window, mut visual) = opened(cx, &TODO_CATALOG, "a TODO b\n");
    visual.update(|_, cx| decorations::install([&TODO_DECL, &OTHER], [TODO_FAKE.id], cx));
    visual.run_until_parked();
    fakes::heard();

    visual.update(|_, cx| decorations::install([&OTHER, &TODO_DECL], [TODO_FAKE.id], cx));
    visual.run_until_parked();

    assert_eq!(fakes::heard(), ["opened"]);
    assert_eq!(
        warning_runs(window, &mut visual),
        [(2, false), (4, true), (2, false)]
    );
}

/// The set the shell declared, installed again: no mark drops, no switch moves and no window
/// redraws, so an edit no view was told of stays unheard until the typing, then each is heard.
#[gpui::test]
fn installing_the_declared_layers_again_changes_nothing(cx: &mut TestAppContext) {
    let (_, window, mut visual) = opened(cx, &TODO_CATALOG, "a TODO b\n");
    fakes::heard();
    let buffer =
        editor(&window, &mut visual).read_with(&visual, |editor, _| editor.buffer().clone());
    buffer.update(&mut visual, |buffer, _| {
        buffer.transact_at(Instant::now(), |buffer| buffer.insert(at(0), "x"));
    });

    visual.update(|_, cx| fakes::install_todo(cx));
    visual.run_until_parked();
    assert_eq!(fakes::heard(), Vec::<&str>::new());
    assert_eq!(
        warning_runs(window, &mut visual),
        [(2, false), (4, true), (2, false)]
    );

    visual.simulate_input("y");
    visual.run_until_parked();
    assert_eq!(fakes::heard(), ["edited", "edited"]);
    assert_eq!(
        warning_runs(window, &mut visual),
        [(3, false), (4, true), (3, false)]
    );
}

/// `other` left out and `todo` off in one install: no switch moves, but the dropped marks redraw.
#[gpui::test]
fn an_install_that_drops_the_marks_redraws(cx: &mut TestAppContext) {
    let (_, window, mut visual) = opened(cx, &TODO_CATALOG, "a TODO b\n");
    visual.update(|_, cx| decorations::install([&TODO_DECL, &OTHER], [TODO_FAKE.id], cx));
    visual.run_until_parked();
    assert_eq!(
        warning_runs(window, &mut visual),
        [(2, false), (4, true), (2, false)]
    );

    visual.update(|_, cx| decorations::install([&TODO_DECL], [], cx));
    visual.run_until_parked();

    assert_eq!(visual.update(|_, cx| decorations::tracked(cx)), 0);
    assert_eq!(warning_runs(window, &mut visual), [(8, false)]);
}

/// `todo` with no open function, then with one.
static TODO_SHUT: LayerDecl = LayerDecl {
    id: TODO_LAYER,
    open: None,
};

static TODO_OPENING: LayerDecl = LayerDecl {
    id: TODO_LAYER,
    open: Some(fakes::open_todo),
};

static THIRD: LayerDecl = LayerDecl {
    id: LayerId::new(OTHER_FAKE, "third"),
    open: None,
};

/// The list `install` takes is the truth for the decls: `todo` declared again with an open
/// function runs it, whether the ids around it changed or not.
#[gpui::test]
fn a_layer_declared_again_takes_its_new_decl(cx: &mut TestAppContext) {
    let openers = |before: &[&'static LayerDecl], after: &[&'static LayerDecl], cx: &mut App| {
        decorations::install(before.iter().copied(), [TODO_FAKE.id], cx);
        decorations::install(after.iter().copied(), [TODO_FAKE.id], cx);
        decorations::openers(cx).len()
    };

    let longer = cx.update(|cx| {
        openers(
            &[&TODO_SHUT, &OTHER, &THIRD],
            &[&TODO_OPENING, &OTHER, &THIRD],
            cx,
        )
    });
    let alone = cx.update(|cx| openers(&[&TODO_SHUT], &[&TODO_OPENING], cx));

    assert_eq!((longer, alone), (1, 1));
}

/// The decl `todo` was declared with, as a copy at another address, as a `const` named at two
/// sites may be: the note keeps its entry and its colours, and the listener hears nothing.
#[gpui::test]
fn the_same_decl_at_another_address_changes_nothing(cx: &mut TestAppContext) {
    let (_, window, mut visual) = opened(cx, &TODO_CATALOG, "a TODO b\n");
    fakes::heard();
    let copy: &'static LayerDecl = Box::leak(Box::new(LayerDecl {
        id: TODO_LAYER,
        open: Some(fakes::open_todo),
    }));

    visual.update(|_, cx| decorations::install([copy], [TODO_FAKE.id], cx));
    visual.run_until_parked();

    assert_eq!(fakes::heard(), Vec::<&str>::new());
    assert_eq!(visual.update(|_, cx| decorations::tracked(cx)), 1);
    assert_eq!(
        warning_runs(window, &mut visual),
        [(2, false), (4, true), (2, false)]
    );
}

/// Left out, `todo` loses its listener: declared and switched on again, it hears nothing.
#[gpui::test]
fn a_layer_left_out_loses_its_listener(cx: &mut TestAppContext) {
    let (_, window, mut visual) = opened(cx, &TODO_CATALOG, "a TODO b\n");
    fakes::heard();

    for (layers, typed) in [([&OTHER], "x"), ([&TODO_DECL], "y")] {
        visual.update(|_, cx| decorations::install(layers, [TODO_FAKE.id], cx));
        visual.simulate_input(typed);
        visual.run_until_parked();
    }

    assert_eq!(fakes::heard(), Vec::<&str>::new());
    assert_eq!(warning_runs(window, &mut visual), [(8, false)]);
}

/// `todo` and `other` colour the same words. The note stays tracked while either is on, and only a
/// layer switched on hears it (deviation 12).
#[gpui::test]
fn a_note_stays_tracked_while_any_layer_is_on(cx: &mut TestAppContext) {
    let (_, window, mut visual) = opened(cx, &TODO_CATALOG, "a TODO b\n");
    let install = |features: &[FeatureId], visual: &mut VisualTestContext| {
        let features = features.to_vec();
        visual.update(|_, cx| decorations::install([&TODO_DECL, &OTHER], features, cx));
        visual.run_until_parked();
        let tracked = visual.update(|_, cx| decorations::tracked(cx));
        (tracked, warning_runs(window, visual))
    };
    let coloured = (1, vec![(2, false), (4, true), (2, false)]);
    install(&[TODO_FAKE.id, OTHER_FAKE], &mut visual);
    let _listening = visual
        .update(|_, cx| decorations::listen(OTHER.id, Rc::new(fakes::listener(OTHER.id)), cx));
    visual.run_until_parked();
    assert_eq!(fakes::heard_on(OTHER.id), ["opened"]);
    fakes::heard();

    assert_eq!(install(&[OTHER_FAKE], &mut visual), coloured);
    assert_eq!(install(&[], &mut visual), (0, vec![(8, false)]));
    assert_eq!(install(&[OTHER_FAKE], &mut visual), coloured);
    assert_eq!(
        (fakes::heard_on(OTHER.id), fakes::heard()),
        (vec!["opened"], vec![])
    );
    assert_eq!(install(&[TODO_FAKE.id, OTHER_FAKE], &mut visual), coloured);
    assert_eq!(
        (fakes::heard_on(OTHER.id), fakes::heard()),
        (vec![], vec!["lost"])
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
