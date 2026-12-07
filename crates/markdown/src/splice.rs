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
/// an insertion at it. `at` is asked in ascending order, through a cursor; the rest read no cursor
/// and are asked in any.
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

    /// The first hunk that ends past `at`: the one that replaces it, or else the next after it.
    pub(crate) fn ahead(&self, at: usize) -> Option<&'a Hunk> {
        let next = self
            .hunks
            .partition_point(|hunk| hunk.borrow().range.end.get() <= at);
        self.hunks.get(next).map(Borrow::borrow)
    }

    /// Whether a hunk replaces the byte at `at`, which the map then cannot place.
    pub(crate) fn replaces(&self, at: usize) -> bool {
        self.ahead(at)
            .is_some_and(|hunk| hunk.range.start.get() <= at)
    }

    /// The old offset that lands at the result offset `at`; `None` when a hunk writes it.
    pub(crate) fn back(&self, at: usize) -> Option<usize> {
        let mut growth = 0isize;
        for hunk in self.hunks.iter().map(Borrow::borrow) {
            let start = hunk.range.start.get().saturating_add_signed(growth);
            if at < start {
                break;
            }
            if at < start + hunk.text.len() {
                return None;
            }
            growth += hunk.growth();
        }
        Some(at.saturating_add_signed(-growth))
    }

    /// `back` of each result offset of `ascending`, in one pass over the hunks.
    pub(crate) fn backs(
        &self,
        ascending: impl IntoIterator<Item = usize>,
    ) -> impl Iterator<Item = Option<usize>> {
        let (mut passed, mut growth) = (0, 0isize);
        ascending.into_iter().map(move |at| {
            while let Some(hunk) = self.hunks.get(passed).map(Borrow::borrow) {
                let start = hunk.range.start.get().saturating_add_signed(growth);
                if at < start {
                    break;
                }
                if at < start + hunk.text.len() {
                    return None;
                }
                growth += hunk.growth();
                passed += 1;
            }
            Some(at.saturating_add_signed(-growth))
        })
    }

    /// Where the text of the hunk at `index` starts in the result.
    pub(crate) fn written_at(&self, index: usize) -> usize {
        let hunks = self.hunks.iter().map(Borrow::borrow);
        let before: isize = hunks.take(index).map(Hunk::growth).sum();
        self.hunks[index]
            .borrow()
            .range
            .start
            .get()
            .saturating_add_signed(before)
    }
}

#[cfg(test)]
mod tests;
