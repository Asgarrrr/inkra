//! An item's marker as `CommonMark` 5.2 reads it for its content start: the blanks after it, and
//! the column its content starts at.

use std::ops::Range;

use super::{column_after, marker_end};

/// An item's marker, as `CommonMark` 5.2 reads it for its content start.
pub(crate) struct Marker {
    /// Its end, past a number's delimiter.
    pub(crate) end: usize,
    /// The blanks after it that its content start reads, five at most.
    pub(crate) blanks: Range<usize>,
    pub(crate) content: Content,
    /// The column its content starts at, counted from the line's start.
    pub(in crate::items) content_column: usize,
}

/// What follows an item's marker on its line (`CommonMark` 5.2).
pub(crate) enum Content {
    /// No blank: the item is empty.
    Empty,
    /// One to four columns of blanks, its content past them.
    Blanks(Range<usize>),
    /// Five columns of blanks or more: its content past one column, then indented code.
    Indented,
}

impl Marker {
    /// The marker at `marker`, on the line starting at `line`, as the parse reads it: blanks alone
    /// to the line's end are no blanks before its content, which starts one past it.
    pub(crate) fn at(text: &str, line: usize, marker: usize) -> Self {
        let (end, run) = blank_run(text, marker);
        let alone = text
            .as_bytes()
            .get(end + run)
            .is_none_or(|&byte| byte == b'\n');
        Self::with_blanks(text, line, end, if alone { 0 } else { run.min(5) })
    }

    /// The marker at `marker` as it reads once text follows its blanks: where `⌘L` writes a box.
    pub(crate) fn typed(text: &str, line: usize, marker: usize) -> Self {
        let (end, run) = blank_run(text, marker);
        Self::with_blanks(text, line, end, run.min(5))
    }

    /// The marker ending at `end` whose content start reads the `len` blanks after it.
    fn with_blanks(text: &str, line: usize, end: usize, len: usize) -> Self {
        let bytes = text.as_bytes();
        let after = column_after(0, &bytes[line..end]);
        let blanks = &bytes[end..end + len];
        Self {
            end,
            blanks: end..end + len,
            content: Content::read(after, end, blanks),
            content_column: Content::column(after, blanks),
        }
    }
}

/// The end of the marker at `marker`, and the length of the blanks after it.
fn blank_run(text: &str, marker: usize) -> (usize, usize) {
    let end = marker_end(text, marker);
    let run = text.as_bytes()[end..]
        .iter()
        .take_while(|&&byte| matches!(byte, b' ' | b'\t'))
        .count();
    (end, run)
}

impl Content {
    /// The content after a marker ending at column `after`, `blanks` its first blanks at byte
    /// `at`.
    fn read(after: usize, at: usize, blanks: &[u8]) -> Self {
        match column_after(after, blanks) - after {
            0 => Self::Empty,
            1..=4 => Self::Blanks(at..at + blanks.len()),
            _ => Self::Indented,
        }
    }

    /// The column the content starts at after a marker ending at column `after`, `blanks` its
    /// first blanks: past one to four columns of them, else one column past the marker.
    pub(in crate::items) fn column(after: usize, blanks: &[u8]) -> usize {
        match column_after(after, blanks) - after {
            columns @ 1..=4 => after + columns,
            _ => after + 1,
        }
    }
}
