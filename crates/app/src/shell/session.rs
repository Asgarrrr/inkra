//! The session file behind the shell: throttled writes, the quit write, and the one-shot restore (restore-tabs spec, R5–R6).

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use gpui::{App, Context, Entity, Subscription, Task, Window};
use inkra_layout::{GroupId, Layout, Member, Side, ViewId};
use inkra_tabs::Place as _;
use inkra_tabs::Tabs;
use inkra_vault::EntryId;

use super::group::Group;
use super::parked::Parked;
use super::surface::Landing;
use super::{AppShell, Shown};
use crate::restore::{
    Landed, Pending, Plan, Restored, SavedFileTab, SavedGroup, SavedMember, SavedTab, SavedWindow,
    Session, SessionWriter, Surfaces,
};
use crate::vault::NoteStore;

/// A crash loses at most this much of the tab changes, never text: autosave writes that.
pub(super) const THROTTLE: Duration = Duration::from_secs(1);

/// Only `Done` writes: an earlier write would replace the saved tabs with the launch's one tab.
pub(super) enum Restore {
    Waiting(Pending),
    /// Held outside `activation`: a user open replaces that, and must not cancel the restore.
    Landing {
        _loads: Task<()>,
    },
    Done,
}

/// The session file's restore, writer, throttle and quit write; a shell without one restores and writes nothing.
pub(super) struct SessionFile {
    restore: Restore,
    writer: SessionWriter,
    /// One write per `THROTTLE` at most: a change arms it only if it is not armed.
    throttle: Option<Task<()>>,
    /// `None` while the window is on no display.
    window: Option<SavedWindow>,
    _quit: Subscription,
    _moved: Subscription,
}

impl AppShell {
    /// The tree and the dock groups `read` holds, its notes still to load; docks rule 6's with none.
    pub(super) fn restored_groups(
        read: Option<Session>,
        catalog: &[(ViewId, Side)],
    ) -> (Layout, HashMap<GroupId, Group>, Option<Pending>) {
        let Surfaces {
            layout,
            docks,
            pending,
        } = Surfaces::resolve(read, catalog);
        let groups = layout
            .center_groups()
            .into_iter()
            .map(|group| (group, Group::new()))
            .chain(
                docks
                    .into_iter()
                    .map(|(group, views, active)| (group, Group::holding(&views, active))),
            )
            .collect();
        (layout, groups, pending)
    }

    /// A vault launch with a session file keeps its writer; it waits on the walk only with a session read.
    /// Spawns nothing: the vault's notify tries the restore and arms the throttle.
    pub(super) fn open_session(
        file: Option<PathBuf>,
        pending: Option<Pending>,
        notes: &Entity<NoteStore>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<SessionFile> {
        let file = file?;
        Some(SessionFile {
            restore: pending.map_or(Restore::Done, Restore::Waiting),
            writer: SessionWriter::new(notes.read(cx).fs(), file),
            throttle: None,
            window: saved_window(window, cx),
            // Spawned before the future: shutdown holds the app borrowed.
            _quit: cx.on_app_quit(|shell, cx| {
                let write = shell.write_session(cx);
                async move {
                    if let Some(write) = write {
                        write.await;
                    }
                }
            }),
            _moved: cx.observe_window_bounds(window, |shell, window, cx| {
                if let Some(session) = &mut shell.session {
                    session.window = saved_window(window, cx);
                }
                shell.save_session_later(cx);
            }),
        })
    }

    /// Every change the session saves calls this: a switch, a tab op, a caret move. O(1).
    pub(super) fn save_session_later(&mut self, cx: &mut Context<Self>) {
        let Some(session) = &mut self.session else {
            return;
        };
        if session.throttle.is_none() {
            session.throttle = Some(cx.spawn(async move |shell, cx| {
                cx.background_executor().timer(THROTTLE).await;
                let _ = shell.update(cx, Self::session_throttled);
            }));
        }
    }

    fn session_throttled(&mut self, cx: &mut Context<Self>) {
        if let Some(session) = &mut self.session {
            session.throttle = None;
        }
        if let Some(write) = self.write_session(cx) {
            write.detach();
        }
    }

    /// The one writer. Reads each view, sealing no undo group and forgetting no anchor.
    pub(super) fn write_session(&mut self, cx: &App) -> Option<Task<()>> {
        if !matches!(self.session.as_ref()?.restore, Restore::Done) {
            return None;
        }
        let saved = self.saved_session(cx)?;
        self.session.as_mut()?.writer.write(&saved, cx)
    }

    fn saved_session(&self, cx: &App) -> Option<Session> {
        let notes = self.notes.read(cx);
        let root = notes.vault()?.read(cx).root().to_path_buf();
        let path_of = |id| notes.vault_path(id, cx);
        let last = self.layout.last_center();
        let active = self.layout.groups().position(|group| group == last)?;
        let [left, right] = [Side::Left, Side::Right].map(|side| {
            let dock = self.layout.dock(side)?;
            Some(self.saved_member(dock, &path_of, cx))
        });
        let shown = [Side::Left, Side::Right].map(|side| self.layout.is_shown(side));
        let center = self.saved_member(self.layout.center(), &path_of, cx);
        Some(Session {
            window: self.session.as_ref()?.window.clone(),
            ..Session::new(root, active, center, left, right, shown)
        })
    }

    fn saved_member(
        &self,
        member: &Member,
        path_of: &impl Fn(EntryId) -> Option<PathBuf>,
        cx: &App,
    ) -> SavedMember {
        match member {
            Member::Group(group) => SavedMember::Group(self.saved_group(*group, path_of, cx)),
            Member::Split {
                axis,
                children,
                flexes,
            } => SavedMember::Split {
                split: (*axis).into(),
                flexes: flexes.clone(),
                children: children
                    .iter()
                    .map(|child| self.saved_member(child, path_of, cx))
                    .collect(),
            },
        }
    }

    fn saved_group(
        &self,
        group: GroupId,
        path_of: &impl Fn(EntryId) -> Option<PathBuf>,
        cx: &App,
    ) -> SavedGroup {
        let group = self.group(group);
        let tab_views = group.tabs.iter().zip(group.tab_views());
        let tabs = tab_views.map(|(tab, (_, view))| {
            if let Some(view) = view {
                return SavedTab::View {
                    view: view.name().to_owned(),
                };
            }
            // Not `shown.file()`: a tab whose trash is pending saves empty.
            let (file, view) = match (tab.place(), &group.shown) {
                (None, Shown::Bound(bound)) => {
                    (Some(bound.note), Some(bound.editor.read(cx).view_state(cx)))
                }
                (None, Shown::Image(image)) => (Some(*image), None),
                (None, Shown::Empty | Shown::Trashing(_) | Shown::View(_)) => (None, None),
                (Some(parked), _) => (parked.file(), parked.peek(cx)),
            };
            SavedTab::File(SavedFileTab::new(file.and_then(path_of), view.as_ref()))
        });
        SavedGroup {
            tabs: tabs.collect(),
            active: group.tabs.active_index(),
        }
    }

    /// Until `Done`, the empty state says nothing: the restore may still fill it.
    pub(super) fn restore_pending(&self) -> bool {
        self.session
            .as_ref()
            .is_some_and(|session| !matches!(session.restore, Restore::Done))
    }

    /// Level-triggered, on every vault notify. Never `is_scanned`: a failed walk sets it too.
    pub(super) fn try_restore(&mut self, cx: &mut Context<Self>) {
        let Some(vault) = self.notes.read(cx).vault().cloned() else {
            return;
        };
        let Some(SessionFile {
            restore: Restore::Waiting(pending),
            ..
        }) = &self.session
        else {
            return;
        };
        if !vault.read(cx).has_read_whole() {
            return;
        }
        let plan = self
            .holds_nothing()
            .then(|| Plan::resolve(pending, vault.read(cx)))
            .flatten();
        let Some(plan) = plan else {
            self.finish_restore(cx);
            return;
        };
        // Every note, not only the active one: a tab switch binds the buffer its note already has.
        let opens: Vec<_> = plan
            .files()
            .map(|(file, kind)| self.opening(file, kind, cx).landed())
            .collect();
        let loads = cx.spawn(async move |shell, cx| {
            let landings = futures::future::join_all(opens).await;
            let _ = shell.update_in(cx, |shell, window, cx| {
                shell.land_restore(plan, landings, window, cx);
            });
        });
        self.set_restore(Restore::Landing { _loads: loads });
    }

    /// Nothing the restore would replace, in any centre group.
    fn holds_nothing(&self) -> bool {
        self.layout
            .center_groups()
            .into_iter()
            .all(|group| self.group(group).holds_nothing())
    }

    /// A planned group the user closed meanwhile is skipped.
    fn land_restore(
        &mut self,
        plan: Plan,
        landings: Vec<Option<Landing>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.holds_nothing() {
            self.finish_restore(cx);
            return;
        }
        // A file gone since the plan resolved lands as a failed load: no tab held it when the vault notified.
        let landings = plan
            .files()
            .zip(landings)
            .map(|((file, _), landing)| landing.filter(|_| !self.gone(file, cx)))
            .collect();
        let Landed { groups, active } = plan.restored(landings);
        for (group, restored) in groups {
            if self.groups.contains_key(&group) {
                self.land_group(group, restored, cx);
            }
        }
        self.finish_restore(cx);
        let target = active
            .into_iter()
            .find(|group| self.groups.contains_key(group))
            .unwrap_or(self.layout.center_groups()[0]);
        if target != self.layout.last_center() {
            self.switch_group(target, cx);
        }
        if cfg!(debug_assertions) {
            self.check_layout(cx);
        }
        self.focus_note_from_root(window, cx);
        cx.notify();
    }

    fn land_group(
        &mut self,
        group: GroupId,
        Restored {
            shown,
            parked,
            active,
        }: Restored<Landing>,
        cx: &mut Context<Self>,
    ) {
        let mut places: Vec<_> = parked
            .into_iter()
            .map(|arrival| Self::park_landed(arrival.file, arrival.landing, arrival.view, cx))
            .collect();
        // `restored` drops the active entry: `bind` shows it, and a default one holds no anchor.
        places.insert(active, Parked::default());
        self.group_mut(group).tabs = Tabs::restored(places, active);
        let since = self.tree_cursor(cx);
        self.show_landed(group, shown.file, shown.landing, shown.view, since, cx);
        self.keep_active_tab_visible(group);
    }

    /// Removes the centre groups left holding nothing, then arms the throttle: a change made while
    /// the restore was pending is saved too.
    fn finish_restore(&mut self, cx: &mut Context<Self>) {
        self.set_restore(Restore::Done);
        self.drop_empty_groups(cx);
        if cfg!(debug_assertions) {
            self.check_layout(cx);
        }
        self.save_session_later(cx);
    }

    /// Reached only from `Waiting`, which only a session file holds.
    fn set_restore(&mut self, restore: Restore) {
        if let Some(session) = &mut self.session {
            session.restore = restore;
        }
    }

    /// The last centre group stays, with its empty tab (L3).
    fn drop_empty_groups(&mut self, cx: &mut Context<Self>) {
        for group in self.layout.center_groups() {
            if !self.layout.removable(group) {
                return;
            }
            if self.group(group).holds_nothing() {
                self.detach_group(group, cx);
            }
        }
    }
}

/// The restore frame: a fullscreen window reopens at the frame it left; a zoomed one at its zoomed frame.
fn saved_window(window: &Window, cx: &App) -> Option<SavedWindow> {
    let display = window.display(cx)?.uuid().ok()?.to_string();
    let frame = window.window_bounds().get_bounds();
    Some(SavedWindow {
        display,
        x: frame.origin.x.into(),
        y: frame.origin.y.into(),
        width: frame.size.width.into(),
        height: frame.size.height.into(),
    })
}
