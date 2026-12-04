//! A feature's command: its action type, its keys, and the header buttons that run it.

use gpui::{Action, KeyBinding};

use crate::pane::{PaneButton, UnitAction};

/// A command is its action type: the action carries no data, and its handler reads none.
/// Its fields are private to this file, so the keys bind the type the adapter listens to.
pub(crate) struct CommandDecl {
    keys: &'static [&'static str],
    action: UnitAction,
    bind: fn(&'static str, Option<&str>) -> KeyBinding,
    /// Drawn after each pane's own header buttons while the feature is on.
    buttons: &'static [PaneButton],
}

impl CommandDecl {
    pub(crate) const fn new<A: Action + Default>(keys: &'static [&'static str]) -> Self {
        Self {
            keys,
            action: UnitAction::of::<A>(),
            bind: bind::<A>,
            buttons: &[],
        }
    }

    pub(crate) const fn with_buttons(self, buttons: &'static [PaneButton]) -> Self {
        Self { buttons, ..self }
    }

    pub(crate) const fn action(&self) -> UnitAction {
        self.action
    }

    pub(crate) const fn buttons(&self) -> &'static [PaneButton] {
        self.buttons
    }

    /// One binding per key, live only in `context`.
    pub(crate) fn bindings<'a>(
        &'a self,
        context: &'a str,
    ) -> impl Iterator<Item = KeyBinding> + 'a {
        self.keys
            .iter()
            .map(move |&keys| (self.bind)(keys, Some(context)))
    }
}

// The pinned gpui's `KeyBinding::new` takes `&'static str` keystrokes.
fn bind<A: Action + Default>(keys: &'static str, context: Option<&str>) -> KeyBinding {
    KeyBinding::new(keys, A::default(), context)
}
