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
        let after = line_end(self.old.text, last.range.end.get()) + 1;
        // A split leaf ends below the last hunk's line; condition 3 reads it (J1 amendment 3).
        let split = lines::leaf_at(&old.structure.leaves, after)
            .filter(|leaf| leaf.range.start.get() < after);
        let from = split.map_or(after, |leaf| {
            line_end(self.old.text, leaf.range.end.get()) + 1
        });
        let by: isize = self.hunks.iter().map(Hunk::growth).sum();
        let ends = (self.window.old.end, self.window.new.end);
        let (old_quotes, new_quotes) = (&old.structure.quotes, &new.structure.quotes);
        let new_quotes: Vec<ByteOffset> = new_quotes
            .iter()
            .filter(|quote| !self.plan.opened.contains(quote))
            .copied()
            .collect();
        let past = |from| (from..ends.0, by, ends.1);
        same_past(
            &old.structure.items,
            &new.structure.items,
            past(from),
            |item| item.marker,
            |item, by| (moved(item.marker, by), moved(item.end, by)),
        ) && same_past(
            old_quotes,
            &new_quotes,
            past(from),
            |&quote| quote,
            |&quote, by| moved(quote, by),
        ) && same_past(
            &old.structure.leaves,
            &new.structure.leaves,
            past(from),
            |leaf| leaf.range.start,
            |leaf, by| {
                (
                    moved(leaf.range.start, by),
                    moved(leaf.range.end, by),
                    leaf.kind,
                )
            },
        ) && same_past(
            &old.code_blocks,
            &new.code_blocks,
            past(from),
            |block| block.range.start,
            |block, by| (moved(block.range.start, by), moved(block.range.end, by)),
        ) && same_past(
            &old.structure.skipped,
            &new.structure.skipped,
            past(from),
            |range| range.start,
            |range, by| (moved(range.start, by), moved(range.end, by)),
        )
    }
}

/// Whether `old`'s entries starting in `within`, read by `key` shifted by `by`, are `new`'s
/// starting from `within.start + by` to `end`; both are sorted by `start`.
fn same_past<T, K: PartialEq>(
    old: &[T],
    new: &[T],
    (within, by, end): (Range<usize>, isize, usize),
    start: impl Fn(&T) -> ByteOffset,
    key: impl Fn(&T, isize) -> K,
) -> bool {
    let to = within.start.saturating_add_signed(by);
    let old = &old[span(old, &within, |entry| start(entry).get())];
    let new = &new[span(new, &(to..end), |entry| start(entry).get())];
    old.len() == new.len()
        && old
            .iter()
            .zip(new)
            .all(|(old, new)| key(old, by) == key(new, 0))
}

/// `at` moved by `by` bytes.
fn moved(at: ByteOffset, by: isize) -> ByteOffset {
    ByteOffset::new(at.get().saturating_add_signed(by))
}
