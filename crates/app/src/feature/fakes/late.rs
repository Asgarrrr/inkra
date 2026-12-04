//! A test feature on the manifest branches no built-in takes: off by default, two commands, and a
//! pane a command activates while it is out of sight.

use std::cell::{Cell, RefCell};

use gpui::{App, WeakEntity, actions};
use inkra_layout::{Side, ViewId};

use super::InputPane;
use super::wiring::input;
use crate::feature::{Catalog, CommandDecl, FeatureId, Manifest};
use crate::pane::{PaneDecl, UnitAction};
use crate::shell::Activation;
use crate::ui::IconName;

actions!(
    late_fake,
    [FirstLateFake, SecondLateFake, MoveLateFakeToOtherDock]
);

thread_local! {
    static RAN: Cell<[usize; 2]> = const { Cell::new([0, 0]) };
    static LATE_INPUT: RefCell<Option<WeakEntity<InputPane>>> = const { RefCell::new(None) };
}

pub(crate) const LATE_FAKE_VIEW: ViewId = ViewId::new("late_fake");

/// On the left, where Files stays active, so a switch-on returns it out of sight.
static LATE_FAKE_DECL: PaneDecl = PaneDecl {
    id: LATE_FAKE_VIEW,
    title: "Late fake",
    icon: IconName::Search,
    icon_id: "dock-icon-late_fake",
    header_id: "panel-header-late_fake",
    side: Side::Left,
    move_action: UnitAction::of::<MoveLateFakeToOtherDock>(),
};

pub(crate) static LATE_FAKE: Manifest = Manifest {
    id: FeatureId::new("late_fake"),
    default_on: false,
    after_first_frame: false,
    commands: &[
        CommandDecl::new::<FirstLateFake>(&[]),
        CommandDecl::new::<SecondLateFake>(&[]),
    ],
    panes: &[&LATE_FAKE_DECL],
    layers: &[],
    activate: activate_late,
};

pub(crate) static LATE_CATALOG: Catalog = Catalog::new(&[&LATE_FAKE]);

fn activate_late(fcx: &mut Activation) {
    fcx.on_command::<FirstLateFake>(|_| ran(0));
    fcx.on_command::<SecondLateFake>(|_| ran(1));
    let input = input(fcx);
    LATE_INPUT.set(Some(input.downgrade()));
    fcx.register_pane(&LATE_FAKE_DECL, input);
}

fn ran(command: usize) {
    let mut ran = RAN.get();
    ran[command] += 1;
    RAN.set(ran);
}

/// How many times each command, first then second, ran on this thread.
pub(crate) fn late_ran() -> [usize; 2] {
    RAN.get()
}

/// How many times the live pane was hidden; `None` once no feature holds it.
pub(crate) fn late_hidden(cx: &App) -> Option<usize> {
    let input = LATE_INPUT.with_borrow(|input| input.as_ref()?.upgrade())?;
    Some(input.read(cx).hidden)
}
