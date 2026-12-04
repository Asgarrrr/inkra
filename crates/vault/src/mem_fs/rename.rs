use std::io::ErrorKind;
use std::path::Path;

use super::State;
use super::errors::io;
use super::tree::{Body, Slot};
use crate::fs::Result;

impl State {
    /// Moves the stored nodes rather than rebuilding them, so the identity
    /// travels with the file as an inode does under `rename(2)`. The subtree
    /// moves with a directory for the same reason.
    pub(super) fn rename(&mut self, from: &Path, to: &Path) -> Result<()> {
        if self.uncreatable.contains(to) {
            return Err(io(to, ErrorKind::PermissionDenied));
        }
        let moved_dir = match self.tree.resolve(from) {
            Ok(Slot::Taken(node)) => matches!(node.body, Body::Dir),
            Ok(Slot::Free) => return Err(io(from, ErrorKind::NotFound)),
            Err(kind) => return Err(io(from, kind)),
        };
        // Byte equality only: unlike a real volume, this fake does not fold
        // case or Unicode normalization.
        if from == to {
            return Ok(());
        }
        match self.tree.resolve(to) {
            Ok(Slot::Taken(_)) => return Err(io(to, ErrorKind::AlreadyExists)),
            Err(kind) => return Err(io(to, kind)),
            Ok(Slot::Free) => {}
        }
        // As `rename(2)`: nothing moves into its own subtree.
        if moved_dir && to.starts_with(from) {
            return Err(io(to, ErrorKind::InvalidInput));
        }

        self.tree.move_to(from, to);
        // As FSEvents: the two names, not the subtree that moved with them.
        self.changed(from);
        self.changed(to);
        Ok(())
    }
}
