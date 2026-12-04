//! What a feature declares, and the bindings its commands get (feature registry spec).

use std::time::Duration;

use gpui::{Action, KeyBinding};

use crate::decorations::LayerDecl;
use crate::pane::{PaneButton, PaneDecl, UnitAction};
use crate::shell::Activation;
use crate::{backlinks, highlighting, quick_open, vault_search};

mod catalog;
#[cfg(test)]
pub(crate) mod fakes;
mod registry;
#[cfg(test)]
mod tests;

pub(crate) use catalog::Catalog;
pub(crate) use registry::{FeatureHandle, FeatureIx, Registry, Slot, Switched};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct FeatureId(&'static str);

impl FeatureId {
    /// `name` is also the feature's key context, so a `const` outside `[a-z_]+` fails the build.
    pub(crate) const fn new(name: &'static str) -> Self {
        let mut bytes = name.as_bytes();
        assert!(!bytes.is_empty(), "a feature id matches [a-z_]+");
        while let [byte, rest @ ..] = bytes {
            assert!(
                byte.is_ascii_lowercase() || *byte == b'_',
                "a feature id matches [a-z_]+"
            );
            bytes = rest;
        }
        Self(name)
    }

    pub(crate) const fn name(self) -> &'static str {
        self.0
    }
}

pub(crate) struct Manifest {
    pub(crate) id: FeatureId,
    pub(crate) default_on: bool,
    /// Activates once the shell's first frame is drawn, rather than on its first command.
    pub(crate) after_first_frame: bool,
    pub(crate) commands: &'static [CommandDecl],
    /// Docked like the core panes; the feature registers each one's view when it activates.
    pub(crate) panes: &'static [&'static PaneDecl],
    /// Drawn over every note in this order, after every earlier feature's (decoration layer spec, D10).
    pub(crate) layers: &'static [LayerDecl],
    pub(crate) activate: fn(&mut Activation),
}

/// A feature's activation, call or listener past this logs a line (registry spec, D11).
pub(crate) fn over_budget(took: Duration) -> bool {
    took > Duration::from_millis(2)
}

/// A command is its action type: the action carries no data, and its handler reads none.
pub(crate) struct CommandDecl {
    keys: &'static [&'static str],
    pub(crate) action: UnitAction,
    bind: fn(&'static str, Option<&str>) -> KeyBinding,
    /// Drawn after each pane's own header buttons while the feature is on.
    pub(crate) buttons: &'static [PaneButton],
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
}

// The pinned gpui's `KeyBinding::new` takes `&'static str` keystrokes.
fn bind<A: Action + Default>(keys: &'static str, context: Option<&str>) -> KeyBinding {
    KeyBinding::new(keys, A::default(), context)
}

pub(crate) static BUILTIN: Catalog = Catalog::new(&[
    &quick_open::MANIFEST,
    &vault_search::MANIFEST,
    &backlinks::MANIFEST,
    &highlighting::MANIFEST,
]);

/// Each feature's keys, live only while the shell's key context names the feature.
pub(crate) fn bindings(manifests: &[&Manifest]) -> Vec<KeyBinding> {
    let mut bindings = Vec::new();
    for manifest in manifests {
        let context = format!("AppShell && {}", manifest.id.name());
        for decl in manifest.commands {
            for &keys in decl.keys {
                bindings.push((decl.bind)(keys, Some(&context)));
            }
        }
    }
    bindings
}
