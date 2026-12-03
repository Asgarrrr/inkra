//! Our own rename, written into the vault before a walk reads it (quit-and-failures spec, Q7).

use std::cmp::Ordering;
use std::ops::Range;
use std::sync::Arc;

use super::order::{Key, compare};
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
        let Some(moved) = entries[moving.clone()]
            .iter()
            .map(|entry| {
                let rest = entry.path.as_path().strip_prefix(from.as_path()).ok()?;
                let path = RelPath::new(&to.as_path().join(rest))?;
                // A file's kind is its name's: a rename can turn an asset into a note.
                let kind = match entry.kind {
                    Kind::Note | Kind::Asset => Kind::of_file(path.as_path()),
                    Kind::Dir => Kind::Dir,
                };
                Some(Entry {
                    path,
                    kind,
                    ..entry.clone()
                })
            })
            .collect::<Option<Vec<Entry>>>()
        else {
            return false;
        };
        // `compare` reads a kind only where components diverge, so the row at `to` is `Equal` under
        // the query of its own kind; a stale row's kind is unknown.
        let displaced = [Kind::Dir, Kind::Note].into_iter().find_map(|kind| {
            let query = Key::new(to, kind);
            let at = entries
                .binary_search_by(|entry| compare(&Key::new(&entry.path, entry.kind), &query))
                .ok()?;
            Some(subtree(entries, at))
        });
        let gone: Vec<EntryId> = displaced
            .clone()
            .map(|block| entries[block].iter().map(|entry| entry.id).collect())
            .unwrap_or_default();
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
        let end = start + moved.len();
        rows.splice(start..start, moved);

        // Only the rows between the block's two places moved, unless a displaced block shifted every later one.
        let first = displaced
            .as_ref()
            .map_or(moving.start, |block| block.start.min(moving.start))
            .min(start);
        let last = if gone.is_empty() {
            end.max(moving.end)
        } else {
            rows.len()
        };
        let state = Arc::make_mut(&mut self.state);
        for id in &gone {
            state.by_id.remove(id);
        }
        for (at, entry) in rows.iter().enumerate().take(last).skip(first) {
            state.by_id.insert(entry.id, at);
        }
        if !gone.is_empty() {
            state.departures.renew();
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
