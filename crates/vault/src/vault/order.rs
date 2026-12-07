//! The order of a vault's rows, and finding one in it.

use std::cmp::Ordering;
use std::path::Component;

use super::{Entry, Row};
use crate::RelPath;
use crate::fs::Kind;

/// Directories first at each level, each followed by its subtree (vault spec, "Ordering").
pub(super) fn compare(a: &Key<'_>, b: &Key<'_>) -> Ordering {
    let (a_components, b_components) = (&a.components, &b.components);
    for (i, (x, y)) in a_components.iter().zip(b_components.iter()).enumerate() {
        let x_is_dir = i + 1 < a_components.len() || a.kind == Kind::Dir;
        let y_is_dir = i + 1 < b_components.len() || b.kind == Kind::Dir;
        // Kind even under equal names: a walk can find a file at a folder whose rows it kept.
        let order = y_is_dir.cmp(&x_is_dir).then_with(|| x.cmp(y));
        if order != Ordering::Equal {
            return order;
        }
    }
    // An ancestor of the other: the ancestor comes first.
    a_components.len().cmp(&b_components.len())
}

/// A path split once, not once per comparison.
pub(super) struct Key<'a> {
    components: Vec<Component<'a>>,
    kind: Kind,
}

impl<'a> Key<'a> {
    pub(super) fn new(path: &'a RelPath, kind: Kind) -> Self {
        Self {
            components: path.as_path().components().collect(),
            kind,
        }
    }
}

pub(super) fn sorted(rows: Vec<Row>) -> Vec<Row> {
    let order: Vec<usize> = {
        let keys: Vec<Key<'_>> = rows
            .iter()
            .map(|row| Key::new(&row.path, row.kind))
            .collect();
        let mut order: Vec<usize> = (0..rows.len()).collect();
        order.sort_by(|&a, &b| compare(&keys[a], &keys[b]));
        order
    };
    let mut rows: Vec<Option<Row>> = rows.into_iter().map(Some).collect();
    order.into_iter().filter_map(|at| rows[at].take()).collect()
}

/// The index of the row at `path` in `entries`, sorted by `compare`, unless that row is not a `kind`.
pub(super) fn position(entries: &[Entry], path: &RelPath, kind: Kind) -> Option<usize> {
    search(entries, path, kind).filter(|&at| entries[at].kind == kind)
}

/// The index of the row at `path` in `entries`, sorted by `compare`, whatever its kind.
pub(super) fn at(entries: &[Entry], path: &RelPath) -> Option<usize> {
    [Kind::Dir, Kind::Note]
        .into_iter()
        .find_map(|kind| search(entries, path, kind))
}

/// The query's kind places `path` among its siblings, so a row of another kind there may be missed.
fn search(entries: &[Entry], path: &RelPath, kind: Kind) -> Option<usize> {
    let query = Key::new(path, kind);
    // A note and an asset at `path` are both files to `compare`, so either is `Equal` to the query.
    entries
        .binary_search_by(|entry| compare(&Key::new(&entry.path, entry.kind), &query))
        .ok()
}
