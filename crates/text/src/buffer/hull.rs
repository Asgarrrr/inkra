use std::collections::VecDeque;

use super::Splice;

#[cfg(test)]
thread_local! {
    static COMPARED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static COPIED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Bytes handed to `Hull::changes_nothing`'s comparison so far on this thread.
#[cfg(test)]
pub(super) fn compared_count() -> usize {
    COMPARED.with(std::cell::Cell::get)
}

/// Bytes copied into a hull's old text so far on this thread.
#[cfg(test)]
pub(super) fn copied_count() -> usize {
    COPIED.with(std::cell::Cell::get)
}

/// Edits composed into one splice, with the text that splice replaced. Every method takes
/// `first`, the removed text of the hull's first edit, which the edit owns.
pub(super) struct Hull {
    splice: Splice,
    /// The text the splice replaced, once an edit reached outside it: bytes no earlier edit
    /// touched, so old text too. `None` while that text is `first`.
    grown: Option<VecDeque<u8>>,
}

impl Hull {
    pub(super) fn new(splice: Splice) -> Self {
        Self {
            splice,
            grown: None,
        }
    }

    /// Folds `next`, which replaced `removed` in the text this hull led to; `text` is the text after it.
    pub(super) fn then(&mut self, first: &[u8], next: Splice, removed: &[u8], text: &str) {
        let hull = self.splice.then(next);
        let text = text.as_bytes();
        let (start, end) = (
            self.splice.at.get(),
            (self.splice.at + self.splice.inserted_len).get(),
        );
        let (at, past) = (next.at.get(), (next.at + next.removed_len).get());
        if at < start {
            let front = &removed[..start.min(past) - at];
            // A gap before the hull sits after `next`, so `text` holds it shifted.
            let gap: &[u8] = if past < start {
                &text[at + next.inserted_len..start - next.removed_len + next.inserted_len]
            } else {
                &[]
            };
            let before = self.grown(first);
            before.extend(front.iter().chain(gap));
            before.rotate_right(front.len() + gap.len());
            #[cfg(test)]
            COPIED.set(COPIED.get() + front.len() + gap.len());
        }
        if past > end {
            let gap: &[u8] = if at > end { &text[end..at] } else { &[] };
            let back = &removed[end.max(at) - at..];
            self.grown(first).extend(gap.iter().chain(back));
            #[cfg(test)]
            COPIED.set(COPIED.get() + gap.len() + back.len());
        }
        self.splice = hull;
        debug_assert_eq!(
            self.before(first).0.len() + self.before(first).1.len(),
            hull.removed_len,
            "the old text and the hull disagree"
        );
    }

    /// Folds `next`, made on the text this hull led to; `next_first` is its first edit's removed
    /// text and `text` the text after it.
    pub(super) fn merge(&mut self, first: &[u8], mut next: Self, next_first: &[u8], text: &str) {
        let removed: &[u8] = match &mut next.grown {
            Some(grown) => grown.make_contiguous(),
            None => next_first,
        };
        self.then(first, next.splice, removed, text);
    }

    /// Whether the text under the hull, in `text`, is the text the hull replaced.
    pub(super) fn changes_nothing(&self, first: &[u8], text: &str) -> bool {
        let Splice {
            at,
            removed_len,
            inserted_len,
        } = self.splice;
        if removed_len != inserted_len {
            return false;
        }
        #[cfg(test)]
        COMPARED.set(COMPARED.get() + inserted_len);
        let now = &text.as_bytes()[at.get()..(at + inserted_len).get()];
        let (head, tail) = self.before(first);
        now[..head.len()] == *head && now[head.len()..] == *tail
    }

    fn before<'a>(&'a self, first: &'a [u8]) -> (&'a [u8], &'a [u8]) {
        match &self.grown {
            Some(grown) => grown.as_slices(),
            None => (first, &[]),
        }
    }

    fn grown(&mut self, first: &[u8]) -> &mut VecDeque<u8> {
        self.grown.get_or_insert_with(|| {
            #[cfg(test)]
            COPIED.set(COPIED.get() + first.len());
            first.to_vec().into()
        })
    }
}
