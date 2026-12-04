//! Test features that overrun the budget in the calls `SLOW_FAKE` does not make: one in its pane's
//! `shown` and `hidden`, one in a subscription, a note-shown callback and a pick. Neither overruns
//! in its activation or its command.

use gpui::{App, Context, EventEmitter, IntoElement, Render, Window, actions, div};
use inkra_layout::{Side, ViewId};

use super::overrun;
use crate::feature::{Catalog, CommandDecl, FeatureId, Manifest};
use crate::pane::{Pane, PaneDecl, PaneHeader, UnitAction};
use crate::picker::Picker;
use crate::picker::letters::Letters;
use crate::shell::Activation;
use crate::ui::IconName;

actions!(slow_pane_fake, [MoveSlowPaneFakeToOtherDock]);
actions!(slow_calls_fake, [SlowCallsFake]);

const SLOW_PANE_FAKE_VIEW: ViewId = ViewId::new("slow_pane_fake");

/// Alone on the right, so its dock's toggle shows and hides it.
static SLOW_PANE_FAKE_DECL: PaneDecl = PaneDecl {
    id: SLOW_PANE_FAKE_VIEW,
    title: "Slow pane fake",
    icon: IconName::Search,
    icon_id: "dock-icon-slow_pane_fake",
    header_id: "panel-header-slow_pane_fake",
    side: Side::Right,
    move_action: UnitAction::of::<MoveSlowPaneFakeToOtherDock>(),
};

static SLOW_PANE_FAKE: Manifest = Manifest {
    id: FeatureId::new("slow_pane_fake"),
    default_on: true,
    after_first_frame: false,
    commands: &[],
    panes: &[&SLOW_PANE_FAKE_DECL],
    layers: &[],
    activate: |fcx| {
        let pane = fcx.new(|_| SlowPane);
        fcx.register_pane(&SLOW_PANE_FAKE_DECL, pane);
    },
};

/// Its command rings its own bell, which its subscription hears, and opens a picker on
/// `SlowDelegate`.
static SLOW_CALLS_FAKE: Manifest = Manifest {
    id: FeatureId::new("slow_calls_fake"),
    default_on: true,
    after_first_frame: false,
    commands: &[CommandDecl::new::<SlowCallsFake>(&[])],
    panes: &[],
    layers: &[],
    activate: activate_calls,
};

pub(crate) static SLOW_PANE_CATALOG: Catalog = Catalog::new(&[&SLOW_PANE_FAKE]);
pub(crate) static SLOW_CALLS_CATALOG: Catalog = Catalog::new(&[&SLOW_CALLS_FAKE]);

struct SlowPane;

impl Render for SlowPane {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

impl Pane for SlowPane {
    fn header(&self, _: &App) -> PaneHeader {
        PaneHeader::Title { count: None }
    }

    fn hidden(&mut self, _: &mut Context<Self>) {
        overrun();
    }

    fn shown(&mut self, _: &mut Context<Self>) {
        overrun();
    }
}

struct Bell;

struct Rung;

impl EventEmitter<Rung> for Bell {}

/// The delegate of the picker `SLOW_CALLS_FAKE` opens.
pub(crate) type SlowDelegate = Letters<7>;

/// A pick of that picker; a test emits it, as a delegate's `confirm` would.
pub(crate) struct Picked;

impl EventEmitter<Picked> for Picker<SlowDelegate> {}

fn activate_calls(fcx: &mut Activation) {
    let bell = fcx.new(|_| Bell);
    fcx.subscribe(&bell, |_: &Rung, _| overrun());
    fcx.on_note_shown(|_, _| overrun());
    fcx.on_command::<SlowCallsFake>(move |fcx| {
        fcx.update(&bell, |_, cx| cx.emit(Rung));
        fcx.toggle_picker(|_| SlowDelegate::new(&["x"]), |_: &Picked, _| overrun());
    });
}
