//! Our own rename while its `Fs::rename` runs (quit-and-failures spec, Q7).

use std::path::PathBuf;

use inkra_vault::{EntryId, Vault};

#[derive(Default)]
pub(super) struct Renaming {
    /// The id whose `Fs::rename` runs: no path is safe for it until it returns.
    running: Option<EntryId>,
    /// The store's last write read its paths: no rename starts after it, or that write would land beside the moved file.
    closed: bool,
}

impl Renaming {
    /// `vault`'s path; `None` while the id's `Fs::rename` runs.
    pub(super) fn resolve(&self, id: EntryId, vault: &Vault) -> Option<PathBuf> {
        if self.running == Some(id) {
            return None;
        }
        vault.absolute(id)
    }

    /// Whether the rename may start; `false` once the store is closed.
    #[must_use]
    pub(super) fn begin(&mut self, id: EntryId) -> bool {
        if self.closed {
            return false;
        }
        self.running = Some(id);
        true
    }

    /// Called by `NoteStore::close`, the store's last act; a rename whose `Fs::rename` runs keeps answering no path.
    pub(super) fn close(&mut self) {
        self.closed = true;
    }

    pub(super) fn end(&mut self) {
        self.running = None;
    }
}
