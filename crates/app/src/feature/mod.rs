//! What a feature declares, and the bindings its commands get (feature registry spec).

use std::time::Duration;

use gpui::KeyBinding;

use crate::decorations::LayerDecl;
use crate::pane::PaneDecl;
use crate::shell::Activation;
use crate::{backlinks, highlighting, quick_open, vault_search};

mod catalog;
mod command;
#[cfg(test)]
pub(crate) mod fakes;
mod registry;
#[cfg(test)]
mod tests;

pub(crate) use catalog::Catalog;
pub(crate) use command::CommandDecl;
pub(crate) use registry::{Begun, FeatureHandle, FeatureIx, Registry, Switched};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct FeatureId(&'static str);

impl FeatureId {
    /// `name` is also the feature's key context, so a `const` outside `[a-z_]+` fails the build.
    pub(crate) const fn new(name: &'static str) -> Self {
        let mut bytes = name.as_bytes();
        let mut form = !bytes.is_empty();
        while let [byte, rest @ ..] = bytes {
            form &= byte.is_ascii_lowercase() || *byte == b'_';
            bytes = rest;
        }
        assert!(form, "a feature id matches [a-z_]+");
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

/// A feature's activation, call or listener past this logs a line that states it (registry spec, D11).
pub(crate) const BUDGET: Duration = Duration::from_millis(2);

pub(crate) fn over_budget(took: Duration) -> bool {
    took > BUDGET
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
            bindings.extend(decl.bindings(&context));
        }
    }
    bindings
}
