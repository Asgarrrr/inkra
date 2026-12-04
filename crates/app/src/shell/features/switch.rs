//! Switching a feature on or off, and what reads which features are on: their layers and their keys.

use gpui::{App, Context, KeyContext, Window};

use crate::decorations;
use crate::feature::{Catalog, FeatureIx, Manifest, Registry, Switched};
use crate::pane::PaneDecl;
use crate::settings::Switches;
use crate::shell::AppShell;
use crate::shell::group::Group;
use crate::shell::parked::Parked;

impl AppShell {
    /// Every feature's layers, in catalog then manifest order, each on while its feature is
    /// (decoration layer spec, D10 and deviation 18); all off with no vault.
    pub(in crate::shell) fn install_layers(
        catalog: &Catalog,
        features: Option<&Registry>,
        cx: &mut App,
    ) {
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
    pub(in crate::shell) fn key_context(&self) -> KeyContext {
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
    pub(in crate::shell) fn apply_switches(
        &mut self,
        switches: &Switches,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(panes) = &mut self.panes else {
            return;
        };
        let changed = panes.features.apply(switches);
        if changed.is_empty() {
            return;
        }
        for change in changed {
            match change {
                Switched::On(manifest) => {
                    self.change_layout(window, cx, |shell, _, cx| {
                        for &pane in manifest.panes {
                            shell.return_pane(pane, cx);
                        }
                    });
                }
                Switched::Off(feature, manifest) => self.switch_off(feature, manifest, window, cx),
            }
        }
        Self::install_layers(self.catalog, self.features(), cx);
        self.activate_due(window, cx);
        cx.notify();
    }

    /// Closes the feature's modal and its panes' tabs, then drops their entries.
    fn switch_off(
        &mut self,
        feature: FeatureIx,
        manifest: &Manifest,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .modal
            .as_ref()
            .is_some_and(|modal| modal.owner() == Some(feature))
        {
            self.dismiss_modal(window, cx);
        }
        // Not `close_tab`: it sends a view tab back to its dock (spec D9).
        self.change_layout(window, cx, |shell, window, cx| {
            for pane in manifest.panes {
                if let Some((group, tab)) = shell.tab_of(pane.id) {
                    drop(shell.detach(group, tab, window, cx));
                }
            }
        });
        let entries = &mut self.panes_mut().entries;
        for pane in manifest.panes {
            entries.remove(&pane.id);
        }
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
