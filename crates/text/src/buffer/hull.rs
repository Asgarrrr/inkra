use std::collections::VecDeque;

use crate::offset::ByteOffset;

use super::Splice;

#[cfg(test)]
thread_local! {
    static COMPARED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Bytes handed to `Hull::changes_nothing`'s comparison so far on this thread.
#[cfg(test)]
pub(super) fn compared_count() -> usize {
    COMPARED.with(std::cell::Cell::get)
}

/// Edits composed into one splice, with the text that splice replaced.
pub(super) struct Hull {
    at: ByteOffset,
    inserted_len: usize,
    /// The text under the hull before its first edit: bytes a later edit reaches outside the hull
    /// were untouched by the earlier ones, so they are old text too.
    before: VecDeque<u8>,
}

impl Hull {
    /// `splice`, which replaced `removed`.
    #[inline]
    pub(super) fn new(splice: Splice, removed: &[u8]) -> Self {
        Self {
            at: splice.at,
            inserted_len: splice.inserted_len,
            before: removed.to_vec().into(),
        }
    }

    #[inline]
    pub(super) fn splice(&self) -> Splice {
        Splice {
            at: self.at,
            removed_len: self.before.len(),
            inserted_len: self.inserted_len,
        }
    }

    /// Folds `next`, which replaced `removed` in the text this hull led to; `text` is the text after it.
    #[inline]
    pub(super) fn then(&mut self, next: Splice, removed: &[u8], text: &str) {
        let hull = self.splice().then(next);
        let text = text.as_bytes();
        let (start, end) = (self.at.get(), (self.at + self.inserted_len).get());
        let (at, past) = (next.at.get(), (next.at + next.removed_len).get());
        if at < start {
            let front = &removed[..start.min(past) - at];
            // A gap before the hull sits after `next`, so `text` holds it shifted.
            let gap: &[u8] = if past < start {
                &text[at + next.inserted_len..start - next.removed_len + next.inserted_len]
            } else {
                &[]
            };
            self.before.extend(front.iter().chain(gap));
            self.before.rotate_right(front.len() + gap.len());
        }
        if past > end {
            let gap: &[u8] = if at > end { &text[end..at] } else { &[] };
            self.before.extend(gap);
            self.before.extend(&removed[end.max(at) - at..]);
        }
        debug_assert_eq!(
            self.before.len(),
            hull.removed_len,
            "the old text and the hull disagree"
        );
        (self.at, self.inserted_len) = (hull.at, hull.inserted_len);
    }

    /// Folds `next`, made on the text this hull led to; `text` is the text after it.
    #[inline]
    pub(super) fn merge(&mut self, mut next: Self, text: &str) {
        let splice = next.splice();
        self.then(splice, next.before.make_contiguous(), text);
    }

    /// Whether the text under the hull, in `text`, is the text the hull replaced.
    #[inline]
    pub(super) fn changes_nothing(&self, text: &str) -> bool {
        if self.before.len() != self.inserted_len {
            return false;
        }
        #[cfg(test)]
        COMPARED.set(COMPARED.get() + self.inserted_len);
        let now = &text.as_bytes()[self.at.get()..(self.at + self.inserted_len).get()];
        let (head, tail) = self.before.as_slices();
        now[..head.len()] == *head && now[head.len()..] == *tail
    }
}
