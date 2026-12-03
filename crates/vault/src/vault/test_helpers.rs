use std::cmp::Ordering;
use std::collections::HashSet;
use std::path::Path;

use futures::executor::block_on;

use super::order::{Key, compare};
use super::{EntryId, Vault};
use crate::RelPath;
use crate::mem_fs::MemFs;

pub(crate) fn scan(fs: &MemFs) -> Vault {
    block_on(Vault::scan(fs, Path::new("/vault"))).expect("scan")
}

pub(crate) fn rel(path: &str) -> RelPath {
    RelPath::new(Path::new(path)).expect("a relative path")
}

pub(crate) fn id_of(vault: &Vault, path: &str) -> Option<EntryId> {
    vault
        .entries()
        .find(|e| e.path.as_path() == Path::new(path))
        .map(|e| e.id)
}

pub(crate) fn paths(vault: &Vault) -> Vec<String> {
    vault
        .entries()
        .map(|e| e.path.as_path().to_string_lossy().into_owned())
        .collect()
}

/// One row per id and per path, in order, and a live id answers to one inode at most (watcher spec, F5).
pub(crate) fn assert_consistent(vault: &Vault) {
    let state = &vault.state;
    assert_eq!(state.by_id.len(), state.entries.len(), "one row per id");
    for (at, entry) in state.entries.iter().enumerate() {
        assert_eq!(state.by_id.get(&entry.id), Some(&at), "{entry:?}");
    }
    for pair in state.entries.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        let order = compare(&Key::new(&a.path, a.kind), &Key::new(&b.path, b.kind));
        assert_eq!(order, Ordering::Less, "{a:?} before {b:?}");
    }
    let mut answered = HashSet::new();
    for id in state.by_identity.values() {
        assert!(
            !state.by_id.contains_key(id) || answered.insert(*id),
            "{id:?} answers to two inodes"
        );
    }
}
