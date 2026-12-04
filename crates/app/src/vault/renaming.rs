//! Our own rename while its `Fs::rename` runs (quit-and-failures spec, Q7).

use std::path::PathBuf;
use std::sync::Arc;

use futures::lock::Mutex;
use inkra_vault::{EntryId, Vault};

#[derive(Default)]
pub(super) struct Renaming {
    /// The id whose `Fs::rename` runs: no path is safe for it until it returns.
    running: Option<EntryId>,
    /// The store's last write read its paths: no rename starts after it, or that write would land beside the moved file.
    closed: bool,
    /// Held from a rename's paths to its update: the vault applies our renames in the order the disk saw them.
    turn: Arc<Mutex<()>>,
}

impl Renaming {
    /// `vault`'s path; `None` while the id's `Fs::rename` runs.
    pub(super) fn resolve(&self, id: EntryId, vault: &Vault) -> Option<PathBuf> {
        if self.running == Some(id) {
            return None;
        }
        vault.absolute(id)
    }

    pub(super) fn turn(&self) -> Arc<Mutex<()>> {
        Arc::clone(&self.turn)
    }

    /// Whether the rename may start; `false` once the store is closed.
    pub(super) fn begin(&mut self, id: EntryId) -> bool {
        if self.closed {
            return false;
        }
        self.running = Some(id);
        true
    }

    /// Called by `flush_all`, the store's last write; a rename whose `Fs::rename` runs keeps answering no path.
    pub(super) fn close(&mut self) {
        self.closed = true;
    }

    pub(super) fn end(&mut self) {
        self.running = None;
    }
}
