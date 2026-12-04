//! Our own rename, written into the vault before a walk reads it (quit-and-failures spec, Q7).

use std::cmp::Ordering;
use std::ops::Range;
use std::sync::Arc;

use super::order::{self, Key, compare};
use super::{Entry, EntryId, Vault};
use crate::RelPath;
use crate::fs::Kind;

impl Vault {
    /// Our own rename, after `Fs::rename` succeeded: the entry, and a folder's subtree, take `to`.
    /// What was listed at `to` loses its path, not its identity: `to` was free, but its file may be
    /// elsewhere, and a walk that finds the inode lists it there under its id. Only while `id` is
    /// listed at `from`: anywhere else, a walk saw the file after the rename. Whether it changed.
    #[must_use]
    pub(crate) fn renamed(&mut self, id: EntryId, from: &RelPath, to: &RelPath) -> bool {
        let Some(&at) = self.state.by_id.get(&id) else {
            return false;
        };
        let entries = &self.state.entries;
        if entries[at].path != *from || from == to {
            return false;
        }
        let moving = subtree(entries, at);
        let moved: Vec<Entry> = entries[moving.clone()]
            .iter()
            .map(|entry| {
                let path = entry.path.moved(from, to);
                // A file's kind is its name's: a rename can turn an asset into a note.
                let kind = match entry.kind {
                    Kind::Note | Kind::Asset => Kind::of_file(path.as_path()),
                    Kind::Dir => Kind::Dir,
                };
                Entry {
                    path,
                    kind,
                    ..entry.clone()
                }
            })
            .collect();
        let displaced = order::at(entries, to).map(|at| subtree(entries, at));
        let mut rows: Vec<Entry> = entries
            .iter()
            .enumerate()
            .filter(|(at, _)| {
                !moving.contains(at) && !displaced.as_ref().is_some_and(|block| block.contains(at))
            })
            .map(|(_, entry)| entry.clone())
            .collect();
        let key = Key::new(&moved[0].path, moved[0].kind);
        let start = rows.partition_point(|entry| {
            compare(&Key::new(&entry.path, entry.kind), &key) == Ordering::Less
        });
        rows.splice(start..start, moved);

        let state = Arc::make_mut(&mut self.state);
        if let Some(block) = displaced {
            for entry in &state.entries[block] {
                state.by_id.remove(&entry.id);
            }
            state.departures.renew();
        }
        // Only a row whose index changed needs a new `by_id` entry; no bound decides which moved.
        for (at, entry) in rows.iter().enumerate() {
            if state.entries.get(at).is_none_or(|old| old.id != entry.id) {
                state.by_id.insert(entry.id, at);
            }
        }
        state.entries = rows.into();
        true
    }
}

/// The row at `at` and, for a folder, the rows of its subtree, which follow it.
fn subtree(entries: &[Entry], at: usize) -> Range<usize> {
    let root = &entries[at];
    let end = match root.kind {
        Kind::Dir => entries[at + 1..]
            .iter()
            .position(|entry| !entry.path.starts_with(&root.path))
            .map_or(entries.len(), |len| at + 1 + len),
        Kind::Note | Kind::Asset => at + 1,
    };
    at..end
}

#[cfg(test)]
mod tests;
