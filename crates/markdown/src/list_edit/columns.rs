//! Columns counted past a line's quote part, where pulldown-cmark counts an item's indent from
//! (list editing spec, D4, D10 the narrowing).

use std::ops::Range;

use super::{Doc, is_blank};
use crate::items::column_after;
use crate::spans::line_start;

impl Doc<'_> {
    /// The column of item `at`'s marker past its marker line's quote part.
    pub(super) fn marker_indent(self, at: usize) -> usize {
        self.marker_column(at) - self.quote_column(at)
    }

    /// The column where item `at`'s content starts past its marker line's quote part.
    /// pulldown-cmark holds a line in an item by the item's indent past its parent's content, so
    /// two lines nest alike when their columns past their quote parts do, whatever those parts.
    pub(super) fn content_indent(self, at: usize) -> usize {
        self.content_column(at) - self.quote_column(at)
    }

    /// The column where item `at`'s marker line's quote part ends.
    pub(super) fn quote_column(self, at: usize) -> usize {
        let marker = self.markdown.structure.items[at].marker.get();
        quote_part_end(self.text.as_bytes(), line_start(self.text, marker)..marker)
    }
}

/// The column where pulldown-cmark's scan of the quote markers in `prefix`, a line's start to a
/// byte past its quote part, ends. Each `>` takes one column of the blank past it, a tab's
/// included. A continued quote's three columns before its `>` can end inside a tab: the `>` still
/// matches, and the rest of that tab stands for the column it takes.
pub(super) fn quote_part_end(bytes: &[u8], prefix: Range<usize>) -> usize {
    quote_scan(bytes, prefix).0
}

/// `quote_part_end`, and whether its last `>` takes the column of a blank right past it, which one
/// inside a tab does not.
pub(super) fn quote_scan(bytes: &[u8], prefix: Range<usize>) -> (usize, bool) {
    let quotes = bytes[prefix.clone()].iter().enumerate();
    let quotes = quotes.filter_map(|(at, &byte)| (byte == b'>').then_some(prefix.start + at));
    let start = (0, false, 0, prefix.start);
    let (end, takes, ..) = quotes.fold(start, |(end, _, column, from), quote| {
        let column = column_after(column, &bytes[from..quote]);
        if let Some(left @ 1..) = (column - end).checked_sub(3) {
            (column + 2 - left, false, column, quote)
        } else {
            let blank = usize::from(is_blank(bytes[quote + 1]));
            (column + 1 + blank, true, column, quote)
        }
    });
    (end, takes)
}
