//! What a write mints: an identity, as a kernel hands out an inode, and a tick of the clock.

use std::io::ErrorKind;
use std::path::Path;
use std::time::{Duration, SystemTime};

use super::State;
use super::tree::{Body, Stamped};
use crate::fs::{FileIdentity, Mtime};

impl State {
    /// `mkdir -p dir`, minting as a write does; one event per folder made.
    pub(super) fn make_dirs(&mut self, dir: &Path) -> std::result::Result<(), ErrorKind> {
        let Self {
            tree,
            next_inode,
            clock,
            ..
        } = self;
        let made = tree.make_dirs(dir, || mint(next_inode, clock))?;
        for dir in &made {
            self.changed(dir);
        }
        Ok(())
    }

    /// A new note or folder at a free name, with a fresh identity.
    pub(super) fn put(
        &mut self,
        path: &Path,
        body: Body,
    ) -> std::result::Result<Stamped, ErrorKind> {
        let Self {
            tree,
            next_inode,
            clock,
            ..
        } = self;
        tree.put(path, body, || mint(next_inode, clock))
    }

    /// As `put`, at a name the caller found free under a folder: nothing is left to refuse.
    pub(super) fn put_free(&mut self, path: &Path, body: Body) -> Stamped {
        let Self {
            tree,
            next_inode,
            clock,
            ..
        } = self;
        tree.store(path, body, mint(next_inode, clock))
    }

    /// A file written at `path`; `mtime`, when given, replaces the tick a fixture still spends.
    pub(super) fn write_file(
        &mut self,
        path: &Path,
        bytes: Vec<u8>,
        identity: Identity,
        mtime: Option<Mtime>,
    ) -> std::result::Result<Stamped, ErrorKind> {
        let Self {
            tree,
            next_inode,
            clock,
            ..
        } = self;
        tree.write_file(path, bytes, |kept| {
            let identity = match (identity, kept) {
                (Identity::Given(identity), _) | (Identity::Kept, Some(identity)) => identity,
                (Identity::Kept, None) | (Identity::Fresh, _) => next_identity(next_inode),
            };
            let ticked = next_tick(clock);
            (mtime.unwrap_or(ticked), identity)
        })
    }
}

/// The identity a written file gets.
pub(super) enum Identity {
    /// The path's, as a writer in place keeps it; a new path mints one.
    Kept,
    /// As `RealFs` renames a temp over the path.
    Fresh,
    /// One `State::admit` let in first.
    Given(FileIdentity),
}

fn mint(next_inode: &mut u64, clock: &mut u64) -> Stamped {
    let identity = next_identity(next_inode);
    (next_tick(clock), identity)
}

fn next_identity(next_inode: &mut u64) -> FileIdentity {
    let inode = *next_inode;
    *next_inode = past(inode);
    FileIdentity { device: 1, inode }
}

impl State {
    /// A given identity enters: the counter rises past its inode, so no mint repeats it.
    pub(super) fn admit(&mut self, identity: FileIdentity) -> Identity {
        self.next_inode = self.next_inode.max(past(identity.inode));
        Identity::Given(identity)
    }
}

/// The inode after `inode`; only a fixture's given inode can leave none.
fn past(inode: u64) -> u64 {
    inode
        .checked_add(1)
        .unwrap_or_else(|| panic!("MemFs fixture: inode {inode} leaves no inode to mint"))
}

/// Advances one second. A fixed clock would make every write of a path
/// compare equal, putting conflict detection out of reach of any test.
fn next_tick(clock: &mut u64) -> Mtime {
    *clock += 1;
    Mtime(SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000 + *clock))
}
