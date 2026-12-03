//! Indents: columns counted past a line's quote part, read from a parsed line's gutter or from a
//! written line's own scan (list editing spec, Terms, D2, D9), and the scan of a line's `>`s that
//! ends its quote part (task boxes spec, D1).

use std::ops::Sub;

use inkra_text::ByteOffset;

use super::{Content, Marker, column_after};
use crate::Markdown;
use crate::gutters::{Gutter, gutter_at};
use crate::spans::line_start;

/// Where pulldown-cmark's scan of a line's `>`s stops: the columns `Blanks` took plus one per
/// `>`, counted from the line's start, so inside a tab when one splits (task boxes spec, D1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct QuoteEnd {
    column: usize,
    /// The last `>` took no column: a blank written right past it is the quote's.
    open: bool,
}

impl QuoteEnd {
    pub(crate) const NONE: Self = Self {
        column: 0,
        open: false,
    };
}

/// The scan of up to `depth` `>`s at a line's start, each `>` given to `push`: where it stops, in
/// bytes and as a `QuoteEnd`. Blanks count in columns as pulldown-cmark's `LineStart` counts them
/// (D1): a `>` takes up to three columns before it, entering a tab whole
/// (`pulldown-cmark-0.13.6/src/parse.rs:1515-1518`); a quote opens only within three
/// (`pulldown-cmark-0.13.6/src/firstpass.rs:109-114`), where the same scan finds it. The first `>`
/// missing makes the line lazy from there on.
pub(crate) fn scan_quotes(
    bytes: &[u8],
    depth: usize,
    mut push: impl FnMut(usize),
) -> (usize, QuoteEnd) {
    let mut blanks = Blanks {
        bytes,
        at: 0,
        tab_stop: 0,
        left: 0,
    };
    let mut quote = QuoteEnd::NONE;
    for _ in 0..depth {
        let save = blanks;
        let before = blanks.scan(3);
        if blanks.bytes.get(blanks.at) != Some(&b'>') {
            blanks = save;
            break;
        }
        push(blanks.at);
        blanks.at += 1;
        let after = blanks.scan(1);
        quote = QuoteEnd {
            column: quote.column + before + 1 + after,
            open: after == 0,
        };
    }
    (blanks.at, quote)
}

/// A line's leading blanks as `LineStart` scans them
/// (`pulldown-cmark-0.13.6/src/scanners.rs:160-187`).
#[derive(Clone, Copy)]
struct Blanks<'b> {
    bytes: &'b [u8],
    at: usize,
    /// The byte after the last tab scanned, which lies on a tab stop.
    tab_stop: usize,
    /// The columns of a scanned tab not yet taken, before `at`.
    left: usize,
}

impl Blanks<'_> {
    /// Takes up to `wanted` columns of blanks; returns how many it took.
    fn scan(&mut self, wanted: usize) -> usize {
        let taken = self.left.min(wanted);
        self.left -= taken;
        let mut columns = wanted - taken;
        while columns > 0 {
            match self.bytes.get(self.at) {
                Some(b' ') => {
                    self.at += 1;
                    columns -= 1;
                }
                Some(b'\t') => {
                    let width = 4 - (self.at - self.tab_stop) % 4;
                    self.at += 1;
                    self.tab_stop = self.at;
                    let taken = width.min(columns);
                    columns -= taken;
                    self.left = width - taken;
                }
                _ => break,
            }
        }
        wanted - columns
    }
}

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
    /// Whether its last `>` took no blank, so a blank written right past it is the quote's.
    pub(crate) fn quote_open(&self) -> bool {
        self.quote.open
    }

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

#[cfg(test)]
mod tests;
