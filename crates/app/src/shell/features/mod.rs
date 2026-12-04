//! The shell's side of the feature registry: launching features, running their commands, and switching them.

use std::time::Instant;

use gpui::{App, Context, EventEmitter, KeyContext, Window};
use inkra_layout::ViewId;
use inkra_vault::EntryId;

use super::AppShell;
use super::group::Group;
use super::parked::Parked;
use crate::decorations;
use crate::feature::{Begun, FeatureIx, Registry, Slot, Switched, over_budget};
use crate::pane::{PaneDecl, UnitAction};
use crate::settings::Switches;
use crate::timeline::{Step, Timeline};

mod activation;
mod cx;

pub(crate) use activation::Activation;
pub(crate) use cx::FeatureCx;

/// The file `last_center` shows, emitted only by `publish_shown`, on a change.
pub(crate) struct NoteShown(Option<EntryId>);

impl EventEmitter<NoteShown> for AppShell {}

impl AppShell {
    /// The one writer of `shown_file` and emitter of `NoteShown`, so a feature never hears a repeat.
    pub(super) fn publish_shown(&mut self, cx: &mut Context<Self>) {
        let file = self.showing();
        if file != self.shown_file {
            self.shown_file = file;
            cx.emit(NoteShown(file));
        }
    }

    /// A task cannot run before the turn that opens the window ends, so it lands after the first draw.
    pub(super) fn start_launch(window: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |shell, cx| {
            shell.update_in(cx, Self::launch_features).ok();
        })
        .detach();
    }

    fn launch_features(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        Timeline::mark(Step::Registry, cx);
        self.features.launch();
        for view in self.visible_views() {
            self.wake_pane(view, window, cx);
        }
        self.activate_due(window, cx);
    }

    /// Activates the dormant feature whose pane `view` is, once that pane shows (spec D6).
    pub(super) fn wake_pane(&mut self, view: ViewId, window: &mut Window, cx: &mut Context<Self>) {
        let owner = self.features.owner(view);
        if let Some(begun) = owner.and_then(|feature| self.features.begin(feature)) {
            self.activate(begun, window, cx);
        }
    }

    fn activate_due(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for begun in self.features.due() {
            self.activate(begun, window, cx);
        }
    }

    pub(super) fn run_command(
        &mut self,
        feature: FeatureIx,
        action: UnitAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // A palette opened before the switch went off.
        if matches!(self.features.slot(feature), Slot::Off) {
            return;
        }
        if let Some(begun) = self.features.begin(feature) {
            self.activate(begun, window, cx);
        }
        let Some(handler) = self.features.handler(feature, action.type_id()) else {
            let id = self.features.manifest(feature).id;
            let name = action.build().name();
            log::warn!("feature {} has no handler for {name}", id.name());
            return;
        };
        self.with_feature(feature, window, cx, |mut fcx| handler(&mut fcx));
    }

    /// Its slot stays dormant until `finish` stores what it wired.
    fn activate(&mut self, begun: Begun, window: &mut Window, cx: &mut Context<Self>) {
        let feature = begun.feature();
        let manifest = self.features.manifest(feature);
        let wired = self.timed(feature, window, cx, |fcx| {
            let mut activation = Activation::begin(fcx, manifest);
            (manifest.activate)(&mut activation);
            activation.wired()
        });
        self.features.finish(begun, wired.handle);
        for (view, entry) in wired.panes {
            if !self.is_visible(view) {
                entry.hidden(cx);
            }
            if let Some(vault) = &mut self.panes {
                vault.entries.insert(view, entry);
            }
            // Its dock drew an empty body until now, and a settled vault notifies nothing else.
            cx.notify();
        }
        Timeline::mark(Step::Activated(manifest.id.name()), cx);
    }

    fn with_feature<R>(
        &mut self,
        feature: FeatureIx,
        window: &mut Window,
        cx: &mut Context<Self>,
        f: impl FnOnce(FeatureCx) -> R,
    ) -> Option<R> {
        if !matches!(self.features.slot(feature), Slot::Active(_)) {
            return None;
        }
        Some(self.timed(feature, window, cx, f))
    }

    /// Logs a line past the budget (spec D11).
    fn timed<R>(
        &mut self,
        feature: FeatureIx,
        window: &mut Window,
        cx: &mut Context<Self>,
        f: impl FnOnce(FeatureCx) -> R,
    ) -> R {
        let started = Instant::now();
        let result = f(FeatureCx {
            shell: self,
            window,
            cx,
            feature,
        });
        let took = started.elapsed();
        if over_budget(took) {
            let id = self.features.manifest(feature).id;
            log::warn!(
                "feature {} took {took:.1?}, over its 2 ms budget",
                id.name()
            );
        }
        result
    }

    /// With no vault, no feature activates and no adapter renders.
    pub(super) fn vault_features(features: Registry, vault: bool) -> Registry {
        if vault {
            features
        } else {
            Registry::disabled(features.catalog())
        }
    }

    /// Every feature's layers, in catalog then manifest order (decoration layer spec, D10).
    pub(super) fn declare_layers(features: &Registry, cx: &mut App) {
        let manifests = features.catalog().manifests();
        decorations::declare(
            manifests.iter().flat_map(|manifest| manifest.layers.iter()),
            cx,
        );
    }

    /// `AppShell` and every enabled feature, so a feature's keys are live only while it is on.
    pub(super) fn key_context(&self) -> KeyContext {
        let mut context = KeyContext::default();
        context.add("AppShell");
        for (_, manifest) in self.features.enabled() {
            context.add(manifest.id.name());
        }
        context
    }

    /// A feature switched off closes its modal and its panes' tabs before its handle drops; one
    /// switched on puts its panes back, inactive, and activates now if it waits for the first frame.
    pub(super) fn apply_switches(
        &mut self,
        switches: &Switches,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let changed = self.features.apply(switches);
        if changed.is_empty() {
            return;
        }
        decorations::enable(self.features.enabled().map(|(_, manifest)| manifest.id), cx);
        for change in changed {
            let (feature, handle) = match change {
                Switched::On(feature) => {
                    let panes = self.features.manifest(feature).panes;
                    self.change_layout(window, cx, |shell, _, cx| {
                        for &pane in panes {
                            shell.return_pane(pane, cx);
                        }
                    });
                    continue;
                }
                Switched::Off(feature, handle) => (feature, handle),
            };
            let panes = self.features.manifest(feature).panes;
            if self
                .modal
                .as_ref()
                .is_some_and(|modal| modal.owner() == Some(feature))
            {
                self.dismiss_modal(window, cx);
            }
            // Not `close_tab`: it sends a view tab back to its dock (spec D9).
            self.change_layout(window, cx, |shell, window, cx| {
                for pane in panes {
                    if let Some((group, tab)) = shell.tab_of(pane.id) {
                        drop(shell.detach(group, tab, window, cx));
                    }
                }
            });
            if let Some(vault) = &mut self.panes {
                for pane in panes {
                    vault.entries.remove(&pane.id);
                }
            }
            // The handle goes last: its entities outlive their modal and their tabs.
            drop(handle);
        }
        self.activate_due(window, cx);
        cx.notify();
    }

    /// `pane` last and inactive in its side's first dock group, or alone in a new one; the dock
    /// stays shown or hidden as it was.
    fn return_pane(&mut self, pane: &PaneDecl, cx: &mut Context<Self>) {
        let Some(&group) = self.layout.dock_groups(pane.side).first() else {
            let group = self.layout.add_dock(pane.side);
            self.groups.insert(group, Group::holding(&[pane.id], 0));
            return;
        };
        let Group { tabs, shown, .. } = self.group_mut(group);
        let active = tabs.active();
        tabs.insert(tabs.count(), || Parked::park(shown, cx));
        // `shown` never left the active tab: the copy parked for it drops.
        drop(tabs.activate(active, || Parked::View(pane.id)));
    }
}
