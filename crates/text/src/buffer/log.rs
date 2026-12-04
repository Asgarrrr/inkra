use std::collections::VecDeque;

use crate::anchor::{Bias, transform};
use crate::offset::ByteOffset;

/// How many splices a buffer keeps: a mark further behind gets `None` from `edits_since`.
const CAPACITY: usize = 256;

/// Where a buffer's splice history stands: every splice moves it forward, undo and redo included.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EditMark(u64);

/// One text mutation: `removed_len` bytes at `at` replaced by `inserted_len` bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Splice {
    pub at: ByteOffset,
    pub removed_len: usize,
    pub inserted_len: usize,
}

impl Splice {
    /// Where `offset`, in the text before the splice, lands after it; `bias` picks an end of the
    /// inserted bytes for an offset at `at` or inside the removed ones.
    #[must_use]
    pub fn map(self, offset: ByteOffset, bias: Bias) -> ByteOffset {
        transform(offset, bias, self.at, self.removed_len, self.inserted_len)
    }

    /// `splices`, oldest first, as one from the text before the first to the text after the last;
    /// `None` for none.
    #[must_use]
    pub fn compose(splices: impl IntoIterator<Item = Self>) -> Option<Self> {
        splices.into_iter().reduce(Self::then)
    }

    /// This splice, then `next` on the text after it, as one splice.
    #[must_use]
    pub(crate) fn then(self, next: Self) -> Self {
        let start = self.at.min(next.at);
        let end = (self.at + self.inserted_len).max(next.at + next.removed_len) - next.removed_len
            + next.inserted_len;
        // The text grew by both splices' growth, so the composed splice spanned that much less before.
        let inserted_len = end - start;
        Self {
            at: start,
            inserted_len,
            removed_len: inserted_len + self.removed_len + next.removed_len
                - self.inserted_len
                - next.inserted_len,
        }
    }
}

#[derive(Default)]
pub(super) struct SpliceLog {
    mark: EditMark,
    /// The last `CAPACITY` splices, oldest first.
    splices: VecDeque<Splice>,
}

impl SpliceLog {
    pub(super) fn push(&mut self, splice: Splice) {
        if self.splices.len() == CAPACITY {
            self.splices.pop_front();
        }
        self.splices.push_back(splice);
        self.mark.0 += 1;
    }

    pub(super) fn mark(&self) -> EditMark {
        self.mark
    }

    pub(super) fn since(&self, mark: EditMark) -> Option<impl Iterator<Item = Splice> + '_> {
        assert!(mark <= self.mark, "{mark:?} is past {:?}", self.mark);
        let behind = usize::try_from(self.mark.0 - mark.0).ok()?;
        let first = self.splices.len().checked_sub(behind)?;
        Some(self.splices.range(first..).copied())
    }
}
