use std::collections::HashMap;
use std::path::PathBuf;

use gpui::{App, Context, Entity, FocusHandle, Focusable, Pixels, Rgba, Task, Window, px};
use inkra_vault::{EntryId, New};

use crate::editor::EditorView;
use crate::feature::{Catalog, Registry};
use crate::pane::{CORE_PANES, sides};
use crate::restore::Opened;
use crate::settings::SettingsStore;
use crate::sidebar::{Cursor, NewFolder, NewNote};
use crate::theme;
use crate::vault::{Failed, GoneChanged, NoteClosed, NoteStore, Op, Save};

mod activation;
mod closing;
mod column;
mod dock_chrome;
mod dock_drag;
mod docks;
mod drop_marker;
mod features;
mod geometry;
mod group;
mod leave;
mod members;
mod modal;
mod nav;
mod notice;
mod open_vault;
mod palette;
mod panes;
mod parked;
mod quit;
mod render;
mod separator;
mod session;
mod settings;
mod shown;
mod split;
mod surface;
mod tab_bar;
mod tab_moves;
mod tabs;
mod themes;
mod title_bar;
mod workspace;

use group::Group;
use inkra_layout::{GroupId, Layout};
use leave::Leave;
use modal::Modal;
use notice::Notice;
use panes::VaultPanes;
use session::{Restore, SessionFile};
use shown::{Bound, Shown};

pub(crate) use docks::{FILES, FILES_PANE, ToggleLeftDock, ToggleRightDock};
pub(crate) use features::{Activation, Door, FeatureCx};
pub(crate) use leave::Left;
pub(crate) use notice::couldnt_open;
pub(crate) use open_vault::OpenVault;
pub(crate) use split::{
    ActivatePaneDown, ActivatePaneLeft, ActivatePaneRight, ActivatePaneUp, SplitDown, SplitLeft,
    SplitRight, SplitUp,
};
pub(crate) use tabs::{
    ActivateLastTab, ActivateTab, CloseTab, GoBack, GoForward, NewTab, NextTab, PreviousTab,
    ReopenClosedTab,
};

const LEFT_DOCK_WIDTH: Pixels = px(220.);
const RIGHT_DOCK_WIDTH: Pixels = px(260.);
/// The quick-open MRU (search spec D6) and the palette's recent commands (palette spec D3).
const RECENT: usize = 20;

/// Newest first, no repeat, at most `RECENT`.
fn remember<T: PartialEq>(recent: &mut Vec<T>, item: T) {
    recent.retain(|seen| *seen != item);
    recent.insert(0, item);
    recent.truncate(RECENT);
}

pub(crate) struct AppShell {
    /// Where each group sits; written only by `change_layout`, and by the launch.
    layout: Layout,
    /// One per group of `layout`, with no other key.
    groups: HashMap<GroupId, Group>,
    notes: Entity<NoteStore>,
    /// `None` with no vault: the launch settles the mode once.
    panes: Option<VaultPanes>,
    /// Root of the dispatch tree while no editor exists — load-bearing, see `render`.
    focus_handle: FocusHandle,
    /// The picker over the window, if any.
    modal: Option<Modal>,
    /// The notes shown, newest first; see `remember`.
    recent: Vec<EntryId>,
    /// The file the last `NoteShown` carried, or the build's; then written only by `publish_shown`.
    shown_file: Option<EntryId>,
    /// The commands run from the palette, by action name, newest first.
    recent_commands: Vec<&'static str>,
    /// `None` unless a vault launched with a session file: nothing else writes one.
    session: Option<SessionFile>,
    restore: Restore,
    /// A left press on a title drag region, not yet moved or released (S3-D3).
    title_drag_armed: bool,
    /// A left press on a history arrow, held or having opened the menu.
    press: Option<nav::Press>,
    /// The leave under way: written only by `leave.rs`'s start and stop methods.
    leaving: Option<Leave>,
    /// An open's task is alive, panel included; a quit can take `leaving` from it, so `leaving` cannot say so.
    opening_vault: bool,
    /// The writes of the shell this one replaced; `settle` joins them.
    left: Left,
    /// The latest failure, until dismissed (quit-and-failures spec, Q9).
    notice: Option<Notice>,
    /// Painted under everything where the window has no blur: an off-screen shot.
    backdrop: Option<Rgba>,
    /// The vault's themes, listed before the picker opens.
    theme_listing: Option<Task<()>>,
    settings: SettingsStore,
    /// What `⌘O` builds the next shell's registry from, and `install_layers` reads the layers from;
    /// the registry itself is the vault's.
    catalog: &'static Catalog,
}

impl AppShell {
    #[expect(clippy::too_many_arguments, reason = "one per part of the shell")]
    pub(crate) fn new(
        editor: Option<Entity<EditorView>>,
        notes: Entity<NoteStore>,
        session: Option<Opened>,
        cache: Option<PathBuf>,
        left: Left,
        features: Registry,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (file, read) = session
            .filter(|_| notes.read(cx).vault().is_some())
            .map_or((None, None), |Opened { file, session }| {
                (Some(file), session)
            });
        let catalog = features.catalog();
        // With no vault the registry drops here: `panes` is its only owner.
        let vault = notes.read(cx).vault().cloned();
        let panes = vault.map(|vault| VaultPanes::new(vault, &notes, cache, features, window, cx));
        let features = panes.as_ref().map(|panes| &panes.features);
        Self::install_layers(catalog, features, cx);
        let feature_panes = features.into_iter().flat_map(Registry::panes);
        let (layout, mut groups, pending) = Self::restored_groups(
            read,
            &sides(CORE_PANES.iter().copied().chain(feature_panes)),
        );
        if let Some(editor) = &editor {
            Self::watch_editor(editor, cx);
        }
        cx.subscribe(&notes, |shell, _notes, event: &GoneChanged, cx| {
            let shows = |&group: &GroupId| {
                let bound = shell.group(group).shown.bound();
                bound.is_some_and(|bound| bound.note == event.0)
            };
            if shell.layout.center_groups().iter().any(shows) {
                cx.notify();
            }
        })
        .detach();
        // A pinned editor must not drop pinned (`EditorView`'s drop), and the shell's editors drop with it.
        cx.on_release(|shell, cx| {
            for group in shell.layout.center_groups() {
                if let Some(editor) = shell.editor_of(group) {
                    editor.update(cx, EditorView::unpin);
                }
            }
        })
        .detach();
        cx.subscribe_in(
            &notes,
            window,
            |shell, _notes, event: &NoteClosed, window, cx| shell.file_closed(event.0, window, cx),
        )
        .detach();
        cx.subscribe_in(
            &notes,
            window,
            |shell, _notes, event: &Failed, window, cx| {
                if event.failure.op() == Op::Trash {
                    shell.trash_failed(event.id, window, cx);
                }
            },
        )
        .detach();
        Self::watch_config(&notes, window, cx);
        cx.observe_window_appearance(window, |_, window, cx| {
            theme::follow_system(window.appearance(), cx);
        })
        .detach();
        Self::watch_failures(&notes, cx);
        Self::quit_on_close(window, cx);
        Self::start_launch(window, cx);
        let first = notes.read(cx).current();
        let unwatched = notes.update(cx, |notes, _| notes.take_unwatched());
        let (session, restore) = Self::open_session(file, pending, &notes, window, cx);
        // `root` adopts the note it launches with, so its editor comes with `current`. Restored
        // centre groups start empty, so `showing()` reads this note or nothing.
        let shown_file = editor.zip(first).map(|(editor, note)| {
            groups.insert(
                layout.last_center(),
                Group {
                    shown: Shown::Bound(Bound { note, editor }),
                    ..Group::new()
                },
            );
            note
        });
        let shell = Self {
            layout,
            groups,
            notes,
            panes,
            focus_handle: cx.focus_handle(),
            modal: None,
            recent: Vec::new(),
            // No listener exists yet, so the build's value is stored, not emitted.
            shown_file,
            recent_commands: Vec::new(),
            session,
            restore,
            title_drag_armed: false,
            press: None,
            leaving: None,
            opening_vault: false,
            left,
            notice: unwatched.as_ref().map(Notice::unwatched),
            backdrop: None,
            theme_listing: None,
            settings: SettingsStore::default(),
            catalog,
        };
        if cfg!(debug_assertions) {
            shell.check_layout(cx);
        }
        shell
    }

    #[cfg(feature = "shot")]
    pub(crate) fn set_backdrop(&mut self, backdrop: Rgba) {
        self.backdrop = Some(backdrop);
    }

    /// # Panics
    /// If `id` is not a group of the layout.
    fn group(&self, id: GroupId) -> &Group {
        let Some(group) = self.groups.get(&id) else {
            panic!("{id:?} has no group");
        };
        group
    }

    /// # Panics
    /// If `id` is not a group of the layout.
    fn group_mut(&mut self, id: GroupId) -> &mut Group {
        let Some(group) = self.groups.get_mut(&id) else {
            panic!("{id:?} has no group");
        };
        group
    }

    /// `last_center`'s group, the one the note consumers read.
    fn center(&self) -> &Group {
        self.group(self.layout.last_center())
    }

    fn center_mut(&mut self) -> &mut Group {
        self.group_mut(self.layout.last_center())
    }

    /// The file the center tab draws: a bound note or an image.
    pub(super) fn showing(&self) -> Option<EntryId> {
        match &self.center().shown {
            Shown::Bound(Bound { note: file, .. }) | Shown::Image(file) => Some(*file),
            Shown::Empty | Shown::Trashing(_) | Shown::View(_) => None,
        }
    }

    /// The note bound in the editor; `None` on a tab whose note is being trashed.
    pub(super) fn bound_note(&self) -> Option<EntryId> {
        self.center().shown.bound().map(|bound| bound.note)
    }

    /// Read when an open or a tab op begins; a synchronous op reads it in its own update.
    pub(super) fn tree_cursor(&self, cx: &App) -> Cursor {
        self.panes
            .as_ref()
            .map_or_else(Cursor::default, |panes| panes.sidebar.read(cx).cursor())
    }

    pub(super) fn editor(&self) -> Option<&Entity<EditorView>> {
        self.editor_of(self.layout.last_center())
    }

    pub(super) fn editor_of(&self, group: GroupId) -> Option<&Entity<EditorView>> {
        self.group(group).shown.bound().map(|bound| &bound.editor)
    }

    fn save(&mut self, _: &Save, _window: &mut Window, cx: &mut Context<Self>) {
        self.notes.update(cx, NoteStore::save_current);
    }

    /// Handled here, not in the tree, so it fires with the editor focused.
    fn new_note(&mut self, _: &NewNote, window: &mut Window, cx: &mut Context<Self>) {
        self.create(New::Note, window, cx);
    }

    fn new_folder(&mut self, _: &NewFolder, window: &mut Window, cx: &mut Context<Self>) {
        self.create(New::Dir, window, cx);
    }

    /// # Panics
    /// With no vault. A `FeatureIx` and a `Begun` come only from the vault's registry, so a caller
    /// holding one reads this.
    fn panes(&self) -> &VaultPanes {
        let Some(panes) = &self.panes else {
            panic!("the shell has no vault");
        };
        panes
    }

    /// As `panes`.
    fn panes_mut(&mut self) -> &mut VaultPanes {
        let Some(panes) = &mut self.panes else {
            panic!("the shell has no vault");
        };
        panes
    }

    /// Reveals the tree first: the name field it focuses must be drawn.
    fn create(&mut self, new: New, window: &mut Window, cx: &mut Context<Self>) {
        self.reveal(FILES, window, cx);
        if let Some(panes) = &self.panes {
            panes.sidebar.update(cx, |sidebar, cx| {
                sidebar.start_creating(new, window, cx);
            });
        }
    }
}

#[cfg(any(test, feature = "shot"))]
impl AppShell {
    pub(crate) fn tree_focus_handle(&self, cx: &App) -> FocusHandle {
        self.panes().sidebar.read(cx).focus_handle(cx)
    }

    /// Where tree row `ix` was drawn last; `None` before the tree is drawn.
    pub(crate) fn tree_row_center(&self, ix: f32, cx: &App) -> Option<gpui::Point<Pixels>> {
        self.panes().sidebar.read(cx).row_center(ix)
    }
}

#[cfg(feature = "shot")]
impl AppShell {
    /// Where tab `ix` was drawn last, for a scene to press on; `None` before the bar is drawn.
    pub(crate) fn tab_center(&self, ix: usize) -> Option<gpui::Point<Pixels>> {
        self.center()
            .tab_scroll
            .bounds_for_item(ix)
            .map(|bounds| bounds.center())
    }

    /// The buffer of the note the editor shows, for a scene to publish over.
    pub(crate) fn note_buffer(&self, cx: &App) -> Option<Entity<inkra_text::Buffer>> {
        self.notes.read(cx).buffer_for(self.bound_note()?).cloned()
    }

    /// Where the editor's code block `ix` was drawn last; `None` before it is drawn.
    pub(crate) fn block_center(&self, ix: usize, cx: &App) -> Option<gpui::Point<Pixels>> {
        self.editor()?.read(cx).block_center(ix)
    }

    /// Where quick open's row `ix` was drawn last; `None` when quick open is not drawn.
    pub(crate) fn quick_open_row_center(&self, ix: f32, cx: &App) -> Option<gpui::Point<Pixels>> {
        self.modal_picker::<crate::quick_open::QuickOpenDelegate>()?
            .read(cx)
            .row_center(ix)
    }
}

impl Focusable for AppShell {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.editor().map_or_else(
            || self.focus_handle.clone(),
            |editor| editor.focus_handle(cx),
        )
    }
}

#[cfg(test)]
mod tests;
