//! What a write mints: an identity, as a kernel hands out an inode, and a tick of the clock.

use std::io::ErrorKind;
use std::path::Path;
use std::time::{Duration, SystemTime};

use super::State;
use super::tree::{Body, Node, Slot};
use crate::fs::{FileIdentity, Mtime};

impl State {
    pub(super) fn fresh_identity(&mut self) -> FileIdentity {
        next_identity(&mut self.next_inode)
    }

    pub(super) fn tick(&mut self) -> Mtime {
        next_tick(&mut self.clock)
    }

    /// `mkdir -p dir`, minting as a write does; one event per folder made.
    pub(super) fn make_dirs(&mut self, dir: &Path) -> std::result::Result<(), ErrorKind> {
        let Self {
            tree,
            next_inode,
            clock,
            ..
        } = self;
        let made = tree.make_dirs(dir, || {
            let identity = next_identity(next_inode);
            (next_tick(clock), identity)
        })?;
        for dir in &made {
            self.changed(dir);
        }
        Ok(())
    }

    /// A file for `path`, not yet stored: refused before it mints, so a failed write spends nothing.
    pub(super) fn new_file(
        &mut self,
        path: &Path,
        bytes: Vec<u8>,
        identity: Identity,
    ) -> std::result::Result<Node, ErrorKind> {
        let kept = match self.tree.resolve(path)? {
            Slot::Taken(Node {
                body: Body::Dir, ..
            }) => return Err(ErrorKind::IsADirectory),
            Slot::Taken(node) => Some(node.identity),
            Slot::Free => None,
        };
        let identity = match (identity, kept) {
            (Identity::Given(identity), _) | (Identity::Kept, Some(identity)) => identity,
            (Identity::Kept, None) | (Identity::Fresh, _) => self.fresh_identity(),
        };
        let mtime = self.tick();
        let body = Body::File(bytes);
        Ok(Node {
            mtime,
            identity,
            body,
        })
    }
}

/// The identity a written file gets.
pub(super) enum Identity {
    /// The path's, as a writer in place keeps it; a new path mints one.
    Kept,
    /// As `RealFs` renames a temp over the path.
    Fresh,
    Given(FileIdentity),
}

fn next_identity(next_inode: &mut u64) -> FileIdentity {
    let inode = *next_inode;
    *next_inode += 1;
    FileIdentity { device: 1, inode }
}

/// Advances one second. A fixed clock would make every write of a path
/// compare equal, putting conflict detection out of reach of any test.
fn next_tick(clock: &mut u64) -> Mtime {
    *clock += 1;
    Mtime(SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000 + *clock))
}
