//! The shell's side of the feature registry: launching features, running their commands, and switching them.

use std::time::Instant;

use gpui::{App, Context, EventEmitter, KeyContext, Window};
use inkra_layout::ViewId;
use inkra_vault::EntryId;

use super::AppShell;
use super::group::Group;
use super::parked::Parked;
use crate::decorations;
use crate::feature::{Begun, Catalog, FeatureIx, Registry, Switched, over_budget};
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

    /// `None` with no vault: no feature exists then.
    pub(super) fn features(&self) -> Option<&Registry> {
        self.panes.as_ref().map(|panes| &panes.features)
    }

    fn launch_features(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        Timeline::mark(Step::Registry, cx);
        let Some(panes) = &mut self.panes else {
            return;
        };
        panes.features.launch();
        for view in self.visible_views() {
            self.wake_pane(view, window, cx);
        }
        self.activate_due(window, cx);
    }

    /// Activates the dormant feature whose pane `view` is, once that pane shows (spec D6).
    pub(super) fn wake_pane(&mut self, view: ViewId, window: &mut Window, cx: &mut Context<Self>) {
        let begun = self
            .features()
            .and_then(|features| features.begin(features.owner(view)?));
        if let Some(begun) = begun {
            self.activate(begun, window, cx);
        }
    }

    fn activate_due(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for begun in self.features().map(Registry::due).unwrap_or_default() {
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
        if let Some(begun) = self.features().and_then(|features| features.begin(feature)) {
            self.activate(begun, window, cx);
        }
        let handler = self
            .features()
            .and_then(|features| features.handler(feature, action));
        if let Some(handler) = handler {
            self.timed(feature, window, cx, |mut fcx| handler(&mut fcx));
        }
    }

    /// Its slot stays dormant until `finish` stores what it wired.
    fn activate(&mut self, begun: Begun, window: &mut Window, cx: &mut Context<Self>) {
        let manifest = begun.manifest();
        // Unreachable `else`s: `begun` came from the vault's registry, and nothing clears `panes`.
        let Some(wired) = self.timed(begun.feature(), window, cx, |fcx| {
            let mut activation = Activation::wiring(fcx, manifest);
            (manifest.activate)(&mut activation);
            activation.wired()
        }) else {
            return;
        };
        for (view, entry) in &wired.panes {
            if !self.is_visible(*view) {
                entry.hidden(cx);
            }
        }
        let Some(panes) = &mut self.panes else {
            return;
        };
        panes.features.finish(begun, wired.handle);
        for (view, entry) in wired.panes {
            panes.entries.insert(view, entry);
            // Its dock drew an empty body until now, and a settled vault notifies nothing else.
            cx.notify();
        }
        Timeline::mark(Step::Activated(manifest.id.name()), cx);
    }

    /// Logs a line past the budget (spec D11). `feature` is active or activating: a command runs
    /// only from its handle, and its subscriptions and its modal end at its switch-off. `None` with
    /// no vault, where no feature exists.
    fn timed<R>(
        &mut self,
        feature: FeatureIx,
        window: &mut Window,
        cx: &mut Context<Self>,
        f: impl FnOnce(FeatureCx) -> R,
    ) -> Option<R> {
        let panes = self.panes.as_ref()?;
        let name = panes.features.manifest(feature).id.name();
        let (index, vault) = (panes.links.clone(), panes.vault.clone());
        let started = Instant::now();
        let result = f(FeatureCx {
            shell: self,
            window,
            cx,
            feature,
            index,
            vault,
        });
        let took = started.elapsed();
        if over_budget(took) {
            log::warn!("feature {name} took {took:.1?}, over its 2 ms budget");
        }
        Some(result)
    }

    /// Every feature's layers, in catalog then manifest order, each on while its feature is
    /// (decoration layer spec, D10 and deviation 18); all off with no vault.
    pub(super) fn install_layers(catalog: &Catalog, features: Option<&Registry>, cx: &mut App) {
        let manifests = catalog.manifests();
        decorations::install(
            manifests.iter().flat_map(|manifest| manifest.layers.iter()),
            features
                .into_iter()
                .flat_map(Registry::enabled)
                .map(|(_, manifest)| manifest.id),
            cx,
        );
    }

    /// `AppShell` and every enabled feature, so a feature's keys are live only while it is on.
    pub(super) fn key_context(&self) -> KeyContext {
        let mut context = KeyContext::default();
        context.add("AppShell");
        for (_, manifest) in self.features().into_iter().flat_map(Registry::enabled) {
            context.add(manifest.id.name());
        }
        context
    }

    /// A feature switched off, its handle dropped by `apply`, closes its modal and its panes' tabs;
    /// one switched on puts its panes back, inactive, and activates now if it waits for the first
    /// frame.
    pub(super) fn apply_switches(
        &mut self,
        switches: &Switches,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(vault) = &mut self.panes else {
            return;
        };
        let features = &mut vault.features;
        let changed: Vec<_> = features
            .apply(switches)
            .into_iter()
            .map(|change| {
                let (Switched::On(feature) | Switched::Off(feature)) = change;
                (change, features.manifest(feature).panes)
            })
            .collect();
        if changed.is_empty() {
            return;
        }
        for (change, panes) in changed {
            let feature = match change {
                Switched::On(_) => {
                    self.change_layout(window, cx, |shell, _, cx| {
                        for &pane in panes {
                            shell.return_pane(pane, cx);
                        }
                    });
                    continue;
                }
                Switched::Off(feature) => feature,
            };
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
        }
        Self::install_layers(self.catalog, self.features(), cx);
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
