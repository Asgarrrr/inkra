//! The one line reporting a failure: a save, a rename, an open or a trash that failed, or a conflict copy kept (quit-and-failures spec, Q9).

use std::path::Path;

use gpui::{
    App, Context, Entity, InteractiveElement, IntoElement, ParentElement, SharedString, Styled, div,
};
use inkra_vault::{EntryId, VaultError};

use super::AppShell;
use crate::bootstrap::title_of;
use crate::ui::{IconButton, IconName, Severity, banner};
use crate::vault::{Cause, ConflictPreserved, Failed, Failure, NoteSaved, NoteStore, Op};

pub(super) struct Notice {
    pub(super) text: SharedString,
    /// The note whose next landed save makes the notice obsolete.
    pub(super) cleared_by_save: Option<EntryId>,
}

impl Notice {
    /// The platform refused to watch the vault; no save clears it.
    pub(super) fn unwatched(error: &VaultError) -> Self {
        Self {
            text: format!(
                "Inkra can't follow changes made outside the app: {}",
                reason(error)
            )
            .into(),
            cleared_by_save: None,
        }
    }
}

impl AppShell {
    /// All detached, as the shell's other subscriptions: the store reports, the shell words it.
    pub(super) fn watch_failures(notes: &Entity<NoteStore>, cx: &mut Context<Self>) {
        cx.subscribe(notes, |shell, _notes, event: &Failed, cx| {
            let cleared_by_save = event.failure.ends_on_a_save().then_some(event.id);
            shell.show_notice(failure_text(&event.failure), cleared_by_save, cx);
        })
        .detach();
        cx.subscribe(notes, |shell, _notes, event: &ConflictPreserved, cx| {
            let title = shell.title(event.id, cx);
            let copy = event.path.file_name().unwrap_or_default().to_string_lossy();
            let text = format!(
                "“{title}” changed on disk while you edited it. The disk version is kept as “{copy}”."
            );
            shell.show_notice(text, None, cx);
        })
        .detach();
        // `write` emits `NoteSaved` before `ConflictPreserved`, so a conflict notice survives its own write.
        cx.subscribe(notes, |shell, _notes, event: &NoteSaved, cx| {
            if shell
                .notice
                .as_ref()
                .is_some_and(|notice| notice.cleared_by_save == Some(event.id))
            {
                shell.clear_notice(cx);
            }
        })
        .detach();
    }

    /// Every clear goes through here, so a settings fault still waiting is never stranded.
    pub(super) fn clear_notice(&mut self, cx: &mut Context<Self>) {
        self.notice = None;
        if let Some(fault) = self.settings.next_fault() {
            self.show_notice(fault, None, cx);
        }
        cx.notify();
    }

    pub(crate) fn show_notice(
        &mut self,
        text: String,
        cleared_by_save: Option<EntryId>,
        cx: &mut Context<Self>,
    ) {
        self.notice = Some(Notice {
            text: text.into(),
            cleared_by_save,
        });
        cx.notify();
    }

    /// Tells the first failed write of the shell this one replaced, titled by its store: that note left with it.
    pub(super) fn left_unsaved(&mut self, failures: &[Failure], cx: &mut Context<Self>) {
        if let Some(first) = failures.first() {
            self.show_notice(failure_text(first), None, cx);
        }
    }

    fn title(&self, id: EntryId, cx: &App) -> String {
        self.notes
            .read(cx)
            .title(id, cx)
            .unwrap_or_else(|| "Untitled".into())
    }

    pub(super) fn render_notice(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let notice = self.notice.as_ref()?;
        Some(
            banner(Severity::Error, cx)
                .debug_selector(|| "notice".into())
                .flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(notice.text.clone()),
                )
                .child(
                    IconButton::new("notice-dismiss", IconName::X, "Dismiss")
                        .debug_selector(|| "notice-dismiss".into())
                        .on_click(cx.listener(|shell, _, _, cx| shell.clear_notice(cx))),
                ),
        )
    }
}

/// The folder a vault open could not reach, named as the tree's header names it.
pub(crate) fn couldnt_open(root: &Path, error: &VaultError) -> String {
    format!("Couldn't open “{}”: {}", title_of(root), reason(error))
}

/// The one wording of a failed operation, named by the title its store gave it.
fn failure_text(failure: &Failure) -> String {
    let title = failure.title().unwrap_or("Untitled");
    let what = match failure.op() {
        Op::Save => format!("Couldn't save “{title}”"),
        Op::Rename => format!("Couldn't rename “{title}”"),
        Op::Open => format!("Couldn't open “{title}”"),
        Op::Trash => format!("Couldn't move “{title}” to the Trash"),
    };
    match failure.cause() {
        Cause::Fs(error) => format!("{what}: {}", reason(error)),
        Cause::NoPath => format!("{what}: its file is no longer in the vault."),
        Cause::Unsaved => format!("{what}: it has unsaved changes."),
    }
}

/// The OS's words, without the path: the notice names the note by its title.
fn reason(error: &VaultError) -> String {
    match error {
        VaultError::Io { source, .. } => source.to_string(),
        VaultError::NotUtf8 { .. } => "not valid UTF-8".into(),
        VaultError::Unwritten { source, .. } => reason(source),
    }
}
