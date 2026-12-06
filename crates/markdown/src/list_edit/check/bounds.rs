//! Condition 4: past the last hunk's line, the parse is the old one shifted (list editing spec,
//! D10). Past the window it is by construction, so the condition reads up to the window's end.

use std::ops::Range;

use inkra_text::{ByteOffset, Hunk};

use super::cursors::span;
use super::{Check, lines};
use crate::spans::line_end;

impl Check<'_> {
    /// Condition 4: past the last hunk's line, the entries that start there are the old ones
    /// shifted by the edit's growth.
    pub(super) fn bounds(&self) -> bool {
        let Some(last) = self.hunks.last() else {
            return true;
        };
        let (old, new) = (self.old.markdown, self.new.markdown);
        // A transient item may read as no item and hand its lines on, and a removed item hands its
        // lines to its heir; conditions 1 and 3 read them.
        let removed = self.plan.removed.iter().map(|removed| removed.item);
        let edited = self
            .plan
            .transient
            .iter()
            .copied()
            .chain(removed)
            .map(|at| old.structure.items[at].end.get())
            .fold(last.range.end.get(), usize::max);
        let after = line_end(self.old.text, edited) + 1;
        // A split leaf ends below the last hunk's line; condition 3 reads it (J1 amendment 3).
        let split = lines::leaf_at(&old.structure.leaves, after)
            .filter(|leaf| leaf.range.start.get() < after);
        let from = split.map_or(after, |leaf| {
            line_end(self.old.text, leaf.range.end.get()) + 1
        });
        let by: isize = self.hunks.iter().map(Hunk::growth).sum();
        let past = (from..self.window.old.end, by, self.window.new.end);
        let opened = |quote: &Range<ByteOffset>| self.plan.opened.contains(&quote.start);
        same_past(
            (&old.structure.items, &new.structure.items),
            past.clone(),
            |item| item.marker,
            |item, by| (moved(item.marker, by), moved(item.end, by)),
            |_| false,
        ) && same_past(
            (&old.structure.quotes, &new.structure.quotes),
            past.clone(),
            |quote| quote.start,
            |quote, by| moved(quote.start, by),
            opened,
        ) && same_past(
            (&old.structure.leaves, &new.structure.leaves),
            past.clone(),
            |leaf| leaf.range.start,
            |leaf, by| {
                (
                    moved(leaf.range.start, by),
                    moved(leaf.range.end, by),
                    leaf.kind,
                )
            },
            |_| false,
        ) && same_past(
            (&old.code_blocks, &new.code_blocks),
            past.clone(),
            |block| block.range.start,
            |block, by| (moved(block.range.start, by), moved(block.range.end, by)),
            |_| false,
        ) && same_past(
            (&old.structure.skipped, &new.structure.skipped),
            past,
            |range| range.start,
            |range, by| (moved(range.start, by), moved(range.end, by)),
            |_| false,
        )
    }
}

/// Whether `old`'s entries starting in `within`, read by `key` shifted by `by`, are `new`'s
/// starting from `within.start + by` to `end`, less those `planned` names; both are sorted by
/// `start`.
fn same_past<T, K: PartialEq>(
    (old, new): (&[T], &[T]),
    (within, by, end): (Range<usize>, isize, usize),
    start: impl Fn(&T) -> ByteOffset,
    key: impl Fn(&T, isize) -> K,
    planned: impl Fn(&T) -> bool,
) -> bool {
    let to = within.start.saturating_add_signed(by);
    let old = &old[span(old, &within, |entry| start(entry).get())];
    let new = &new[span(new, &(to..end), |entry| start(entry).get())];
    old.iter().map(|entry| key(entry, by)).eq(new
        .iter()
        .filter(|entry| !planned(entry))
        .map(|entry| key(entry, 0)))
}

/// `at` moved by `by` bytes.
fn moved(at: ByteOffset, by: isize) -> ByteOffset {
    ByteOffset::new(at.get().saturating_add_signed(by))
}
