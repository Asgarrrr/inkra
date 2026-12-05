use std::ops::{Deref, Range};

use inkra_text::ByteOffset;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conceal {
    /// What reveals it: the whole element.
    pub element: Range<ByteOffset>,
    /// What it hides; inside `element` and inside one line.
    pub marker: Range<ByteOffset>,
    /// `""` hides the marker; anything else replaces it.
    pub replacement: &'static str,
}

/// A conceal is active — hidden — when its element does not touch the selection, ends included (D4).
#[must_use]
pub fn is_active(conceal: &Conceal, selection: &Range<ByteOffset>) -> bool {
    !(conceal.element.start <= selection.end && selection.start <= conceal.element.end)
}

/// A parse's conceals, sorted by `marker.start`, with the bounds `touched` searches. Elements
/// nest, and a closing marker can follow a selection its element holds, so neither end of an
/// element is sorted: each side of the search needs its own monotone bound.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Conceals {
    list: Vec<Conceal>,
    /// At `i`, the furthest `element.end` among `list[..=i]`.
    max_end: Vec<ByteOffset>,
    /// At `i`, the earliest `element.start` among `list[i..]`.
    min_start: Vec<ByteOffset>,
}

impl From<Vec<Conceal>> for Conceals {
    fn from(mut list: Vec<Conceal>) -> Self {
        // A few sorted runs: the stable sort merges them in near-linear time.
        list.sort_by_key(|conceal| conceal.marker.start);
        let max_end = list
            .iter()
            .scan(ByteOffset::default(), |max, conceal| {
                *max = (*max).max(conceal.element.end);
                Some(*max)
            })
            .collect();
        let mut min_start: Vec<_> = list
            .iter()
            .rev()
            .scan(ByteOffset::new(usize::MAX), |min, conceal| {
                *min = (*min).min(conceal.element.start);
                Some(*min)
            })
            .collect();
        min_start.reverse();
        Self {
            list,
            max_end,
            min_start,
        }
    }
}

impl Deref for Conceals {
    type Target = [Conceal];

    fn deref(&self) -> &[Conceal] {
        &self.list
    }
}

impl Conceals {
    /// The conceals whose element touches `selection`, in order; two selections reveal the same
    /// text iff these are equal. Each conceal before `first` ends before the selection starts,
    /// and each one from `last` starts after it ends.
    pub fn touched<'a>(
        &'a self,
        selection: &'a Range<ByteOffset>,
    ) -> impl Iterator<Item = &'a Conceal> {
        let first = self.max_end.partition_point(|&end| end < selection.start);
        let last = self
            .min_start
            .partition_point(|&start| start <= selection.end);
        self.list[..last]
            .iter()
            .skip(first)
            .filter(|conceal| !is_active(conceal, selection))
    }
}

#[cfg(test)]
mod tests;
