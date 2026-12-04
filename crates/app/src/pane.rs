//! What the shell needs to know about a dock pane (feature registry spec, D5).

use std::any::TypeId;

use gpui::{Action, AnyView, App, Context, Entity, FocusHandle, Render};
use inkra_layout::{Side, ViewId};

use crate::shell::{Door, FILES_PANE};
use crate::ui::IconName;

pub(crate) struct PaneDecl {
    pub(crate) id: ViewId,
    pub(crate) title: &'static str,
    pub(crate) icon: IconName,
    /// Stored, not derived from `id`: a `const fn` cannot join two `&'static str`s.
    pub(crate) icon_id: &'static str,
    pub(crate) header_id: &'static str,
    /// Docks rule 6: where the pane goes when no dock holds it.
    pub(crate) side: Side,
    pub(crate) move_action: UnitAction,
}

/// An action type with no data, as const data.
#[derive(Clone, Copy)]
pub(crate) struct UnitAction {
    type_id: TypeId,
    build: fn() -> Box<dyn Action>,
}

impl UnitAction {
    /// Fails the build when `A` carries data: `on_boxed_action` hands its listener the registered
    /// value, never the dispatched one.
    pub(crate) const fn of<A: Action + Default>() -> Self {
        assert!(
            size_of::<A>() == 0,
            "a command or move action is a unit action"
        );
        Self {
            type_id: TypeId::of::<A>(),
            build: boxed::<A>,
        }
    }

    pub(crate) fn type_id(self) -> TypeId {
        self.type_id
    }

    pub(crate) fn build(self) -> Box<dyn Action> {
        (self.build)()
    }
}

/// What the shell asks of a pane's view. Not dyn-compatible: `PaneEntry` erases it.
pub(crate) trait Pane: Render {
    fn header(&self, cx: &App) -> PaneHeader;

    /// The handle a pane's tab focuses when it activates.
    fn focus(&self, _cx: &App) -> Option<FocusHandle> {
        None
    }

    /// The pane's tab stopped showing, its dock hid, or its feature switched off.
    fn hidden(&mut self, _cx: &mut Context<Self>) {}

    fn shown(&mut self, _cx: &mut Context<Self>) {}
}

pub(crate) enum PaneHeader {
    Title { count: Option<usize> },
    Buttons(&'static [HeaderButton]),
}

#[derive(Clone, Copy)]
pub(crate) struct HeaderButton {
    pub(crate) id: &'static str,
    pub(crate) icon: IconName,
    pub(crate) tooltip: &'static str,
    pub(crate) action: UnitAction,
}

/// A button a command adds to `pane`'s header; it runs that command.
pub(crate) struct PaneButton {
    pub(crate) pane: ViewId,
    pub(crate) id: &'static str,
    pub(crate) icon: IconName,
    pub(crate) tooltip: &'static str,
}

type Read<R> = Box<dyn Fn(&App) -> R>;
type Hook = Box<dyn Fn(&mut App)>;

/// A registered pane, its `Pane` methods bound to its entity.
pub(crate) struct PaneEntry {
    view: AnyView,
    header: Read<PaneHeader>,
    focus: Read<Option<FocusHandle>>,
    hidden: Hook,
    shown: Hook,
}

impl PaneEntry {
    pub(crate) fn new<T: Pane>(entity: Entity<T>) -> Self {
        let header = entity.clone();
        let focus = entity.clone();
        let hidden = entity.clone();
        let shown = entity.clone();
        Self {
            view: entity.into(),
            header: Box::new(move |cx| header.read(cx).header(cx)),
            focus: Box::new(move |cx| focus.read(cx).focus(cx)),
            hidden: Box::new(move |cx| hidden.update(cx, T::hidden)),
            shown: Box::new(move |cx| shown.update(cx, T::shown)),
        }
    }

    pub(crate) fn view(&self) -> AnyView {
        self.view.clone()
    }

    pub(crate) fn header(&self, cx: &App) -> PaneHeader {
        (self.header)(cx)
    }

    pub(crate) fn focus(&self, cx: &App) -> Option<FocusHandle> {
        (self.focus)(cx)
    }

    pub(crate) fn hidden(&self, _: Door, cx: &mut App) {
        (self.hidden)(cx);
    }

    pub(crate) fn shown(&self, _: Door, cx: &mut App) {
        (self.shown)(cx);
    }
}

pub(crate) static CORE_PANES: &[&PaneDecl] = &[&FILES_PANE];

fn boxed<A: Action + Default>() -> Box<dyn Action> {
    Box::new(A::default())
}

pub(crate) fn sides(decls: impl IntoIterator<Item = &'static PaneDecl>) -> Vec<(ViewId, Side)> {
    decls.into_iter().map(|decl| (decl.id, decl.side)).collect()
}

#[cfg(test)]
mod tests;
