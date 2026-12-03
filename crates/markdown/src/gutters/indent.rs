//! Indents: columns counted past a line's quote part, read from a parsed line's gutter or from a
//! written line's own scan (list editing spec, Terms, D2, D9).

use std::ops::Sub;

use inkra_text::ByteOffset;

use super::{Gutter, QuoteEnd, gutter_at, scan_quotes};
use crate::Markdown;
use crate::items::{Content, Marker, column_after};
use crate::spans::line_start;

/// A column counted past its line's leading quote part: where pulldown-cmark counts a gutter
/// item's indent from, so two lines' indents compare. Past an inner `>`, it is not where that
/// inner quote's items count from; no command compares those (`unquoted`, D10).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Indent(usize);

/// A shift: two indents differ by a signed length (D4).
impl Sub for Indent {
    type Output = isize;

    fn sub(self, other: Self) -> isize {
        self.0.cast_signed() - other.0.cast_signed()
    }
}

impl Gutter {
    /// The indent of `at`, a byte on its line at or past its quote part.
    pub(crate) fn indent(&self, text: &str, at: usize) -> Indent {
        assert!(self.quote_end().get() <= at, "{at} lies in a quote part");
        let line = &text.as_bytes()[self.range.start.get()..at];
        assert!(!line.contains(&b'\n'), "{at} lies past its gutter's line");
        self.past_quote(column_after(0, line))
    }

    /// `column`, counted from its line's start, as an indent.
    fn past_quote(&self, column: usize) -> Indent {
        Indent(column - self.quote.column)
    }
}

impl Markdown {
    /// The indent of `at` past its line's quote part; a line with no gutter has none. `text` is the
    /// text `self` was parsed from.
    pub(crate) fn indent(&self, text: &str, at: ByteOffset) -> Indent {
        self.on_line(text, at.get(), |gutter| gutter.indent(text, at.get()))
    }

    /// The indent where the content of the item whose marker is at `marker` starts (`CommonMark`
    /// 5.2): an empty item's lies past its line's end, on no byte.
    pub(crate) fn content_indent(&self, text: &str, marker: ByteOffset) -> Indent {
        let line = line_start(text, marker.get());
        let content = Marker::at(text, line, marker.get()).content_column;
        self.on_line(text, line, |gutter| gutter.past_quote(content))
    }

    fn on_line(&self, text: &str, at: usize, read: impl FnOnce(&Gutter) -> Indent) -> Indent {
        let line = line_start(text, at);
        match self.gutter_on(ByteOffset::new(line)) {
            Some(gutter) => read(gutter),
            None => read(&gutter_at(line, 0)),
        }
    }
}

/// Text a command writes at a line's start, with its quote part's end known as `gutter` knows one.
pub(crate) struct Written {
    text: String,
    quote: QuoteEnd,
}

impl Written {
    /// `source`'s first `depth` `>`s, each after the blanks before it there, and each followed by the
    /// one blank it takes: a space, unless the scan finds it took a split tab's column before it.
    pub(crate) fn quotes(source: Option<&Gutter>, text: &str, depth: usize) -> Self {
        let mut written = Self::reopened(None, text);
        let Some(source) = source else {
            return written;
        };
        let mut from = source.range.start.get();
        for (count, quote) in (1..).zip(&source.quotes[..depth]) {
            written.text.push_str(&text[from..quote.get()]);
            written.text.push('>');
            written.quote = scan_quotes(written.text.as_bytes(), count, |_| {}).1;
            if written.quote.open {
                written.push_str(" ");
            }
            from = quote.get() + 1;
            from += usize::from(matches!(text.as_bytes().get(from), Some(b' ' | b'\t')));
        }
        written
    }

    /// `line`'s bytes through its last `>`, with its quote end. When that `>` took a blank byte past
    /// it, which the copy leaves out, the column it took goes back and the quote is open again.
    pub(crate) fn reopened(line: Option<&Gutter>, text: &str) -> Self {
        let Some((gutter, last)) = line.and_then(|gutter| Some((gutter, gutter.quotes.last()?)))
        else {
            return Self {
                text: String::new(),
                quote: QuoteEnd::NONE,
            };
        };
        let end = last.get() + 1;
        let taken = usize::from(gutter.quote_end().get() > end);
        Self {
            text: text[gutter.range.start.get()..end].to_owned(),
            quote: QuoteEnd {
                column: gutter.quote.column - taken,
                open: gutter.quote.open || taken == 1,
            },
        }
    }

    /// `text` written next; a blank right past an open quote is the quote's.
    pub(crate) fn push_str(&mut self, text: &str) {
        if self.quote.open && !text.is_empty() {
            self.quote = QuoteEnd {
                column: self.quote.column + usize::from(text.starts_with([' ', '\t'])),
                open: false,
            };
        }
        self.text.push_str(text);
    }

    /// `columns` more columns of indent, as spaces, after the blank an open quote takes: a command
    /// writes text past them.
    pub(crate) fn pad(&mut self, columns: usize) {
        self.push_str(&" ".repeat(columns + usize::from(self.quote.open)));
    }

    /// Spaces until its indent reaches `target`.
    pub(crate) fn pad_to(&mut self, target: Indent) {
        self.pad(usize::try_from(target - self.indent()).unwrap_or(0));
    }

    /// `marker` and the `blanks` after it, written next: where its content starts (`CommonMark` 5.2).
    pub(crate) fn push_marker(&mut self, marker: &str, blanks: &str) -> Indent {
        self.push_str(marker);
        let content = Content::column(column_after(0, self.text.as_bytes()), blanks.as_bytes());
        self.push_str(blanks);
        Indent(content - self.quote.column)
    }

    /// The indent at its end.
    pub(crate) fn indent(&self) -> Indent {
        Indent(column_after(0, self.text.as_bytes()) - self.quote.column)
    }

    pub(crate) fn len(&self) -> usize {
        self.text.len()
    }

    pub(crate) fn into_string(self) -> String {
        self.text
    }
}
