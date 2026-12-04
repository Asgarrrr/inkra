//! Reading a note at the stamp the index holds for it, as vault search, quick open's excerpts
//! and the backlinks panel do: what a read gave, when reads stop, the texts kept between reads.

use std::io::ErrorKind;
use std::sync::Arc;

use inkra_vault::{EntryId, Loaded, Stamp, VaultError};

mod cache;

pub use cache::{TEXT_CACHE_BYTES, TextCache};

/// After this many failed reads, reads stop: the disk is failing, not the notes.
pub const READ_FAILURES: usize = 8;

/// A note to read: its file as scanned and the stamp the index holds for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub id: EntryId,
    /// Relative to the vault root, as scanned.
    pub path: Arc<str>,
    /// The stamp of the text its words came from.
    pub stamp: Stamp,
}

/// What reading a candidate gave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Read {
    Text {
        text: Arc<str>,
        stamp: Stamp,
    },
    Gone,
    NotUtf8,
    /// Any other error: the note may be fine, so it is not stale.
    Failed,
}

impl From<Result<Loaded, VaultError>> for Read {
    /// A candidate's `Fs::load`: a missing file is gone, any error but `NotUtf8` a failure.
    fn from(load: Result<Loaded, VaultError>) -> Self {
        match load {
            Ok(loaded) => Self::Text {
                text: loaded.text.into(),
                stamp: loaded.stamp,
            },
            Err(VaultError::NotUtf8 { .. }) => Self::NotUtf8,
            Err(error) if error.io_kind() == Some(ErrorKind::NotFound) => Self::Gone,
            Err(_) => Self::Failed,
        }
    }
}

#[cfg(test)]
mod cache_tests;
#[cfg(test)]
mod tests;
