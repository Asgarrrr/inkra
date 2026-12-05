use gpui::{
    App, AppContext as _, Context, Entity, EntityId, Focusable, PromptLevel, ScrollStrategy,
    Subscription, Window,
};
use std::io::ErrorKind;
use std::path::Path;

use inkra_vault::{EntryId, Kind, NameProblem, New};

use crate::field::{Cancelled, Confirmed, NameField};
use crate::vault::Created;

use super::rows::{Edit, Place};
use super::{Rename, Sidebar, Trash};

pub(super) struct EditState {
    parent: Option<EntryId>,
    editing: Editing,
    pub(super) depth: usize,
    pub(super) field: Entity<NameField>,
    _subscriptions: [Subscription; 2],
}

/// A create makes a note or a folder; a rename keeps the entry's kind, an asset included.
/// A rejection must not disappear silently on a refusal — Zed's own confirm does that.
#[derive(Clone, Copy)]
enum Editing {
    Create {
        new: New,
        phase: Phase,
    },
    Rename {
        target: EntryId,
        kind: Kind,
        rejected: Option<NameRejection>,
    },
}

#[derive(Clone, Copy)]
enum Phase {
    Typing,
    Rejected(Rejection),
    /// A create in flight keeps the field open and ignores a second Enter.
    Creating,
}

impl Edit for EditState {
    fn place(&self) -> Place {
        match self.editing {
            Editing::Create { .. } => Place::Insert,
            Editing::Rename { target, .. } => Place::Replace(target),
        }
    }
}

impl EditState {
    pub(super) fn rejected(&self) -> Option<Rejection> {
        match self.editing {
            Editing::Create {
                phase: Phase::Rejected(rejection),
                ..
            } => Some(rejection),
            Editing::Create { .. } => None,
            Editing::Rename { rejected, .. } => rejected.map(Rejection::Name),
        }
    }

    fn reject(&mut self, rejection: NameRejection) {
        match &mut self.editing {
            Editing::Create { phase, .. } => *phase = Phase::Rejected(Rejection::Name(rejection)),
            Editing::Rename { rejected, .. } => *rejected = Some(rejection),
        }
    }

    /// Only a create has a phase; the variant and the target stay what `open` was given.
    fn set_phase(&mut self, to: Phase) {
        if let Editing::Create { phase, .. } = &mut self.editing {
            *phase = to;
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Rejection {
    Name(NameRejection),
    /// The store made no file; only a create meets it, a rename closes its field before it writes.
    Refused,
}

/// What `confirm` refuses before any write: all a rename can be refused for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NameRejection {
    Invalid(NameProblem),
    Duplicate,
}

impl Rejection {
    pub(super) fn message(self) -> &'static str {
        use NameRejection::{Duplicate, Invalid};
        match self {
            Self::Name(Invalid(NameProblem::Empty)) => "A name is required.",
            Self::Name(Invalid(NameProblem::Separator)) => "A name cannot contain / or :.",
            Self::Name(Invalid(NameProblem::LeadingDot)) => "A name cannot start with a dot.",
            Self::Name(Invalid(NameProblem::Reserved)) => "That name is reserved.",
            Self::Name(Invalid(NameProblem::LinkSyntax)) => {
                "A name cannot contain #, |, ^, [ or ]."
            }
            Self::Name(Invalid(NameProblem::TooLong)) => "That name is too long.",
            Self::Name(Duplicate) => "That name is already taken.",
            Self::Refused => "The file could not be created.",
        }
    }
}

impl Sidebar {
    /// A row is a present note: its unsaved text is saved first, or the trash fails. A note gone
    /// from the vault while the prompt waits loses it (watcher spec, F9).
    pub(super) fn trash(&mut self, _: &Trash, window: &mut Window, cx: &mut Context<Self>) {
        if self.rows.edit().is_some() {
            return;
        }
        let Some(id) = self.selected else {
            return;
        };
        let visible = self.rows.visible();
        let Some(at) = visible.index_of(id) else {
            return;
        };
        // Only a note is trashed: a folder would take every note inside, and trash takes notes only (file kinds spec).
        if visible.entry(at).kind != Kind::Note {
            return;
        }
        let row = visible.row(at);

        let message = format!("Move \u{201c}{}\u{201d} to the Trash?", row.name);
        let detail = self
            .notes
            .read(cx)
            .is_dirty(id, cx)
            .then_some("Its unsaved changes are saved first.");
        let answer = window.prompt(
            PromptLevel::Info,
            &message,
            detail,
            &["Move to Trash", "Cancel"],
            cx,
        );

        let next = visible.neighbour(id);
        cx.spawn(async move |sidebar, cx| {
            if answer.await != Ok(0) {
                return;
            }
            let _ = sidebar.update(cx, |sidebar, cx| {
                // Moved before the delete resolves, so selection never points at a row on its way out.
                sidebar.select(next);
                sidebar
                    .notes
                    .update(cx, |notes, cx| notes.trash(id, cx))
                    .detach();
            });
        })
        .detach();
    }

    /// Called by `AppShell`, never registered as an action here.
    pub(crate) fn start_creating(&mut self, new: New, window: &mut Window, cx: &mut Context<Self>) {
        let field = self.open_create(new, cx);
        window.focus(&field.focus_handle(cx), cx);
    }

    pub(super) fn open_create(&mut self, new: New, cx: &mut Context<Self>) -> Entity<NameField> {
        let (parent, item, depth) = self.insertion_point(cx);
        let editing = Editing::Create {
            new,
            phase: Phase::Typing,
        };
        let edit = Self::edit_state(parent, editing, depth, "", cx);
        let field = edit.field.clone();
        self.rows.open(item, edit);
        self.show_field(item, cx);
        field
    }

    fn edit_state(
        parent: Option<EntryId>,
        editing: Editing,
        depth: usize,
        initial: &str,
        cx: &mut Context<Self>,
    ) -> EditState {
        let (field, subscriptions) = Self::open_field(initial, cx);
        EditState {
            parent,
            editing,
            depth,
            field,
            _subscriptions: subscriptions,
        }
    }

    fn show_field(&self, item: usize, cx: &mut Context<Self>) {
        // Load-bearing, not polish — see `Sidebar::scroll`'s field doc.
        self.scroll.scroll_to_item(item, ScrollStrategy::Center);
        cx.notify();
    }

    pub(super) fn open_field(
        initial: &str,
        cx: &mut Context<Self>,
    ) -> (Entity<NameField>, [Subscription; 2]) {
        let initial = initial.to_owned();
        let field = cx.new(|cx| NameField::new(&initial, cx));
        let confirmed = cx.subscribe(&field, |sidebar, _, event: &Confirmed, cx| {
            sidebar.confirm(&event.0, cx);
        });
        let cancelled = cx.subscribe(&field, |sidebar, _, _: &Cancelled, cx| {
            sidebar.cancel_edit(cx);
        });
        (field, [confirmed, cancelled])
    }

    /// Closes the name field without acting on it: a half-typed name creates and renames nothing.
    pub(crate) fn cancel_edit(&mut self, cx: &mut Context<Self>) {
        if self.rows.close().is_some() {
            cx.notify();
        }
    }

    pub(super) fn rename(&mut self, _: &Rename, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(field) = self.open_rename(cx) {
            window.focus(&field.focus_handle(cx), cx);
        }
    }

    pub(super) fn open_rename(&mut self, cx: &mut Context<Self>) -> Option<Entity<NameField>> {
        if self.rows.edit().is_some() {
            return None;
        }
        let id = self.selected?;
        let visible = self.rows.visible();
        let at = visible.index_of(id)?;
        let row = visible.row(at);
        let parent = visible.parent_of(at);
        let editing = Editing::Rename {
            target: id,
            kind: row.kind,
            rejected: None,
        };
        let edit = Self::edit_state(parent, editing, row.depth, &row.name, cx);
        let field = edit.field.clone();
        self.rows.open(at, edit);
        self.show_field(at, cx);
        Some(field)
    }

    pub(super) fn insertion_point(
        &mut self,
        cx: &mut Context<Self>,
    ) -> (Option<EntryId>, usize, usize) {
        let visible = self.rows.visible();
        let Some(selected) = self.selected.and_then(|id| visible.index_of(id)) else {
            return (None, visible.len(), 0);
        };
        let entry = visible.entry(selected);
        let (id, depth) = (entry.id, entry.path.depth());
        if entry.kind == Kind::Dir {
            if !self.expanded.contains(&id) {
                self.toggle(id, cx);
            }
            return (Some(id), selected + 1, depth + 1);
        }
        (visible.parent_of(selected), selected + 1, depth)
    }

    /// A refused name leaves the field open with the reason under it.
    fn confirm(&mut self, name: &str, cx: &mut Context<Self>) {
        let Some(edit) = self.rows.edit() else {
            return;
        };
        let (parent, editing) = (edit.parent, edit.editing);
        let (target, kind) = match editing {
            Editing::Create {
                phase: Phase::Creating,
                ..
            } => return,
            Editing::Create { new, .. } => (None, Kind::from(new)),
            // The kind of the file the name makes: an asset renamed `x.md` becomes a note.
            Editing::Rename { target, kind, .. } if kind.is_file() => (
                Some(target),
                Kind::of_file(Path::new(&kind.file_name(name))),
            ),
            Editing::Rename { target, kind, .. } => (Some(target), kind),
        };
        // Before `check_name`: a note made outside the app may hold a name it now refuses.
        if self.is_current_name(target, name, cx) {
            self.rows.close();
            cx.notify();
            return;
        }

        let rejected = inkra_vault::check_name(name)
            .map(NameRejection::Invalid)
            .or_else(|| {
                self.vault
                    .read(cx)
                    .name_taken(parent, kind, name, target)
                    .then_some(NameRejection::Duplicate)
            });
        if let Some(rejected) = rejected {
            if let Some(edit) = self.rows.edit_mut() {
                edit.reject(rejected);
            }
            cx.notify();
            return;
        }

        let name = name.to_owned();
        match editing {
            Editing::Create { new, .. } => {
                let Some(edit) = self.rows.edit_mut() else {
                    return;
                };
                edit.set_phase(Phase::Creating);
                let field = edit.field.entity_id();
                let created = self
                    .notes
                    .update(cx, |notes, cx| notes.create(parent, new, &name, cx));
                cx.spawn(async move |sidebar, cx| {
                    let created = created.await;
                    let _ = sidebar.update(cx, |sidebar, cx| {
                        sidebar.created(field, created, cx);
                    });
                })
                .detach();
            }
            Editing::Rename { target, .. } => {
                self.rows.close();
                self.notes
                    .update(cx, |notes, cx| notes.rename(target, &name, cx))
                    .detach();
            }
        }
        cx.notify();
    }

    /// A result reaches only the field that asked for it: escape may have closed it, and a later create opened another.
    fn created(
        &mut self,
        field: EntityId,
        created: inkra_vault::Result<Created>,
        cx: &mut Context<Self>,
    ) {
        let made = match created {
            Ok(Created::Listed(id)) => Ok(Some(id)),
            Ok(Created::Unlisted) => Ok(None),
            Ok(Created::Refused) => Err(Rejection::Refused),
            Err(error) => {
                log::warn!("create: {error}");
                Err(if error.io_kind() == Some(ErrorKind::AlreadyExists) {
                    Rejection::Name(NameRejection::Duplicate)
                } else {
                    Rejection::Refused
                })
            }
        };
        match made {
            Ok(listed) => {
                if self.creating_field(field).is_some() {
                    self.rows.close();
                }
                // As `step`: a name being typed keeps its row.
                if let Some(id) = listed
                    && self.rows.edit().is_none()
                {
                    self.select(Some(id));
                }
            }
            Err(rejection) => {
                if let Some(edit) = self.creating_field(field) {
                    edit.set_phase(Phase::Rejected(rejection));
                }
            }
        }
        cx.notify();
    }

    /// The field alone names the create: `confirm` starts none while one is `Creating`.
    fn creating_field(&mut self, field: EntityId) -> Option<&mut EditState> {
        self.rows
            .edit_mut()
            .filter(|edit| edit.field.entity_id() == field)
    }

    fn is_current_name(&self, target: Option<EntryId>, name: &str, cx: &App) -> bool {
        target
            .and_then(|id| self.vault.read(cx).entry(id))
            .is_some_and(|entry| entry.display_name() == name.trim())
    }
}
