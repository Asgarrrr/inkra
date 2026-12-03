//! Our own rename while its `Fs::rename` runs (quit-and-failures spec, Q7).

use std::path::PathBuf;
use std::sync::Arc;

use futures::lock::Mutex;
use inkra_vault::{EntryId, Vault};

#[derive(Default)]
pub(super) struct Renaming {
    /// The id whose `Fs::rename` runs: no path is safe for it until it returns.
    running: Option<EntryId>,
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

    pub(super) fn begin(&mut self, id: EntryId) {
        self.running = Some(id);
    }

    pub(super) fn end(&mut self) {
        self.running = None;
    }
}
