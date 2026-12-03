//! Columns counted past a line's quote part, where pulldown-cmark counts an item's indent from
//! (list editing spec, D4, D10 the narrowing).

use inkra_text::ByteOffset;

use super::Doc;
use crate::Gutter;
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
        let line = ByteOffset::new(line_start(self.text, marker));
        self.markdown
            .gutter_on(line)
            .map_or(0, Gutter::quote_column)
    }
}
