//! The door, the shell's side of the feature registry: launching features and every call into one,
//! each timed (registry spec, D11). Switching them is `switch`.

use std::time::Instant;

use gpui::{App, AppContext, Context, EventEmitter, Window};
use inkra_layout::ViewId;
use inkra_vault::EntryId;

use super::AppShell;
use crate::feature::{BUDGET, Begun, FeatureIx, Registry, over_budget};
use crate::pane::{PaneEntry, UnitAction};
use crate::timeline::{Step, Timeline, timed};

mod activation;
mod cx;
mod switch;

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

/// Proof a pane hook's call came through the door: only `call_pane` makes one (registry spec, D11).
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
            let handle = cx.window_handle();
            timed(cx, |cx| {
                cx.update_window(handle, |_, window, cx| {
                    shell.update(cx, |shell, cx| shell.launch_features(window, cx))
                })
            })
            .ok();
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

    pub(super) fn call_shown(&mut self, view: ViewId, window: &mut Window, cx: &mut Context<Self>) {
        self.call_pane(view, Call::Shown, PaneEntry::shown, window, cx);
    }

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
            log::warn!("feature {name} {call} took {took:.1?}, over its {BUDGET:?} budget");
        }
        result
    }
}
