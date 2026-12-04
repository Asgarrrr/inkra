use std::ops::{Deref, Range};
use std::time::{Duration, Instant};

use crate::offset::ByteOffset;

use super::{Buffer, Splice};

pub const GROUP_INTERVAL: Duration = Duration::from_millis(300);

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Edit {
    /// Minted once in the buffer's life, even for an edit whose step drops; `Buffer::version` is
    /// the id of the newest step's last edit.
    /// Lives on the edit, not the `Transaction`: `record` merges by extending the open step's edits in place.
    id: Version,
    at: ByteOffset,
    pub(super) removed: String,
    pub(super) inserted: String,
}

impl Edit {
    fn inverted(&self) -> Self {
        Self {
            id: self.id,
            at: self.at,
            removed: self.inserted.clone(),
            inserted: self.removed.clone(),
        }
    }

    fn range_after(&self) -> Range<ByteOffset> {
        self.at..self.at + self.inserted.len()
    }

    fn splice(&self) -> Splice {
        Splice {
            at: self.at,
            removed_len: self.removed.len(),
            inserted_len: self.inserted.len(),
        }
    }
}

/// Bytes some edits removed and inserted, summed: while the two differ, the edits changed the text.
#[derive(Debug, Clone, Copy, Default)]
struct Sizes {
    removed: usize,
    inserted: usize,
}

impl Sizes {
    fn of(edits: &[Edit]) -> Self {
        edits.iter().fold(Self::default(), |sizes, edit| Self {
            removed: sizes.removed + edit.removed.len(),
            inserted: sizes.inserted + edit.inserted.len(),
        })
    }

    fn plus(self, other: Self) -> Self {
        Self {
            removed: self.removed + other.removed,
            inserted: self.inserted + other.inserted,
        }
    }
}

/// Whether `edits`, which left the text as `text`, found it as it is: O(1) unless they removed as
/// many bytes as they inserted, then a replay over the bytes they touched.
fn changes_nothing(text: &str, edits: &[Edit], sizes: Sizes) -> bool {
    if sizes.removed != sizes.inserted {
        return false;
    }
    let Some(hull) = Splice::compose(edits.iter().map(Edit::splice)) else {
        return true;
    };
    let after = &text[hull.at.get()..(hull.at + hull.inserted_len).get()];
    let mut before = after.to_owned();
    for edit in edits.iter().rev() {
        let at = edit.at - hull.at;
        before.replace_range(at..at + edit.inserted.len(), &edit.removed);
    }
    before == after
}

#[derive(Debug)]
pub(super) struct Transaction {
    pub(super) edits: Vec<Edit>,
}

/// The newest step while it may still grow; the only holder of a merge stamp.
pub(super) struct Open {
    step: Transaction,
    last_edit_at: Instant,
    sizes: Sizes,
}

/// An edit stamp: two equal versions mean the same text, and no version orders another.
///
/// ```compile_fail
/// let buffer = inkra_text::Buffer::new("ab");
/// let (before, after) = (buffer.version(), buffer.version());
/// let _ = before < after;
/// ```
///
/// ```
/// let buffer = inkra_text::Buffer::new("ab");
/// let (before, after) = (buffer.version(), buffer.version());
/// let _ = before == after;
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Version(u64);

impl Buffer {
    #[must_use]
    pub fn version(&self) -> Version {
        self.open
            .as_ref()
            .map(|open| &open.step)
            .or(self.undo_stack.last())
            .and_then(|transaction| transaction.edits.last())
            .map_or(Version::default(), |edit| edit.id)
    }

    /// The only way to edit: the closure's `Txn` edits and reads, and can neither undo, redo,
    /// nor open another transaction.
    ///
    /// ```
    /// use inkra_text::ByteOffset;
    /// let mut buffer = inkra_text::Buffer::new("ab");
    /// let before = buffer.version();
    /// buffer.transact(|txn| txn.text().len());
    /// assert_eq!(buffer.version(), before);
    /// buffer.transact(|txn| {
    ///     txn.insert(ByteOffset::new(2), "c");
    ///     assert_eq!(txn.text(), "abc");
    /// });
    /// ```
    ///
    /// ```compile_fail
    /// use inkra_text::ByteOffset;
    /// let mut buffer = inkra_text::Buffer::new("ab");
    /// buffer.insert(ByteOffset::new(2), "c");
    /// ```
    ///
    /// ```compile_fail
    /// let mut buffer = inkra_text::Buffer::new("ab");
    /// buffer.transact(|txn| txn.undo());
    /// ```
    ///
    /// ```compile_fail
    /// let mut buffer = inkra_text::Buffer::new("ab");
    /// buffer.transact(|txn| txn.redo());
    /// ```
    ///
    /// ```compile_fail
    /// let mut buffer = inkra_text::Buffer::new("ab");
    /// buffer.transact(|txn| txn.transact(|_| {}));
    /// ```
    pub fn transact<R>(&mut self, f: impl FnOnce(&mut Txn<'_>) -> R) -> R {
        self.transact_inner(None, f)
    }

    pub fn transact_at<R>(&mut self, now: Instant, f: impl FnOnce(&mut Txn<'_>) -> R) -> R {
        self.transact_inner(Some(now), f)
    }

    /// Closes the open step: the next edit starts a new one.
    pub fn finalize_transaction(&mut self) {
        if let Some(open) = self.open.take() {
            self.undo_stack.push(open.step);
        }
    }

    fn transact_inner<R>(&mut self, now: Option<Instant>, f: impl FnOnce(&mut Txn<'_>) -> R) -> R {
        let mut txn = Txn {
            buffer: self,
            edits: Vec::new(),
        };
        let result = f(&mut txn);
        let edits = txn.edits;
        self.record(now, edits);
        result
    }

    /// A step exists only while it changes the text: a transaction that changes nothing records
    /// nothing, and an open step that comes back to its text drops, its version with it.
    fn record(&mut self, now: Option<Instant>, edits: Vec<Edit>) {
        let sizes = Sizes::of(&edits);
        if changes_nothing(&self.text, &edits, sizes) {
            return;
        }
        self.redo_stack.clear();

        if let (Some(now), Some(open)) = (now, self.open.as_mut())
            && now.saturating_duration_since(open.last_edit_at) < GROUP_INTERVAL
        {
            open.step.edits.extend(edits);
            open.last_edit_at = now;
            open.sizes = open.sizes.plus(sizes);
            if changes_nothing(&self.text, &open.step.edits, open.sizes) {
                self.open = None;
            }
            return;
        }

        self.finalize_transaction();
        let step = Transaction { edits };
        match now {
            Some(last_edit_at) => {
                self.open = Some(Open {
                    step,
                    last_edit_at,
                    sizes,
                });
            }
            None => self.undo_stack.push(step),
        }
    }

    /// The one editing primitive: `None` when the edit changes nothing.
    fn edit(&mut self, range: Range<ByteOffset>, text: &str) -> Option<Edit> {
        debug_assert!(
            range.start <= range.end,
            "replace range start {} must not exceed end {}",
            range.start,
            range.end
        );
        debug_assert!(
            self.text.is_char_boundary(range.start.get())
                && self.text.is_char_boundary(range.end.get()),
            "replace range {}..{} must fall on char boundaries",
            range.start,
            range.end
        );

        let removed = self.slice(range.clone()).to_string();
        if removed.is_empty() && text.is_empty() {
            return None;
        }

        self.splice(range.start, &removed, text);
        let id = Version(self.next_edit_id);
        self.next_edit_id += 1;
        Some(Edit {
            id,
            at: range.start,
            removed,
            inserted: text.to_string(),
        })
    }

    pub fn undo(&mut self) -> Option<Range<ByteOffset>> {
        let transaction = self
            .open
            .take()
            .map(|open| open.step)
            .or_else(|| self.undo_stack.pop())?;
        let mut affected = None;
        for edit in transaction.edits.iter().rev() {
            affected = Some(self.apply(&edit.inverted()));
        }
        self.redo_stack.push(transaction);
        affected
    }

    pub fn redo(&mut self) -> Option<Range<ByteOffset>> {
        let transaction = self.redo_stack.pop()?;
        // Every edit clears the redo stack and only an edit opens a step.
        debug_assert!(self.open.is_none(), "a step is open beside a redo");
        let mut affected = None;
        for edit in &transaction.edits {
            affected = Some(self.apply(edit));
        }
        self.undo_stack.push(transaction);
        affected
    }

    /// Assumes `edit` was captured from this exact text state; only the *last* call's range stays valid.
    fn apply(&mut self, edit: &Edit) -> Range<ByteOffset> {
        self.splice(edit.at, &edit.removed, &edit.inserted);
        edit.range_after()
    }
}

/// One open transaction's edits; derefs to the buffer for reads, and holds the only edit methods.
pub struct Txn<'a> {
    buffer: &'a mut Buffer,
    edits: Vec<Edit>,
}

impl Deref for Txn<'_> {
    type Target = Buffer;

    fn deref(&self) -> &Buffer {
        self.buffer
    }
}

impl Txn<'_> {
    /// # Panics
    /// If `range` is out of bounds or a bound splits a char; in debug builds, also if it is inverted.
    pub fn replace(&mut self, range: Range<ByteOffset>, text: &str) {
        self.edits.extend(self.buffer.edit(range, text));
    }

    /// # Panics
    /// See [`Txn::replace`].
    pub fn insert(&mut self, at: ByteOffset, text: &str) {
        self.replace(at..at, text);
    }

    /// # Panics
    /// See [`Txn::replace`].
    pub fn delete(&mut self, range: Range<ByteOffset>) {
        self.replace(range, "");
    }
}
