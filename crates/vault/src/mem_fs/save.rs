use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use futures::channel::oneshot;

use super::errors::{io, stamp_of};
use super::tree::{Body, Node, Slot};
use super::{Identity, MemFs, State};
use crate::conflict::conflict_path;
use crate::fs::{FileIdentity, Mtime, Result, Saved, Stamp, VaultError};
use crate::temp::temp_path;

impl MemFs {
    /// Mints a fresh identity, unlike `insert_file`: `RealFs::save` renames a
    /// temp file over the destination, so the inode changes too.
    pub(super) async fn save_text(
        &self,
        path: &Path,
        text: &str,
        expected: Stamp,
    ) -> Result<Saved> {
        let blocked = self.state().blocked_saves.remove(path);
        if let Some(wait) = blocked {
            let _ = wait.await;
        }
        // `RealFs::save`'s steps, each failing at the path it touches: the copy, then the temp.
        // `fail_next_saves` alone fires first, before any copy (quit-and-failures spec, As built).
        let temp = temp_path(path);
        self.state().injected_save_failure(path, &temp)?;
        let preserved = self.preserve(path, expected)?;
        let written = {
            let mut state = self.state();
            state
                .refused_write(path, &temp)
                .and_then(|()| match preserved {
                    Some(_) => state.injected_failure_after_preserve(path, &temp),
                    None => Ok(()),
                })
                .and_then(|()| state.write_note(path, &temp, text))
        };
        let (stamp, identity, blocked) = written.map_err(|source| match preserved.clone() {
            Some((preserved, stamp)) => VaultError::Unwritten {
                preserved,
                stamp,
                source: Box::new(source),
            },
            None => source,
        })?;
        if let Some(wait) = blocked {
            let _ = wait.await;
        }
        Ok(Saved {
            stamp,
            identity,
            preserved: preserved.map(|(destination, _)| destination),
        })
    }

    /// As `RealFs::preserve`: a file changed since `expected` is copied beside the note first.
    /// The copy is the first file a conflicting save creates, so a read-only folder refuses it.
    fn preserve(&self, path: &Path, expected: Stamp) -> Result<Option<(PathBuf, Stamp)>> {
        let mut state = self.state();
        let Ok(Slot::Taken(Node {
            body: Body::File(existing),
            mtime,
            ..
        })) = state.tree.resolve(path)
        else {
            return Ok(None);
        };
        let stamp = stamp_of(existing, *mtime);
        if stamp == expected {
            return Ok(None);
        }
        let (bytes, mtime) = (existing.clone(), *mtime);
        let destination = state.copy_aside(path, mtime, bytes)?;
        Ok(Some((destination, stamp)))
    }
}

impl State {
    /// `bytes` at the first free conflict name beside `note`, found and written as one step.
    fn copy_aside(&mut self, note: &Path, mtime: Mtime, bytes: Vec<u8>) -> Result<PathBuf> {
        let taken = |candidate: &Path| matches!(self.tree.resolve(candidate), Ok(Slot::Taken(_)));
        let destination = conflict_path(note, mtime, taken);
        if self.unwritable.contains(note) {
            return Err(io(&destination, ErrorKind::PermissionDenied));
        }
        let stamped = self.mint.fresh();
        self.tree.store(&destination, Body::File(bytes), stamped);
        self.changed(&destination);
        Ok(destination)
    }

    /// The save's row of the lookup: a folder or a file above is the note's, a missing folder the temp's.
    fn write_note(
        &mut self,
        path: &Path,
        temp: &Path,
        text: &str,
    ) -> Result<(Stamp, FileIdentity, Option<oneshot::Receiver<()>>)> {
        let bytes = text.as_bytes().to_vec();
        let written = self.write_file(path, bytes, Identity::Fresh, None);
        let (mtime, identity) = written.map_err(|kind| match kind {
            ErrorKind::NotFound => io(temp, kind),
            kind => io(path, kind),
        })?;
        let stamp = stamp_of(text.as_bytes(), mtime);
        // As `RealFs::save`: a temporary file, renamed onto the note.
        self.changed(temp);
        self.changed(path);
        Ok((stamp, identity, self.blocked_after_saves.remove(path)))
    }
}
