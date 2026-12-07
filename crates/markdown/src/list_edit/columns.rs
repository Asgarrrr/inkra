//! Indents, counted past a line's quote part, where pulldown-cmark counts an item's indent from
//! (list editing spec, D4, D9, D10 the narrowing).

use inkra_text::ByteOffset;

use super::{Doc, Line};
use crate::items::columns::{Indent, Written};
use crate::items::kind::Kind;

impl Doc<'_> {
    /// The indent of `at`, a byte past its line's quote part.
    pub(super) fn indent(self, at: usize) -> Indent {
        self.markdown.indent(self.text, ByteOffset::new(at))
    }

    /// The indent of item `at`'s marker.
    pub(super) fn marker_indent(self, at: usize) -> Indent {
        self.indent(self.markdown.structure.items[at].marker.get())
    }

    /// The indent where item `at`'s content starts. pulldown-cmark holds a line in an item by the
    /// item's indent past its parent's content, so two lines nest alike when their indents do,
    /// whatever their quote parts.
    pub(super) fn content_indent(self, at: usize) -> Indent {
        self.markdown
            .content_indent(self.text, self.markdown.structure.items[at].marker)
    }
}

impl Line<'_> {
    /// The indent of `at`, a byte on it past its quote part.
    pub(super) fn indent(&self, at: usize) -> Indent {
        assert!(
            (self.range.start..=self.range.end).contains(&at),
            "{at} lies off its line"
        );
        self.doc.indent(at)
    }

    /// Its bytes through its last `>`, to write it anew from there.
    pub(super) fn reopened(&self) -> Written {
        Written::reopened(self.gutter, self.doc.text)
    }

    /// Where the content of `marker`, with `blanks` after it, starts once this line is written
    /// anew from its last `>` with the marker at `target`.
    pub(super) fn content_at(&self, target: Indent, marker: (Kind, u64), blanks: &str) -> Indent {
        Indent::of_marker(self.gutter, self.doc.text, target, marker, blanks)
    }
}
