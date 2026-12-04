use std::collections::VecDeque;

use super::Splice;
use super::history::Edit;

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

/// Bytes `Hull::grown` and `Hull::then` copied into a hull's owned old text so far on this
/// thread. A copy made anywhere else, such as a `to_vec` in `merge`, is not counted.
#[cfg(test)]
pub(super) fn copied_count() -> usize {
    COPIED.with(std::cell::Cell::get)
}

/// A step's edits, composed into one splice, with the text that splice replaced.
pub(super) struct Hull {
    /// Never empty: a hull starts at its first edit.
    edits: Vec<Edit>,
    splice: Splice,
    /// The text the splice replaced, once an edit reached outside it: bytes no earlier edit
    /// touched, so old text too. `None` while that text is the first edit's removed text.
    grown: Option<VecDeque<u8>>,
}

impl Hull {
    pub(super) fn new(edit: Edit) -> Self {
        Self {
            splice: edit.splice(),
            edits: vec![edit],
            grown: None,
        }
    }

    pub(super) fn edits(&self) -> &[Edit] {
        &self.edits
    }

    pub(super) fn into_edits(self) -> Vec<Edit> {
        self.edits
    }

    /// Folds `edit`, made on the text this hull led to; `text` is the text after it.
    pub(super) fn push(&mut self, edit: Edit, text: &str) {
        self.then(edit.splice(), edit.removed.as_bytes(), text);
        self.edits.push(edit);
    }

    /// Folds `next`, made on the text this hull led to; `text` is the text after it.
    pub(super) fn merge(&mut self, mut next: Self, text: &str) {
        if let Some(grown) = &mut next.grown {
            grown.make_contiguous();
        }
        let (removed, tail) = next.before();
        debug_assert!(tail.is_empty(), "a contiguous deque has no tail");
        self.then(next.splice, removed, text);
        self.edits.extend(next.edits);
    }

    /// Folds `next`, which replaced `removed` in the text this hull led to; `text` is the text after it.
    fn then(&mut self, next: Splice, removed: &[u8], text: &str) {
        let splice = self.splice.then(next);
        let text = text.as_bytes();
        let (start, end) = (
            self.splice.at.get(),
            (self.splice.at + self.splice.inserted_len).get(),
        );
        let (at, past) = (next.at.get(), (next.at + next.removed_len).get());
        if at < start {
            let front = &removed[..start.min(past) - at];
            // A gap before the splice sits after `next`, so `text` holds it shifted.
            let gap = &text[at + next.inserted_len..][..start.saturating_sub(past)];
            let before = self.grown();
            before.extend(front.iter().chain(gap));
            before.rotate_right(front.len() + gap.len());
            #[cfg(test)]
            COPIED.set(COPIED.get() + front.len() + gap.len());
        }
        if past > end {
            // `end` can lie past the text `next` shortened; `at` never does.
            let gap = &text[end.min(at)..at];
            let back = &removed[end.max(at) - at..];
            self.grown().extend(gap.iter().chain(back));
            #[cfg(test)]
            COPIED.set(COPIED.get() + gap.len() + back.len());
        }
        self.splice = splice;
        debug_assert_eq!(
            self.before().0.len() + self.before().1.len(),
            splice.removed_len,
            "the old text and the splice disagree"
        );
    }

    /// Whether the text the splice inserted, as `text` holds it, is the text the splice replaced.
    pub(super) fn changes_nothing(&self, text: &str) -> bool {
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
        let (head, tail) = self.before();
        now[..head.len()] == *head && now[head.len()..] == *tail
    }

    fn before(&self) -> (&[u8], &[u8]) {
        match &self.grown {
            Some(grown) => grown.as_slices(),
            None => (self.edits[0].removed.as_bytes(), &[]),
        }
    }

    fn grown(&mut self) -> &mut VecDeque<u8> {
        let Self { edits, grown, .. } = self;
        grown.get_or_insert_with(|| {
            let first = edits[0].removed.as_bytes();
            #[cfg(test)]
            COPIED.set(COPIED.get() + first.len());
            first.to_vec().into()
        })
    }
}
