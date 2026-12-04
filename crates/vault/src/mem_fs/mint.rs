//! What a write mints: an identity, as a kernel hands out an inode, and a tick of the clock.

use std::io::ErrorKind;
use std::path::Path;
use std::time::{Duration, SystemTime};

use super::State;
use super::tree::{self, Body, Slot, Stamped};
use crate::fs::{FileIdentity, Mtime};

impl State {
    /// `mkdir -p dir`, minting as a write does; one event per folder made.
    pub(super) fn make_dirs(&mut self, dir: &Path) -> std::result::Result<(), ErrorKind> {
        let Self {
            tree,
            last_inode,
            clock,
            ..
        } = self;
        let made = tree.make_dirs(dir, || mint(last_inode, clock))?;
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
            last_inode,
            clock,
            ..
        } = self;
        tree.put(path, body, || mint(last_inode, clock))
    }

    /// A fresh identity and tick, for a node its caller stores.
    pub(super) fn mint(&mut self) -> Stamped {
        mint(&mut self.last_inode, &mut self.clock)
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
            last_inode,
            clock,
            ..
        } = self;
        tree.write_file(path, bytes, |kept| {
            stamp(identity, kept, mtime, last_inode, clock)
        })
    }

    /// As `write_file`, once `make_parents` made the folders above `path`.
    pub(super) fn write_file_making_parents(
        &mut self,
        path: &Path,
        bytes: Vec<u8>,
        identity: Identity,
        mtime: Option<Mtime>,
    ) -> std::result::Result<Stamped, ErrorKind> {
        let kept = self.make_parents(path, tree::kept)?;
        let Self {
            tree,
            last_inode,
            clock,
            ..
        } = self;
        let stamped = stamp(identity, kept, mtime, last_inode, clock);
        Ok(tree.store(path, Body::File(bytes), stamped))
    }

    /// `mkdir -p` of `path`'s parent, then what `rule` reads from `path`'s slot: that walk is the
    /// one refusal above `path`. One event per folder made.
    pub(super) fn make_parents<T>(
        &mut self,
        path: &Path,
        rule: impl FnOnce(Slot<'_>) -> std::result::Result<T, ErrorKind>,
    ) -> std::result::Result<T, ErrorKind> {
        let Self {
            tree,
            last_inode,
            clock,
            ..
        } = self;
        let (made, slot) = tree.make_parents(path, || mint(last_inode, clock))?;
        let read = rule(slot);
        for dir in &made {
            self.changed(dir);
        }
        read
    }
}

/// What a file written over `kept` (`None` at a free name) gets.
fn stamp(
    identity: Identity,
    kept: Option<FileIdentity>,
    mtime: Option<Mtime>,
    last_inode: &mut u64,
    clock: &mut u64,
) -> Stamped {
    let identity = match (identity, kept) {
        (Identity::Given(identity), _) | (Identity::Kept, Some(identity)) => identity,
        (Identity::Kept, None) | (Identity::Fresh, _) => next_identity(last_inode),
    };
    let ticked = next_tick(clock);
    (mtime.unwrap_or(ticked), identity)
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

fn mint(last_inode: &mut u64, clock: &mut u64) -> Stamped {
    let identity = next_identity(last_inode);
    (next_tick(clock), identity)
}

/// The inode after the highest one held or given.
fn next_identity(last_inode: &mut u64) -> FileIdentity {
    let last = *last_inode;
    let inode = last
        .checked_add(1)
        .unwrap_or_else(|| panic!("MemFs: no inode left to mint after {last}"));
    *last_inode = inode;
    FileIdentity { device: 1, inode }
}

impl State {
    /// A given identity enters: the counter rises to its inode, so no mint repeats it.
    pub(super) fn admit(&mut self, identity: FileIdentity) -> Identity {
        self.last_inode = self.last_inode.max(identity.inode);
        Identity::Given(identity)
    }
}

/// Advances one second. A fixed clock would make every write of a path
/// compare equal, putting conflict detection out of reach of any test.
fn next_tick(clock: &mut u64) -> Mtime {
    *clock += 1;
    Mtime(SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000 + *clock))
}
