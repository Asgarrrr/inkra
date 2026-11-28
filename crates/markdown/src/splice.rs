//! A text with its hunks applied to one copy, and where an old offset lands in that copy.

use std::borrow::Borrow;

use inkra_text::Hunk;

/// `text` with `hunks`, in order and disjoint, applied; with room for one more byte, the `\n` a
/// caller may add before it parses the copy.
pub(crate) fn spliced<H: Borrow<Hunk>>(text: &str, hunks: &[H]) -> String {
    let written: usize = hunks.iter().map(|hunk| hunk.borrow().text.len()).sum();
    let mut copy = String::with_capacity(text.len() + written + 1);
    let mut copied = 0;
    for hunk in hunks.iter().map(Borrow::borrow) {
        copy.push_str(&text[copied..hunk.range.start.get()]);
        copy.push_str(&hunk.text);
        copied = hunk.range.end.get();
    }
    copy.push_str(&text[copied..]);
    copy
}

/// The map: an old offset lands past the growth of every hunk that ends at or before it, so after
/// an insertion at it. Asked in ascending order.
pub(crate) struct Map<'a, H> {
    hunks: &'a [H],
    passed: usize,
    growth: isize,
}

impl<'a, H: Borrow<Hunk>> Map<'a, H> {
    pub(crate) fn new(hunks: &'a [H]) -> Self {
        Self {
            hunks,
            passed: 0,
            growth: 0,
        }
    }

    pub(crate) fn at(&mut self, at: usize) -> usize {
        while let Some(hunk) = self
            .hunks
            .get(self.passed)
            .map(Borrow::borrow)
            .filter(|hunk| hunk.range.end.get() <= at)
        {
            self.growth += hunk.growth();
            self.passed += 1;
        }
        at.saturating_add_signed(self.growth)
    }
}
