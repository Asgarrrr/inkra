use std::ops::Range;
use std::rc::Rc;
use std::time::Instant;

use inkra_text::{Bias, Buffer, ByteOffset, Diff, Utf16Offset};

use crate::selection::{Goal, Selection};
use snapped::Snapped;

pub use clipboard::Copied;

mod clipboard;
mod snapped;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogicalMovement {
    Left,
    Right,
    LineStart,
    LineEnd,
    DocStart,
    DocEnd,
}

#[derive(Debug, Clone, Copy)]
enum Direction {
    Backward,
    Forward,
}

/// With no snap set, a caret may rest at every offset.
#[derive(Clone)]
pub struct EditorState {
    selection: Snapped,
    marked_range: Option<Range<ByteOffset>>,
}

impl EditorState {
    #[must_use]
    pub fn new(selection: Selection) -> Self {
        Self {
            selection: Snapped::new(selection),
            marked_range: None,
        }
    }

    #[must_use]
    pub fn selection(&self) -> &Selection {
        self.selection.get()
    }

    #[must_use]
    pub fn cursor(&self) -> ByteOffset {
        self.selection().head()
    }

    /// Where a caret may rest in `buffer` as it stands: `snap` moves an offset inside a run that
    /// forbids it to the edge its bias picks. Every write of the selection obeys it until the text
    /// changes, and the selection obeys it at once.
    pub fn set_snap(
        &mut self,
        buffer: &Buffer,
        snap: impl Fn(ByteOffset, Bias) -> ByteOffset + 'static,
    ) {
        self.selection.set_snap(buffer, Rc::new(snap));
    }

    /// Another selection on the same text, as a restored view: the composition drops, the snap stays.
    pub fn reset(&mut self, buffer: &Buffer, selection: Selection) {
        self.marked_range = None;
        self.selection.select(buffer, selection);
    }

    #[must_use]
    pub fn marked_range(&self) -> Option<Range<ByteOffset>> {
        self.marked_range.clone()
    }

    /// Ends a composition, keeping its text: the one change that is not a text change.
    pub fn unmark(&mut self) {
        self.set_marked_range(None);
    }

    /// A composition starts only through `mark_and_replace_in_range`.
    fn set_marked_range(&mut self, range: Option<Range<ByteOffset>>) {
        self.marked_range = range;
    }

    /// Every grouped buffer mutation goes through here: one gesture is one undo step, and the composing region clears.
    pub fn edit(
        &mut self,
        buffer: &mut Buffer,
        now: Instant,
        range: Range<ByteOffset>,
        text: &str,
    ) {
        let start = range.start;
        buffer.transact_at(now, |buffer| buffer.replace(range, text));
        self.edited(buffer, start, text);
    }

    /// `edit` as one undo step that merges with the typing on neither side.
    fn edit_ungrouped(&mut self, buffer: &mut Buffer, range: Range<ByteOffset>, text: &str) {
        let start = range.start;
        buffer.transact(|buffer| buffer.replace(range, text));
        self.edited(buffer, start, text);
    }

    fn edited(&mut self, buffer: &Buffer, start: ByteOffset, text: &str) {
        // An edit moves the text under the caret, so a remembered column no longer describes it.
        self.selection
            .select(buffer, Selection::at(start + text.len()));
        self.marked_range = None;
    }

    pub fn insert(&mut self, buffer: &mut Buffer, now: Instant, text: &str) {
        let range = self.selection().range();
        self.edit(buffer, now, range, text);
    }

    fn target_range(
        &self,
        buffer: &Buffer,
        range_utf16: Option<&Range<Utf16Offset>>,
    ) -> Range<ByteOffset> {
        range_utf16
            .map(|range| buffer.from_utf16_range(range))
            .or_else(|| self.marked_range())
            .unwrap_or_else(|| self.selection().range())
    }

    pub fn replace_in_range(
        &mut self,
        buffer: &mut Buffer,
        now: Instant,
        range_utf16: Option<&Range<Utf16Offset>>,
        text: &str,
    ) {
        let range = self.target_range(buffer, range_utf16);
        self.edit(buffer, now, range, text);
    }

    pub fn mark_and_replace_in_range(
        &mut self,
        buffer: &mut Buffer,
        now: Instant,
        range_utf16: Option<&Range<Utf16Offset>>,
        text: &str,
        selected_utf16: Option<Range<usize>>,
    ) {
        let range = self.target_range(buffer, range_utf16);
        let inserted = range.start..range.start + text.len();
        self.edit(buffer, now, range, text);
        if let Some(selected) = selected_utf16 {
            let selected = Selection::new(buffer.from_utf16_within(&inserted, &selected), false);
            self.selection.select(buffer, selected);
        }
        self.set_marked_range((!inserted.is_empty()).then_some(inserted));
    }

    /// A step over a run where no caret may rest removes it whole.
    pub fn backspace(&mut self, buffer: &mut Buffer, now: Instant) {
        self.remove(buffer, now, Direction::Backward);
    }

    pub fn delete(&mut self, buffer: &mut Buffer, now: Instant) {
        self.remove(buffer, now, Direction::Forward);
    }

    fn remove(&mut self, buffer: &mut Buffer, now: Instant, direction: Direction) {
        let range = if self.selection().is_empty() {
            let (cursor, snapped) = (self.cursor(), &self.selection);
            match direction {
                Direction::Backward => {
                    snapped.snap(buffer, buffer.previous_grapheme(cursor), Bias::Left)..cursor
                }
                Direction::Forward => {
                    cursor..snapped.snap(buffer, buffer.next_grapheme(cursor), Bias::Right)
                }
            }
        } else {
            self.selection().range()
        };

        if !range.is_empty() {
            self.edit(buffer, now, range, "");
        }
    }

    /// Over a run where no caret may rest, a step left lands at the run's start, any other at its end.
    pub fn move_(&mut self, buffer: &Buffer, movement: LogicalMovement, extend: bool) {
        let collapsing = !extend && !self.selection().is_empty();
        let target = match movement {
            LogicalMovement::Left if collapsing => self.selection().start(),
            LogicalMovement::Right if collapsing => self.selection().end(),
            LogicalMovement::Left => buffer.previous_grapheme(self.cursor()),
            LogicalMovement::Right => buffer.next_grapheme(self.cursor()),
            // From the head, so Home after a shift-selection lands on the caret's line, not the anchor's.
            LogicalMovement::LineStart => self.line(buffer).start,
            LogicalMovement::LineEnd => self.line(buffer).end,
            LogicalMovement::DocStart => ByteOffset::new(0),
            LogicalMovement::DocEnd => buffer.len(),
        };
        let bias = match movement {
            LogicalMovement::Left => Bias::Left,
            _ => Bias::Right,
        };
        self.selection
            .place(buffer, target, bias, extend, Goal::None);
    }

    fn line(&self, buffer: &Buffer) -> Range<ByteOffset> {
        buffer.line_at(self.cursor())
    }

    /// Clears the goal column; a vertical move that must keep one uses `move_vertically` instead.
    /// Lands past a run where no caret may rest, as Home lands at a line's text.
    pub fn move_to(&mut self, buffer: &Buffer, offset: ByteOffset, extend: bool) {
        self.selection
            .place(buffer, offset, Bias::Right, extend, Goal::None);
    }

    pub fn move_vertically(
        &mut self,
        buffer: &Buffer,
        offset: ByteOffset,
        extend: bool,
        goal: Goal,
    ) {
        self.selection
            .place(buffer, offset, Bias::Right, extend, goal);
    }

    pub fn select_all(&mut self, buffer: &Buffer) {
        let all = Selection::new(ByteOffset::new(0)..buffer.len(), false);
        self.selection.select(buffer, all);
    }

    /// Not a repaint gate: the app notifies unconditionally regardless; the bool only tells callers apart.
    pub fn undo(&mut self, buffer: &mut Buffer) -> bool {
        let Some(range) = buffer.undo() else {
            return false;
        };
        self.settle_on(buffer, range.end);
        true
    }

    pub fn redo(&mut self, buffer: &mut Buffer) -> bool {
        let Some(range) = buffer.redo() else {
            return false;
        };
        self.settle_on(buffer, range.end);
        true
    }

    /// Applies `diff` as one undo step of its own and maps the selection through it; false, with
    /// nothing changed, when the buffer moved past `diff`'s base.
    pub fn apply_diff(&mut self, buffer: &mut Buffer, diff: &Diff) -> bool {
        let applied = buffer.apply_diff(diff);
        if applied {
            self.map_through(buffer, diff);
        }
        applied
    }

    /// Follows a change made outside the editor into `buffer`, with Zed's biases: a caret lands
    /// after a replacement, and a range never takes in text inserted at its edges.
    pub fn map_through(&mut self, buffer: &Buffer, diff: &Diff) {
        let selection = self.selection();
        let mapped = if selection.is_empty() {
            Selection::at(diff.map(selection.start(), Bias::Right))
        } else {
            Selection::settled(map_inward(diff, &selection.range()), selection.reversed())
        };
        self.selection.select(buffer, mapped);
        self.marked_range = self
            .marked_range
            .as_ref()
            .map(|marked| map_inward(diff, marked))
            .filter(|marked| !marked.is_empty());
    }

    /// Places the cursor on text that moved under it, and drops a composing region that no longer applies.
    fn settle_on(&mut self, buffer: &Buffer, offset: ByteOffset) {
        self.selection
            .select(buffer, Selection::at(buffer.clip(offset)));
        self.marked_range = None;
    }
}

/// Start `Right`, end `Left`: the range keeps its ends on their own text, and may cross.
fn map_inward(diff: &Diff, range: &Range<ByteOffset>) -> Range<ByteOffset> {
    diff.map(range.start, Bias::Right)..diff.map(range.end, Bias::Left)
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod map_tests;

#[cfg(test)]
mod apply_tests;

#[cfg(test)]
mod snap_tests;
