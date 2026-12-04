//! A test feature whose pane overruns the budget each time it is shown or hidden; its activation
//! does not.

use gpui::{App, Context, IntoElement, Render, Window, actions, div};
use inkra_layout::{Side, ViewId};

use super::overrun;
use crate::feature::{Catalog, FeatureId, Manifest};
use crate::pane::{Pane, PaneDecl, PaneHeader, UnitAction};
use crate::ui::IconName;

actions!(slow_pane_fake, [MoveSlowPaneFakeToOtherDock]);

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

pub(crate) static SLOW_PANE_CATALOG: Catalog = Catalog::new(&[&SLOW_PANE_FAKE]);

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
