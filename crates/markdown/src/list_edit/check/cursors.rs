//! The judge reads its parses' sorted entries at ascending offsets: one binary search where the
//! window starts, then a walk (list editing spec, D10, the narrowing).

use std::ops::Range;

use crate::Leaf;
use crate::list_edit::Doc;

/// The entries of a sorted slice whose key lies below an offset, asked at ascending offsets.
pub(super) struct Below<'a, T> {
    sorted: &'a [T],
    key: fn(&T) -> usize,
    passed: usize,
}

impl<'a, T> Below<'a, T> {
    pub(super) fn new(sorted: &'a [T], key: fn(&T) -> usize, from: usize) -> Self {
        Self {
            sorted,
            key,
            passed: sorted.partition_point(|entry| key(entry) < from),
        }
    }

    /// How many keys lie below `at`.
    pub(super) fn at(&mut self, at: usize) -> usize {
        let rest = &self.sorted[self.passed..];
        self.passed += rest
            .iter()
            .take_while(|entry| (self.key)(entry) < at)
            .count();
        self.passed
    }

    /// The first entry whose key is at least `at`.
    pub(super) fn first_from(&mut self, at: usize) -> Option<&'a T> {
        let passed = self.at(at);
        self.sorted.get(passed)
    }
}

/// The index range of `sorted`'s entries whose key lies in `span`.
pub(super) fn span<T>(
    sorted: &[T],
    span: &Range<usize>,
    key: impl Fn(&T) -> usize,
) -> Range<usize> {
    let start = sorted.partition_point(|entry| key(entry) < span.start);
    start..start + sorted[start..].partition_point(|entry| key(entry) < span.end)
}

/// A parse's leaves, read at ascending offsets.
pub(super) struct Leaves<'a> {
    leaves: &'a [Leaf],
}

impl<'a> Leaves<'a> {
    /// The leaves that reach `from` or past it.
    pub(super) fn new(doc: Doc<'a>, from: usize) -> Self {
        let leaves = &doc.markdown.structure.leaves;
        let passed = leaves.partition_point(|leaf| leaf.range.end.get() <= from);
        Self {
            leaves: &leaves[passed..],
        }
    }

    /// The first leaf that reaches `at..=end`, a line's text from its text start: a task box the
    /// gutter does not read may come first (J1 amendment 4). `None` past every leaf.
    pub(super) fn at(&mut self, at: usize, end: usize) -> Option<&'a Leaf> {
        let passed = self
            .leaves
            .iter()
            .take_while(|leaf| leaf.range.end.get() <= at)
            .count();
        self.leaves = &self.leaves[passed..];
        self.leaves
            .first()
            .filter(|leaf| leaf.range.start.get() <= end)
    }
}

#[cfg(test)]
mod tests;
