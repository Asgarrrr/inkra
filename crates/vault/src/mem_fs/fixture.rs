use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use super::tree::{Body, Node, Slot};
use super::{Identity, MemFs, State};
use crate::fs::{FileIdentity, Mtime};

// Each fixture panics on a disk that cannot exist: a file over a folder, a folder over a file,
// anything under a file, a link from a folder or onto a taken name.
impl MemFs {
    /// Creates every parent directory. Reuses the identity if the path
    /// already exists, so writing to a file does not change what it is.
    pub fn insert_file(&self, path: impl Into<PathBuf>, text: impl Into<String>) {
        self.insert(&path.into(), text.into().into_bytes(), Identity::Kept, None);
    }

    /// As `insert_file`, with bytes that need not be UTF-8.
    pub fn insert_bytes(&self, path: impl Into<PathBuf>, bytes: impl Into<Vec<u8>>) {
        self.insert(&path.into(), bytes.into(), Identity::Kept, None);
    }

    /// As `insert_file`, under a given identity: a real filesystem reuses a freed inode.
    pub fn insert_file_with_identity(
        &self,
        path: impl Into<PathBuf>,
        text: impl Into<String>,
        identity: FileIdentity,
    ) {
        let bytes = text.into().into_bytes();
        self.insert(&path.into(), bytes, Identity::Given(identity), None);
    }

    /// As `insert_file`, at a given mtime: a real disk's carries nanoseconds, a tick's does not.
    pub fn insert_with_mtime(&self, path: impl Into<PathBuf>, text: &str, mtime: Mtime) {
        let bytes = text.as_bytes().to_vec();
        self.insert(&path.into(), bytes, Identity::Kept, Some(mtime));
    }

    fn insert(&self, path: &Path, bytes: Vec<u8>, identity: Identity, mtime: Option<Mtime>) {
        let mut state = self.state();
        state.make_parents(path);
        let mut node = fixture(path, state.new_file(path, bytes, identity));
        node.mtime = mtime.unwrap_or(node.mtime);
        fixture(path, state.tree.put(path.to_path_buf(), node));
        state.changed(path);
    }

    /// Creates every parent directory, as `insert_file` does; an existing folder takes a new stamp.
    pub fn insert_dir(&self, path: impl Into<PathBuf>) {
        let path = path.into();
        let mut state = self.state();
        state.make_parents(&path);
        let identity = state.fresh_identity();
        let mtime = state.tick();
        let body = Body::Dir;
        let node = Node {
            mtime,
            identity,
            body,
        };
        fixture(&path, state.tree.put(path.clone(), node));
        state.changed(&path);
    }

    /// As `rm -r`: a folder goes with its subtree.
    pub fn remove(&self, path: &Path) {
        let mut state = self.state();
        for (gone, _) in state.tree.take(path) {
            state.changed(&gone);
        }
    }

    /// `to` holds a copy of `from`'s file and its identity; a save through one does not reach the
    /// other. Links nothing when nothing is at `from`.
    pub fn hard_link(&self, from: &Path, to: impl Into<PathBuf>) {
        let to = to.into();
        let mut state = self.state();
        let node = match state.tree.file(from) {
            Ok((node, _)) => node.clone(),
            Err(ErrorKind::IsADirectory) => fixture(from, Err(ErrorKind::IsADirectory)),
            Err(_) => return,
        };
        state.make_parents(&to);
        let free = match state.tree.resolve(&to) {
            Ok(Slot::Taken(_)) => Err(ErrorKind::AlreadyExists),
            resolved => resolved.map(drop),
        };
        fixture(&to, free.and_then(|()| state.tree.put(to.clone(), node)));
        state.changed(&to);
    }

    /// # Panics
    /// If the trashed bytes are not UTF-8.
    #[must_use]
    pub fn trashed(&self, path: &Path) -> Option<String> {
        self.state()
            .trashed
            .get(path)
            .and_then(|node| match &node.body {
                Body::File(bytes) => Some(utf8(path, bytes)),
                Body::Dir => None,
            })
    }

    /// How many loads of `path` have started.
    #[must_use]
    pub fn loads(&self, path: &Path) -> usize {
        self.state().loads.get(path).copied().unwrap_or_default()
    }

    /// How many byte reads of `path` have started.
    #[must_use]
    pub fn reads(&self, path: &Path) -> usize {
        self.state().reads.get(path).copied().unwrap_or_default()
    }

    /// How many listings of `path` have started.
    #[must_use]
    pub fn read_dirs(&self, path: &Path) -> usize {
        self.state()
            .read_dirs
            .get(path)
            .copied()
            .unwrap_or_default()
    }

    /// # Panics
    /// If the bytes at `path` are not UTF-8.
    #[must_use]
    pub fn read_to_string(&self, path: &Path) -> Option<String> {
        let state = self.state();
        state
            .tree
            .file(path)
            .ok()
            .map(|(_, bytes)| utf8(path, bytes))
    }
}

impl State {
    fn make_parents(&mut self, path: &Path) {
        if let Some(parent) = path.parent() {
            fixture(parent, self.make_dirs(parent));
        }
    }
}

fn fixture<T>(path: &Path, result: Result<T, ErrorKind>) -> T {
    match result {
        Ok(value) => value,
        Err(kind) => panic!("MemFs fixture: {}: {kind:?}", path.display()),
    }
}

fn utf8(path: &Path, bytes: &[u8]) -> String {
    let Ok(text) = String::from_utf8(bytes.to_vec()) else {
        panic!("{} is not valid UTF-8", path.display());
    };
    text
}
