//! `decorations::install` given another list of layers than the shell's: a listener stays with its
//! layer, the newest decl wins, marks drop only when the list changes (decoration layer spec,
//! deviation 18).

use std::rc::Rc;
use std::time::Instant;

use gpui::{App, TestAppContext, VisualTestContext};

use super::decorations::{opened, warning_runs};
use super::{at, editor};
use crate::decorations::{self, LayerDecl, LayerId};
use crate::feature::FeatureId;
use crate::feature::fakes::{self, TODO_CATALOG, TODO_DECL, TODO_FAKE, TODO_LAYER};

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
