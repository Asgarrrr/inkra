//! Text a command writes at a line's start, and the indent it reaches (list editing spec, D2, D9).

use super::{Indent, QuoteStop, scan_quotes};
use crate::items::gutter::Gutter;
use crate::items::kind::Kind;
use crate::items::{Content, column_after};
use crate::spans::line_start;

/// The columns of text written at a line's start, and where its quote scan stops.
#[derive(Clone, Copy)]
struct Pen {
    column: usize,
    quote: QuoteStop,
}

impl Pen {
    /// `bytes`, a line's start through its `depth`th `>`, as they scan.
    fn through(bytes: &[u8], depth: usize) -> Self {
        Self {
            column: column_after(0, bytes),
            quote: scan_quotes(bytes, depth, |_| {}).1,
        }
    }

    /// `bytes` written next.
    fn push(&mut self, bytes: &[u8]) {
        if let Some(&first) = bytes.first() {
            self.close(matches!(first, b' ' | b'\t'));
        }
        self.column = column_after(self.column, bytes);
    }

    /// Text written next, starting with a blank or not: a blank right past an open quote is the
    /// quote's.
    fn close(&mut self, blank: bool) {
        if self.quote.open {
            self.quote = QuoteStop {
                column: self.quote.column + usize::from(blank),
                open: false,
            };
        }
    }

    /// The spaces that take it to `columns` more columns of indent, after the blank an open quote
    /// takes, written next; returns how many.
    fn pad(&mut self, columns: usize) -> usize {
        let spaces = columns + usize::from(self.quote.open);
        self.close(true);
        self.column += spaces;
        spaces
    }

    /// The spaces that take its indent to `target`, written next; returns how many.
    fn pad_to(&mut self, target: Indent) -> usize {
        self.pad(usize::try_from(target - self.indent()).unwrap_or(0))
    }

    /// Where the content of a marker `width` columns wide, written next with `blanks` after it,
    /// starts (`CommonMark` 5.2).
    fn content(mut self, width: usize, blanks: &[u8]) -> Indent {
        self.close(false);
        Indent(Content::column(self.column + width, blanks) - self.quote.column)
    }

    fn indent(self) -> Indent {
        Indent(self.column - self.quote.column)
    }
}

/// `line`'s bytes through its `depth`th `>`.
fn quote_part<'t>(line: Option<&Gutter>, text: &'t str, depth: usize) -> &'t str {
    line.zip(depth.checked_sub(1)).map_or("", |(gutter, last)| {
        &text[gutter.range.start.get()..=gutter.quotes[last].get()]
    })
}

/// The quotes `line` shows.
fn shown(line: Option<&Gutter>) -> usize {
    line.map_or(0, |gutter| gutter.quotes.len())
}

impl Indent {
    /// Where the content of the `step`th marker past `kind`, with `blanks` after it, starts on
    /// `line` written anew from its last `>` with the marker at `target`: what
    /// `Written::push_marker` gives, with no text written.
    pub(crate) fn of_marker(
        line: Option<&Gutter>,
        text: &str,
        target: Indent,
        (kind, step): (Kind, u64),
        blanks: &str,
    ) -> Self {
        let shown = shown(line);
        let mut pen = Pen::through(quote_part(line, text, shown).as_bytes(), shown);
        pen.pad_to(target);
        pen.content(kind.width(step), blanks.as_bytes())
    }
}

/// Text a command writes at a line's start, and where its quote scan stops, as `gutter` scans it.
pub(crate) struct Written {
    text: String,
    pen: Pen,
}

impl Written {
    /// `source`'s bytes through its `depth`th `>`, then the blank an open quote takes.
    /// A prefix of a line scans as the line did, so every `>` keeps the columns it took.
    pub(crate) fn quotes(source: Option<&Gutter>, text: &str, depth: usize) -> Self {
        let mut written = Self::through(source, text, depth);
        written.pad(0);
        written
    }

    /// `line`'s bytes through its last `>`, as they scan: open when that `>`'s blank lies past it.
    pub(crate) fn reopened(line: Option<&Gutter>, text: &str) -> Self {
        Self::through(line, text, shown(line))
    }

    /// Nothing yet, at `at`, the end of `line`'s leading blanks past its quote part: a quote still
    /// open there has no blank past its `>`, so the gutter's scan stop is the pen's.
    pub(crate) fn past_lead(line: Option<&Gutter>, text: &str, at: usize) -> Self {
        let start = line_start(text, at);
        Self {
            text: String::new(),
            pen: Pen {
                column: column_after(0, &text.as_bytes()[start..at]),
                quote: line.map_or(QuoteStop::NONE, Gutter::quote),
            },
        }
    }

    fn through(line: Option<&Gutter>, text: &str, depth: usize) -> Self {
        let text = quote_part(line, text, depth);
        Self {
            text: text.to_owned(),
            pen: Pen::through(text.as_bytes(), depth),
        }
    }

    /// `text` written next.
    fn push_str(&mut self, text: &str) {
        self.pen.push(text.as_bytes());
        self.text.push_str(text);
    }

    /// An inner quote's `>`, then one space when `closed`.
    pub(super) fn push_quote(&mut self, closed: bool) {
        self.push_str(">");
        if closed {
            self.push_str(" ");
        }
    }

    /// `columns` more columns of indent, as spaces, after the blank an open quote takes: a command
    /// writes text past them.
    pub(crate) fn pad(&mut self, columns: usize) {
        let spaces = self.pen.pad(columns);
        self.text.extend(std::iter::repeat_n(' ', spaces));
    }

    /// Spaces until its indent reaches `target`.
    pub(crate) fn pad_to(&mut self, target: Indent) {
        let spaces = self.pen.pad_to(target);
        self.text.extend(std::iter::repeat_n(' ', spaces));
    }

    /// The `step`th marker past `kind` and the `blanks` after it, written last: the text, and
    /// where its content starts (`CommonMark` 5.2).
    pub(crate) fn push_marker(
        mut self,
        (kind, step): (Kind, u64),
        blanks: &str,
    ) -> (String, Indent) {
        let marker = kind.nth(step);
        let content = self.pen.content(marker.len(), blanks.as_bytes());
        self.push_str(&marker);
        self.push_str(blanks);
        (self.text, content)
    }

    /// The indent at its end.
    pub(crate) fn indent(&self) -> Indent {
        self.pen.indent()
    }

    pub(crate) fn len(&self) -> usize {
        self.text.len()
    }

    pub(crate) fn into_string(self) -> String {
        self.text
    }
}
