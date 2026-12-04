//! `Activation`: what a feature wires up once, while it activates.

use std::any::TypeId;
use std::rc::Rc;

use gpui::{Action, App, AppContext as _, Context, Entity, EventEmitter};
use inkra_layout::ViewId;
use inkra_text::Buffer;
use inkra_vault::{EntryId, Vault};

use super::{Call, FeatureCx, NoteShown};
use crate::decorations::{self, LayerId, TextChange};
use crate::feature::{FeatureHandle, Manifest};
use crate::index::IndexSync;
use crate::pane::{Pane, PaneDecl, PaneEntry};

/// Wiring during `activate`, released when the feature switches off. It wires only what its manifest
/// declares, and it reads as `FeatureCx` does but acts on nothing: a command's handler opens a picker.
pub(crate) struct Activation<'a, 'b> {
    fcx: FeatureCx<'a, 'b>,
    manifest: &'static Manifest,
    wired: Wired,
}

/// What an activation wired, stored by the shell once `activate` returns.
pub(super) struct Wired {
    pub(super) handle: FeatureHandle,
    pub(super) panes: Vec<(ViewId, PaneEntry)>,
    /// The layers listened to; their subscriptions are in `handle`.
    layers: Vec<LayerId>,
}

impl<'a, 'b> Activation<'a, 'b> {
    pub(super) fn wiring(fcx: FeatureCx<'a, 'b>, manifest: &'static Manifest) -> Self {
        Self {
            fcx,
            manifest,
            wired: Wired {
                handle: FeatureHandle::default(),
                panes: Vec::new(),
                layers: Vec::new(),
            },
        }
    }

    /// # Panics
    /// If the activation left out a command, a pane or a layer of its manifest.
    pub(super) fn wired(self) -> Wired {
        let Self {
            manifest, wired, ..
        } = self;
        let feature = manifest.id.name();
        for decl in manifest.commands {
            let action = decl.action();
            assert!(
                wired.handle.handler(action.type_id()).is_some(),
                "{feature} does not wire its command {}",
                action.build().name()
            );
        }
        for pane in manifest.panes {
            assert!(
                wired.panes.iter().any(|(view, _)| *view == pane.id),
                "{feature} does not register its pane {}",
                pane.id.name()
            );
        }
        for layer in manifest.layers {
            assert!(
                wired.layers.contains(&layer.id),
                "{feature} does not listen to its layer {}",
                layer.id.name()
            );
        }
        wired
    }
}

impl Activation<'_, '_> {
    pub(crate) fn index(&self) -> Entity<IndexSync> {
        self.fcx.index()
    }

    pub(crate) fn vault(&self) -> Entity<Vault> {
        self.fcx.vault()
    }

    pub(crate) fn shown(&self) -> Option<EntryId> {
        self.fcx.shown()
    }

    /// `A` is one of the manifest's commands; `f` runs on each dispatch of it.
    ///
    /// # Panics
    /// If `A` is not a command of the manifest, or already has a handler.
    pub(crate) fn on_command<A: Action>(&mut self, f: impl Fn(&mut FeatureCx) + 'static) {
        let action = TypeId::of::<A>();
        assert!(
            self.manifest
                .commands
                .iter()
                .any(|decl| decl.action().type_id() == action),
            "{} is not a command of {}",
            A::name_for_type(),
            self.manifest.id.name()
        );
        assert!(
            self.wired.handle.handler(action).is_none(),
            "{} wires its command {} twice",
            self.manifest.id.name(),
            A::name_for_type()
        );
        self.wired.handle.on(action, Rc::new(f));
    }

    /// Held by the feature: switching it off releases the entity.
    #[expect(
        clippy::new_ret_no_self,
        clippy::wrong_self_convention,
        reason = "named after gpui's cx.new, which it wraps"
    )]
    pub(crate) fn new<T: 'static>(
        &mut self,
        build: impl FnOnce(&mut Context<T>) -> T,
    ) -> Entity<T> {
        let entity = self.fcx.cx.new(build);
        self.wired.handle.hold(entity.clone().into_any());
        entity
    }

    /// `entity` draws `pane` until the feature switches off.
    ///
    /// # Panics
    /// If `pane` is not a pane of the manifest, or is already registered.
    pub(crate) fn register_pane<T: Pane>(&mut self, pane: &'static PaneDecl, entity: Entity<T>) {
        assert!(
            self.manifest
                .panes
                .iter()
                .any(|declared| declared.id == pane.id),
            "{:?} is not a pane of {}",
            pane.id,
            self.manifest.id.name()
        );
        assert!(
            self.wired.panes.iter().all(|(view, _)| *view != pane.id),
            "{} registers its pane {} twice",
            self.manifest.id.name(),
            pane.id.name()
        );
        self.wired.panes.push((pane.id, PaneEntry::new(entity)));
    }

    /// Each `E` from `entity` reaches `f` while the feature is on.
    pub(crate) fn subscribe<T: 'static + EventEmitter<E>, E: 'static>(
        &mut self,
        entity: &Entity<T>,
        f: impl Fn(&E, &mut FeatureCx) + 'static,
    ) {
        let feature = self.fcx.feature;
        let subscription = self.fcx.cx.subscribe_in(
            entity,
            self.fcx.window,
            move |shell, _, event: &E, window, cx| {
                shell.timed(feature, Call::Subscribe, window, cx, |mut fcx| {
                    f(event, &mut fcx);
                });
            },
        );
        self.wired.handle.keep(subscription);
    }

    /// Each change of the file shown reaches `f` once while the feature is on, never a repeat; `shown()` reads the last.
    pub(crate) fn on_note_shown(&mut self, f: impl Fn(Option<EntryId>, &mut FeatureCx) + 'static) {
        let feature = self.fcx.feature;
        let shell = self.fcx.cx.entity();
        let subscription = self.fcx.cx.subscribe_in(
            &shell,
            self.fcx.window,
            move |shell, _, event: &NoteShown, window, cx| {
                shell.timed(feature, Call::OnNoteShown, window, cx, |mut fcx| {
                    f(event.0, &mut fcx);
                });
            },
        );
        self.wired.handle.keep(subscription);
    }

    /// Each change to a buffer `layer` is drawn over reaches `f` once while the feature is on.
    ///
    /// # Panics
    /// If `layer` is not a layer of the manifest, or already has a listener.
    pub(crate) fn on_text_change(
        &mut self,
        layer: LayerId,
        f: impl Fn(&Entity<Buffer>, TextChange, &mut App) + 'static,
    ) {
        assert!(
            self.manifest.layers.iter().any(|decl| decl.id == layer),
            "{layer:?} is not a layer of {}",
            self.manifest.id.name()
        );
        assert!(
            !self.wired.layers.contains(&layer),
            "{} listens to its layer {} twice",
            self.manifest.id.name(),
            layer.name()
        );
        self.wired.layers.push(layer);
        let subscription = decorations::listen(layer, Rc::new(f), self.fcx.cx);
        self.wired.handle.keep(subscription);
    }
}
