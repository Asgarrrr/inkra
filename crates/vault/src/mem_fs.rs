//! An in-memory `Fs` for tests: one tree of folders and files, resolved as the kernel resolves
//! paths, with gates and injected errors. What it does not model: the vault spec, `MemFs`.

mod errors;
mod faults;
mod fixture;
mod mint;
mod rename;
mod save;
mod tree;
mod watch;

use std::collections::{BTreeMap, BTreeSet};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use futures::channel::oneshot;
use futures::future::Shared;

use crate::fs::{
    DirEntry, FileIdentity, Fs, Kind, Loaded, MAX_TEXT_BYTES, New, Result, Saved, Stamp,
    VaultError, listable,
};
use crate::watch::Watch;

use errors::{io, stamp_of};
pub use faults::Gate;
use mint::Identity;
use tree::{Body, Node, Slot, Tree};

#[derive(Default)]
struct State {
    tree: Tree,
    next_inode: u64,
    unreadable: BTreeSet<PathBuf>,
    unwritable: BTreeSet<PathBuf>,
    clock: u64,
    /// Separate from `unwritable`: that fails a write to a file that already
    /// exists, but a create/rename has no file at the destination yet.
    uncreatable: BTreeSet<PathBuf>,
    blocked_loads: BTreeMap<PathBuf, oneshot::Receiver<()>>,
    held_loads: BTreeMap<PathBuf, Shared<oneshot::Receiver<()>>>,
    blocked_read_bytes: BTreeMap<PathBuf, oneshot::Receiver<()>>,
    blocked_saves: BTreeMap<PathBuf, oneshot::Receiver<()>>,
    blocked_replaces: BTreeMap<PathBuf, oneshot::Receiver<()>>,
    blocked_creates: BTreeMap<PathBuf, oneshot::Receiver<()>>,
    /// Separate from `unwritable`: a note can be writable and still not
    /// removable (no trash on the volume, say).
    untrashable: BTreeSet<PathBuf>,
    /// A move, not a drop, so a trashed note stays recoverable in tests.
    trashed: BTreeMap<PathBuf, Node>,
    /// Loads started per path, found or not.
    loads: BTreeMap<PathBuf, usize>,
    /// Byte reads started per path, found or not.
    reads: BTreeMap<PathBuf, usize>,
    blocked_read_dirs: BTreeMap<PathBuf, oneshot::Receiver<()>>,
    blocked_after_saves: BTreeMap<PathBuf, oneshot::Receiver<()>>,
    blocked_after_renames: BTreeMap<PathBuf, oneshot::Receiver<()>>,
    /// Listings started per path, found or not.
    read_dirs: BTreeMap<PathBuf, usize>,
    watches: Vec<watch::Watching>,
    unwatchable: BTreeSet<PathBuf>,
    failing_saves: BTreeMap<PathBuf, (u32, ErrorKind)>,
    failing_after_preserve: BTreeMap<PathBuf, (u32, ErrorKind)>,
    failing_replaces: BTreeMap<PathBuf, (u32, ErrorKind)>,
    failing_removes: BTreeMap<PathBuf, (u32, ErrorKind)>,
}

impl State {
    /// As `RealFs`: an unreadable, missing or over-`max_len` file is refused before a byte is handed out.
    fn readable_file(&self, path: &Path, max_len: u64) -> Result<(&Node, &[u8])> {
        self.refused_load(path)?;
        let (node, bytes) = self.tree.file(path).map_err(|kind| io(path, kind))?;
        if bytes.len() as u64 > max_len {
            return Err(io(path, ErrorKind::FileTooLarge));
        }
        Ok((node, bytes))
    }

    /// A listed folder, refused as `RealFs` refuses it.
    fn readable_dir(&self, path: &Path) -> Result<()> {
        self.refused_load(path)?;
        self.tree.dir(path).map_err(|kind| io(path, kind))
    }
}

pub struct MemFs {
    state: Mutex<State>,
}

impl Default for MemFs {
    fn default() -> Self {
        Self::new()
    }
}

impl MemFs {
    #[must_use]
    pub fn new() -> Self {
        Self {
            state: Mutex::new(State {
                next_inode: 1,
                ..State::default()
            }),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[async_trait]
impl Fs for MemFs {
    async fn read_dir(&self, path: &Path) -> Result<Vec<DirEntry>> {
        let blocked = {
            let mut state = self.state();
            *state.read_dirs.entry(path.to_path_buf()).or_default() += 1;
            state.blocked_read_dirs.remove(path)
        };
        if let Some(wait) = blocked {
            let _ = wait.await;
        }

        let state = self.state();
        state.readable_dir(path)?;

        let entries = state.tree.children(path);
        Ok(entries
            .filter(|(child, _)| child.file_name().is_some_and(listable))
            .map(|(child, node)| {
                let (kind, size) = match &node.body {
                    Body::Dir => (Kind::Dir, 0),
                    Body::File(bytes) => (Kind::of_file(child), bytes.len() as u64),
                };
                DirEntry {
                    path: child.to_path_buf(),
                    kind,
                    mtime: node.mtime,
                    size,
                    identity: node.identity,
                }
            })
            .collect())
    }

    /// Counts no listing: `read_dirs` counts the vault's walk.
    async fn list_files(&self, dir: &Path) -> Result<Vec<PathBuf>> {
        let state = self.state();
        state.readable_dir(dir)?;
        let files = state.tree.children(dir);
        Ok(files
            .filter(|(file, node)| {
                matches!(node.body, Body::File(_)) && file.file_name().is_some_and(listable)
            })
            .map(|(file, _)| file.to_path_buf())
            .collect())
    }

    async fn check_dir(&self, path: &Path) -> Result<()> {
        self.state().readable_dir(path)
    }

    async fn load(&self, path: &Path) -> Result<Loaded> {
        let (blocked, held) = {
            let mut state = self.state();
            *state.loads.entry(path.to_path_buf()).or_default() += 1;
            (
                state.blocked_loads.remove(path),
                state.held_loads.get(path).cloned(),
            )
        };
        if let Some(wait) = blocked {
            let _ = wait.await;
        }
        if let Some(wait) = held {
            let _ = wait.await;
        }

        let state = self.state();
        let (node, bytes) = state.readable_file(path, MAX_TEXT_BYTES)?;
        let Ok(text) = std::str::from_utf8(bytes) else {
            return Err(VaultError::NotUtf8 {
                path: path.to_path_buf(),
            });
        };
        Ok(Loaded {
            text: crate::fs::normalize_line_endings(text),
            stamp: stamp_of(bytes, node.mtime),
            identity: node.identity,
        })
    }

    /// Counts in `reads`, never in `loads`: reading a file's bytes is no note's load.
    async fn read_bytes(&self, path: &Path, max_len: u64) -> Result<Vec<u8>> {
        let blocked = {
            let mut state = self.state();
            *state.reads.entry(path.to_path_buf()).or_default() += 1;
            state.blocked_read_bytes.remove(path)
        };
        if let Some(wait) = blocked {
            let _ = wait.await;
        }
        let state = self.state();
        let (_, bytes) = state.readable_file(path, max_len)?;
        Ok(bytes.to_vec())
    }

    async fn save(&self, path: &Path, text: &str, expected: Stamp) -> Result<Saved> {
        self.save_text(path, text, expected).await
    }

    async fn create_parents(&self, path: &Path) -> Result<()> {
        let Some(parent) = path.parent() else {
            return Ok(());
        };
        let made = self.state().make_dirs(parent);
        made.map_err(|kind| io(parent, kind))
    }

    async fn replace_bytes(&self, path: &Path, bytes: &[u8]) -> Result<()> {
        let blocked = self.state().blocked_replaces.remove(path);
        if let Some(wait) = blocked {
            let _ = wait.await;
        }
        let mut state = self.state();
        state.injected_replace_failure(path)?;
        if state.unwritable.contains(path) {
            return Err(io(path, ErrorKind::PermissionDenied));
        }
        if let Some(parent) = path.parent() {
            state.make_dirs(parent).map_err(|kind| io(parent, kind))?;
        }
        let node = state.new_file(path, bytes.to_vec(), Identity::Fresh);
        let put = node.and_then(|node| state.tree.put(path.to_path_buf(), node));
        put.map_err(|kind| io(path, kind))?;
        state.changed(path);
        Ok(())
    }

    async fn remove_file(&self, path: &Path) -> Result<()> {
        let mut state = self.state();
        state.injected_remove_failure(path)?;
        match state.tree.resolve(path) {
            // As macOS `unlink` of a folder.
            Ok(Slot::Taken(Node {
                body: Body::Dir, ..
            })) => Err(io(path, ErrorKind::PermissionDenied)),
            Ok(Slot::Taken(_)) => {
                state.tree.take(path);
                state.changed(path);
                Ok(())
            }
            Ok(Slot::Free) | Err(ErrorKind::NotFound) => Ok(()),
            Err(kind) => Err(io(path, kind)),
        }
    }

    async fn create(&self, path: &Path, new: New) -> Result<FileIdentity> {
        let blocked = self.state().blocked_creates.remove(path);
        if let Some(wait) = blocked {
            let _ = wait.await;
        }
        let mut state = self.state();
        if state.uncreatable.contains(path) {
            return Err(io(path, ErrorKind::PermissionDenied));
        }
        match state.tree.resolve(path) {
            Ok(Slot::Taken(_)) => return Err(io(path, ErrorKind::AlreadyExists)),
            Err(kind) => return Err(io(path, kind)),
            Ok(Slot::Free) => {}
        }

        let identity = state.fresh_identity();
        let mtime = state.tick();
        let body = match new {
            New::Note => Body::File(Vec::new()),
            New::Dir => Body::Dir,
        };
        let node = Node {
            mtime,
            identity,
            body,
        };
        let put = state.tree.put(path.to_path_buf(), node);
        put.map_err(|kind| io(path, kind))?;
        state.changed(path);
        Ok(identity)
    }

    async fn rename(&self, from: &Path, to: &Path) -> Result<()> {
        let result = self.state().rename(from, to);
        let blocked = result
            .is_ok()
            .then(|| self.state().blocked_after_renames.remove(from))
            .flatten();
        if let Some(wait) = blocked {
            let _ = wait.await;
        }
        result
    }

    async fn trash(&self, path: &Path) -> Result<()> {
        let mut state = self.state();
        if state.untrashable.contains(path) {
            return Err(io(path, ErrorKind::PermissionDenied));
        }
        match state.tree.resolve(path) {
            Ok(Slot::Taken(_)) => {}
            Ok(Slot::Free) => return Err(io(path, ErrorKind::NotFound)),
            Err(kind) => return Err(io(path, kind)),
        }
        let taken = state.tree.take(path);
        state.trashed.extend(taken);
        state.changed(path);
        Ok(())
    }

    fn watch(&self, root: &Path) -> Result<Watch> {
        self.state().refused_watch(root)?;
        Ok(self.start_watch(root))
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod watch_tests;

#[cfg(test)]
mod fault_tests;
