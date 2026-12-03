use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use super::MemFs;
use super::errors::{io, stamp_of};
use crate::fs::{Result, Saved, Stamp, VaultError};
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
        let refused = {
            let mut state = self.state();
            state
                .refused_write(path, &temp)
                .and_then(|()| match preserved {
                    Some(_) => state.injected_failure_after_preserve(path, &temp),
                    None => Ok(()),
                })
        };
        if let Err(source) = refused {
            return Err(match preserved {
                Some((preserved, stamp)) => VaultError::Unwritten {
                    preserved,
                    stamp,
                    source: Box::new(source),
                },
                None => source,
            });
        }

        let (stamp, identity, blocked) = {
            let mut state = self.state();
            let identity = Self::fresh_identity(&mut state);
            let bytes = text.as_bytes().to_vec();
            let mtime = Self::put_file(&mut state, path.to_path_buf(), bytes, Some(identity));
            let stamp = stamp_of(text.as_bytes(), mtime);
            // As `RealFs::save`: a temporary file, renamed onto the note.
            state.changed(&temp);
            state.changed(path);
            (stamp, identity, state.blocked_after_saves.remove(path))
        };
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
        let state = self.state();
        let Some((existing, mtime, _)) = state.files.get(path) else {
            return Ok(None);
        };
        let stamp = stamp_of(existing, *mtime);
        if stamp == expected {
            return Ok(None);
        }
        let destination =
            crate::conflict::conflict_path(path, *mtime, |candidate| state.exists(candidate));
        if state.unwritable.contains(path) {
            return Err(io(&destination, ErrorKind::PermissionDenied));
        }
        let bytes = existing.clone();
        drop(state);
        self.insert_bytes(destination.clone(), bytes);
        Ok(Some((destination, stamp)))
    }
}
