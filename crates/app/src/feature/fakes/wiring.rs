//! Test features for what a feature wires and opens: one whose wiring nothing else holds, one that
//! wires what its manifest does not declare, one that wires its manifest's items a set number of
//! times, and one that toggles a picker.

use std::cell::{Cell, RefCell};

use gpui::{Entity, EventEmitter, WeakEntity, actions};
use inkra_layout::{Side, ViewId};

use super::{
    InputPane, PANE_FAKE, PANE_FAKE_DECL, PING_FAKE, PingFake, TODO_LAYER, listener, todo_listener,
};
use crate::decorations::{LayerDecl, LayerId};
use crate::feature::{Catalog, CommandDecl, FeatureId, Manifest};
use crate::pane::{PaneDecl, UnitAction};
use crate::picker::Dismissed;
use crate::picker::letters::Letters;
use crate::shell::Activation;
use crate::ui::IconName;

actions!(hold_fake, [MoveHoldFakeToOtherDock]);
actions!(pick_fake, [PickFake]);
actions!(count_fake, [CountFake, MoveCountFakeToOtherDock]);

thread_local! {
    static HELD: RefCell<Vec<WeakEntity<Held>>> = const { RefCell::new(Vec::new()) };
    static SHOWN: Cell<usize> = const { Cell::new(0) };
    static RUNG: Cell<usize> = const { Cell::new(0) };
    static PANIC: Cell<bool> = const { Cell::new(false) };
    static FOREIGN: Cell<Foreign> = const { Cell::new(Foreign::Command) };
    static TIMES: Cell<Times> = const { Cell::new(ONCE) };
}

/// An entity that only `HOLD_FAKE`'s handle holds; `HOLD_FAKE` hears each `Rang` it emits.
pub(crate) struct Held;

pub(crate) struct Rang;

impl EventEmitter<Rang> for Held {}

pub(crate) const HOLD_FAKE_VIEW: ViewId = ViewId::new("hold_fake");

pub(crate) static HOLD_FAKE_DECL: PaneDecl = PaneDecl {
    id: HOLD_FAKE_VIEW,
    title: "Hold fake",
    icon: IconName::Search,
    icon_id: "dock-icon-hold_fake",
    header_id: "panel-header-hold_fake",
    side: Side::Right,
    move_action: UnitAction::of::<MoveHoldFakeToOtherDock>(),
};

/// Wires an entity and a subscription to it, a `NoteShown` listener and a pane, then panics if
/// `set_panic` asked.
pub(crate) static HOLD_FAKE: Manifest = Manifest {
    id: FeatureId::new("hold_fake"),
    default_on: true,
    after_first_frame: false,
    commands: &[],
    panes: &[&HOLD_FAKE_DECL],
    layers: &[],
    activate: activate_hold,
};

/// What `FOREIGN_FAKE` wires that its manifest does not declare.
#[derive(Clone, Copy)]
pub(crate) enum Foreign {
    Command,
    Pane,
    Layer,
}

pub(crate) static FOREIGN_FAKE: Manifest = Manifest {
    id: FeatureId::new("foreign_fake"),
    default_on: true,
    after_first_frame: true,
    commands: &[],
    panes: &[],
    layers: &[],
    activate: activate_foreign,
};

/// How many times `COUNT_FAKE` wires each item its manifest declares.
#[derive(Clone, Copy)]
pub(crate) struct Times {
    pub(crate) commands: usize,
    pub(crate) panes: usize,
    pub(crate) layers: usize,
}

pub(crate) const ONCE: Times = Times {
    commands: 1,
    panes: 1,
    layers: 1,
};

pub(crate) const COUNT_LAYER: LayerId = LayerId::new(FeatureId::new("count_fake"), "marks");

pub(crate) const COUNT_FAKE_VIEW: ViewId = ViewId::new("count_fake");

static COUNT_FAKE_DECL: PaneDecl = PaneDecl {
    id: COUNT_FAKE_VIEW,
    title: "Count fake",
    icon: IconName::Search,
    icon_id: "dock-icon-count_fake",
    header_id: "panel-header-count_fake",
    side: Side::Right,
    move_action: UnitAction::of::<MoveCountFakeToOtherDock>(),
};

/// Declares one command, one pane and one layer, and wires each as many times as `set_times` asked;
/// its layer's listener is `fakes::listener`.
pub(crate) static COUNT_FAKE: Manifest = Manifest {
    id: FeatureId::new("count_fake"),
    default_on: true,
    after_first_frame: true,
    commands: &[CommandDecl::new::<CountFake>(&[])],
    panes: &[&COUNT_FAKE_DECL],
    layers: &[LayerDecl {
        id: COUNT_LAYER,
        open: None,
    }],
    activate: activate_count,
};

/// Its one command toggles a picker it owns.
pub(crate) static PICK_FAKE: Manifest = Manifest {
    id: FeatureId::new("pick_fake"),
    default_on: true,
    after_first_frame: false,
    commands: &[CommandDecl::new::<PickFake>(&[])],
    panes: &[],
    layers: &[],
    activate: |fcx| {
        fcx.on_command::<PickFake>(|fcx| {
            fcx.toggle_picker(|_| Letters::<1>::new(&["x"]), |_: &Dismissed, _| {});
        });
    },
};

/// The pane fake first, so the hold fake's pane docks inactive and waits to be woken.
pub(crate) static HOLD_CATALOG: Catalog = Catalog::new(&[&PANE_FAKE, &HOLD_FAKE]);
pub(crate) static FOREIGN_CATALOG: Catalog = Catalog::new(&[&FOREIGN_FAKE]);
pub(crate) static PICK_CATALOG: Catalog = Catalog::new(&[&PING_FAKE, &PICK_FAKE]);
pub(crate) static COUNT_CATALOG: Catalog = Catalog::new(&[&COUNT_FAKE]);

pub(super) fn input(fcx: &mut Activation) -> Entity<InputPane> {
    fcx.new(|cx| InputPane {
        focus: cx.focus_handle(),
        hidden: 0,
    })
}

fn activate_hold(fcx: &mut Activation) {
    let held = fcx.new(|_| Held);
    HELD.with_borrow_mut(|all| all.push(held.downgrade()));
    fcx.subscribe(&held, |_: &Rang, _| RUNG.set(RUNG.get() + 1));
    fcx.on_note_shown(|_, _| SHOWN.set(SHOWN.get() + 1));
    let input = input(fcx);
    fcx.register_pane(&HOLD_FAKE_DECL, input);
    assert!(!PANIC.get(), "hold_fake panics while it activates");
}

fn activate_foreign(fcx: &mut Activation) {
    match FOREIGN.get() {
        Foreign::Command => fcx.on_command::<PingFake>(|_| {}),
        Foreign::Pane => {
            let input = input(fcx);
            fcx.register_pane(&PANE_FAKE_DECL, input);
        }
        Foreign::Layer => fcx.on_text_change(TODO_LAYER, todo_listener),
    }
}

fn activate_count(fcx: &mut Activation) {
    let times = TIMES.get();
    for _ in 0..times.commands {
        fcx.on_command::<CountFake>(|_| {});
    }
    for _ in 0..times.panes {
        let input = input(fcx);
        fcx.register_pane(&COUNT_FAKE_DECL, input);
    }
    for _ in 0..times.layers {
        fcx.on_text_change(COUNT_LAYER, listener(COUNT_LAYER));
    }
}

/// For each `HOLD_FAKE` activation on this thread, whether its entity is still alive.
pub(crate) fn held_alive() -> Vec<bool> {
    HELD.with_borrow(|all| all.iter().map(|held| held.upgrade().is_some()).collect())
}

/// The last `HOLD_FAKE` activation's entity, while alive.
pub(crate) fn last_held() -> Option<Entity<Held>> {
    HELD.with_borrow(|all| all.last()?.upgrade())
}

/// How many `Rang` events reached `HOLD_FAKE` on this thread.
pub(crate) fn rung() -> usize {
    RUNG.get()
}

/// How many `NoteShown` events reached `HOLD_FAKE` on this thread.
pub(crate) fn shown_heard() -> usize {
    SHOWN.get()
}

/// Makes `HOLD_FAKE` panic at the end of its activation.
pub(crate) fn set_panic(panic: bool) {
    PANIC.set(panic);
}

pub(crate) fn set_foreign(foreign: Foreign) {
    FOREIGN.set(foreign);
}

pub(crate) fn set_times(times: Times) {
    TIMES.set(times);
}
