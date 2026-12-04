use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use super::tree::Body;
use super::{Identity, MemFs, State};
use crate::fs::{FileIdentity, Mtime};

// Each fixture panics on a disk that cannot exist: a file over a folder, a folder over a file,
// anything under a file, a link from nothing, from a folder or onto a taken name.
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
        // It enters before the parents mint, so none of them takes it.
        let given = self.state().admit(identity);
        self.insert(&path.into(), text.into().into_bytes(), given, None);
    }

    /// As `insert_file`, at a given mtime: a real disk's carries nanoseconds, a tick's does not.
    pub fn insert_with_mtime(&self, path: impl Into<PathBuf>, text: &str, mtime: Mtime) {
        let bytes = text.as_bytes().to_vec();
        self.insert(&path.into(), bytes, Identity::Kept, Some(mtime));
    }

    fn insert(&self, path: &Path, bytes: Vec<u8>, identity: Identity, mtime: Option<Mtime>) {
        let mut state = self.state();
        let written = state.make_parents(path);
        fixture(
            path,
            written.and_then(|()| state.write_file(path, bytes, identity, mtime)),
        );
        state.changed(path);
    }

    /// Creates the folder and every parent, as `mkdir -p`: a folder already there stays as it is.
    pub fn insert_dir(&self, path: impl Into<PathBuf>) {
        let path = path.into();
        let mut state = self.state();
        fixture(&path, state.make_dirs(&path));
    }

    /// As `rm -r`: a folder goes with its subtree.
    pub fn remove(&self, path: &Path) {
        let mut state = self.state();
        for (gone, _) in state.tree.take(path) {
            state.changed(&gone);
        }
    }

    /// `to` holds a copy of `from`'s file and its identity; a save through one does not reach the
    /// other.
    pub fn hard_link(&self, from: &Path, to: impl Into<PathBuf>) {
        let to = to.into();
        let mut state = self.state();
        let (node, bytes) = fixture(from, state.tree.file(from));
        let (stamped, body) = ((node.mtime, node.identity), Body::File(bytes.to_vec()));
        let linked = state.make_parents(&to);
        fixture(
            &to,
            linked.and_then(|()| state.tree.put(&to, body, || stamped)),
        );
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
    fn make_parents(&mut self, path: &Path) -> Result<(), ErrorKind> {
        path.parent()
            .map_or(Ok(()), |parent| self.make_dirs(parent))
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
