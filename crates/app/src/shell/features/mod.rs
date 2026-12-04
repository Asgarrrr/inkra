//! The shell's side of the feature registry: launching features, running their commands, and switching them.

use std::time::Instant;

use gpui::{App, Context, EventEmitter, KeyContext, Window};
use inkra_layout::ViewId;
use inkra_vault::EntryId;

use super::AppShell;
use super::group::Group;
use super::parked::Parked;
use crate::decorations;
use crate::feature::{Begun, Catalog, FeatureIx, Manifest, Registry, Switched, over_budget};
use crate::pane::{PaneDecl, PaneEntry, UnitAction};
use crate::settings::Switches;
use crate::timeline::{Step, Timeline};

mod activation;
mod cx;

pub(crate) use activation::Activation;
pub(crate) use cx::FeatureCx;

/// The file `last_center` shows, emitted only by `publish_shown`, on a change.
pub(crate) struct NoteShown(Option<EntryId>);

/// A kind of call the door makes into a feature, named in its budget line (registry spec, D11).
#[derive(Clone, Copy)]
enum Call {
    Activate,
    OnCommand,
    Subscribe,
    OnNoteShown,
    OnPick,
    Shown,
    Hidden,
}

impl Call {
    const fn name(self) -> &'static str {
        match self {
            Self::Activate => "activate",
            Self::OnCommand => "on_command",
            Self::Subscribe => "subscribe",
            Self::OnNoteShown => "on_note_shown",
            Self::OnPick => "on_pick",
            Self::Shown => "shown",
            Self::Hidden => "hidden",
        }
    }
}

/// Only the door makes one, so a pane's hooks run only through `call_pane` (registry spec, D11).
pub(crate) struct Door(());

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
        let features = &self.panes().features;
        if let Some(begun) = features
            .owner(view)
            .and_then(|feature| features.begin(feature))
        {
            self.activate(begun, window, cx);
        }
    }

    fn activate_due(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for begun in self.panes().features.due() {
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
        if let Some(begun) = self.panes().features.begin(feature) {
            self.activate(begun, window, cx);
        }
        if let Some(handler) = self.panes().features.handler(feature, action) {
            self.timed(feature, Call::OnCommand, window, cx, |mut fcx| {
                handler(&mut fcx);
            });
        }
    }

    /// Its slot stays dormant until `finish` stores what it wired.
    fn activate(&mut self, begun: Begun, window: &mut Window, cx: &mut Context<Self>) {
        let manifest = begun.manifest();
        let wired = self.timed(begun.feature(), Call::Activate, window, cx, |fcx| {
            let mut activation = Activation::wiring(fcx, manifest);
            (manifest.activate)(&mut activation);
            activation.wired()
        });
        let views: Vec<ViewId> = wired.panes.iter().map(|(view, _)| *view).collect();
        let panes = self.panes_mut();
        panes.features.finish(begun, wired.handle);
        panes.entries.extend(wired.panes);
        for &view in &views {
            if !self.is_visible(view) {
                self.call_hidden(view, window, cx);
            }
        }
        if !views.is_empty() {
            // Its docks drew an empty body until now, and a settled vault notifies nothing else.
            cx.notify();
        }
        Timeline::mark(Step::Activated(manifest.id.name()), cx);
    }

    /// `view`'s pane hears `shown`.
    pub(super) fn call_shown(&mut self, view: ViewId, window: &mut Window, cx: &mut Context<Self>) {
        self.call_pane(view, Call::Shown, PaneEntry::shown, window, cx);
    }

    /// `view`'s pane hears `hidden`.
    pub(super) fn call_hidden(
        &mut self,
        view: ViewId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.call_pane(view, Call::Hidden, PaneEntry::hidden, window, cx);
    }

    /// Timed for a feature's pane; a core pane is not a feature's call.
    fn call_pane(
        &mut self,
        view: ViewId,
        call: Call,
        hook: fn(&PaneEntry, Door, &mut App),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let run = |shell: &Self, cx: &mut App| {
            if let Some(entry) = shell.pane_entry(view) {
                hook(entry, Door(()), cx);
            }
        };
        match self.features().and_then(|features| features.owner(view)) {
            Some(feature) => self.timed(feature, call, window, cx, |fcx| run(fcx.shell, fcx.cx)),
            None => run(self, cx),
        }
    }

    /// The one builder of `FeatureCx`, so every call that takes one is timed; a call past the
    /// budget logs a line naming its feature and `call` (spec D11). `feature` is on, activating,
    /// or closing its panes at its switch-off: a command runs only from its handle, and its
    /// subscriptions and its modal end at its switch-off.
    fn timed<R>(
        &mut self,
        feature: FeatureIx,
        call: Call,
        window: &mut Window,
        cx: &mut Context<Self>,
        f: impl FnOnce(FeatureCx) -> R,
    ) -> R {
        let panes = self.panes();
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
            let call = call.name();
            log::warn!("feature {name} {call} took {took:.1?}, over its 2 ms budget");
        }
        result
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
