use std::path::PathBuf;
use std::sync::Arc;

use gpui::EventEmitter;
use inkra_vault::{EntryId, FileIdentity, RelPath, Stamp, VaultError};

use super::NoteStore;

/// A write landed; its one subscriber, `IndexSync`, exists only beside a vault, so never beside a detached note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NoteSaved {
    pub(crate) id: EntryId,
    pub(crate) text: Arc<str>,
    pub(crate) stamp: Stamp,
    pub(crate) identity: FileIdentity,
}

impl EventEmitter<NoteSaved> for NoteStore {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Op {
    Save,
    Rename,
    Open,
    Trash,
}

/// Why an operation failed. Not a `Result` error: `VaultError` stays the one error enum.
#[derive(Debug)]
pub(crate) enum Cause {
    Fs(VaultError),
    /// The note has no path in the vault: a write after its entry left.
    NoPath,
    /// A trash found the note dirty when it ran: it moves no file holding older text.
    Unsaved,
}

/// A failed operation on a note, titled by the store that queued it; building one logs it.
#[derive(Debug)]
pub(crate) struct Failure {
    op: Op,
    title: Option<String>,
    cause: Cause,
}

impl Failure {
    pub(super) fn report(op: Op, title: Option<String>, cause: Cause) -> Self {
        let named = title.as_deref().unwrap_or("Untitled");
        match &cause {
            Cause::Fs(error) => log::error!("{op:?} “{named}”: {error}"),
            Cause::NoPath => log::error!("{op:?} “{named}”: no path in the vault"),
            Cause::Unsaved => log::error!("{op:?} “{named}”: unsaved text"),
        }
        Self { op, title, cause }
    }

    pub(crate) fn op(&self) -> Op {
        self.op
    }

    pub(crate) fn title(&self) -> Option<&str> {
        self.title.as_deref()
    }

    pub(crate) fn cause(&self) -> &Cause {
        &self.cause
    }

    /// A landed save of the note makes the failure untrue: the save itself failed, or unsaved text refused the op.
    pub(crate) fn ends_on_a_save(&self) -> bool {
        self.op == Op::Save || matches!(self.cause, Cause::Unsaved)
    }
}

/// A save, a rename, an open or a trash failed (quit-and-failures spec, Q9); a failed trash's only
/// outcome, as `NoteClosed` is a done one's.
#[derive(Debug)]
pub(crate) struct Failed {
    pub(crate) id: EntryId,
    pub(crate) failure: Failure,
}

impl EventEmitter<Failed> for NoteStore {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ConflictPreserved {
    pub(crate) id: EntryId,
    pub(crate) path: PathBuf,
}

impl EventEmitter<ConflictPreserved> for NoteStore {}

/// Must not be reused for buffer eviction: an evicted note isn't
/// necessarily the one on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct NoteClosed(pub(crate) EntryId);

impl EventEmitter<NoteClosed> for NoteStore {}

/// The note's file left the vault, or came back (watcher spec, F9).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct GoneChanged(pub(crate) EntryId);

impl EventEmitter<GoneChanged> for NoteStore {}

/// Paths under the vault's `CONFIG_DIR` changed, once per batch of the watch's events.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ConfigChanged(pub(crate) Vec<RelPath>);

impl EventEmitter<ConfigChanged> for NoteStore {}
