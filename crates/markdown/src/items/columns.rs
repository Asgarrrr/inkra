//! Indents: columns counted past a line's quote part, read from a parsed line's gutter or from a
//! written line's own scan (list editing spec, Terms, D2, D9), and the scan of a line's `>`s that
//! ends its quote part (task boxes spec, D1).

use std::ops::Sub;

use inkra_text::ByteOffset;

use super::gutter::{Gutter, gutter_at};
use super::{Marker, column_after};
use crate::Markdown;
use crate::spans::line_start;

/// Where pulldown-cmark's scan of a line's `>`s stops: the columns `Blanks` took plus one per
/// `>`, counted from the line's start, so inside a tab when one splits (task boxes spec, D1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct QuoteStop {
    column: usize,
    /// The last `>` took no column: a blank written right past it is the quote's.
    open: bool,
}

impl QuoteStop {
    pub(crate) const NONE: Self = Self {
        column: 0,
        open: false,
    };
}

/// The scan of up to `depth` `>`s at a line's start, each `>` given to `push`: where it stops, in
/// bytes and as a `QuoteStop`. Blanks count in columns as pulldown-cmark's `LineStart` counts them
/// (D1): a `>` takes up to three columns before it, entering a tab whole
/// (`pulldown-cmark-0.13.6/src/parse.rs:1515-1518`); a quote opens only within three
/// (`pulldown-cmark-0.13.6/src/firstpass.rs:109-114`), where the same scan finds it. The first `>`
/// missing makes the line lazy from there on.
pub(crate) fn scan_quotes(
    bytes: &[u8],
    depth: usize,
    mut push: impl FnMut(usize),
) -> (usize, QuoteStop) {
    let mut blanks = Blanks::new(bytes);
    let quote = blanks.quotes(depth, |at, _| push(at));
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

impl<'b> Blanks<'b> {
    fn new(bytes: &'b [u8]) -> Self {
        Self {
            bytes,
            at: 0,
            tab_stop: 0,
            left: 0,
        }
    }

    /// Takes up to `depth` `>`s, each continuing an open quote, and gives each `>` and the columns
    /// before it to `push`. The first `>` missing leaves the blanks before it untaken.
    fn quotes(&mut self, depth: usize, mut push: impl FnMut(usize, usize)) -> QuoteStop {
        let mut quote = QuoteStop::NONE;
        for _ in 0..depth {
            let Some((at, before, after)) = self.quote(false) else {
                break;
            };
            push(at, before);
            quote = QuoteStop {
                column: quote.column + before + 1 + after,
                open: after == 0,
            };
        }
        quote
    }

    /// A `>` past up to three columns of blanks, then the one column of blank after it: the `>`, the
    /// columns before it and the column after it. A `>` that opens a quote needs fewer than four
    /// columns before it; one that continues an open quote is found past three, a tab's rest left
    /// over (`pulldown-cmark-0.13.6/src/firstpass.rs:111-112`, `src/parse.rs:1516-1517`).
    fn quote(&mut self, opens: bool) -> Option<(usize, usize, usize)> {
        let save = *self;
        let before = self.scan(3);
        match self.bytes.get(self.at) {
            Some(b'>') if !opens || self.left == 0 => {
                let at = self.at;
                self.at += 1;
                Some((at, before, self.scan(1)))
            }
            _ => {
                *self = save;
                None
            }
        }
    }

    /// Crosses every byte before `to`, a scanned tab's columns first; returns the columns crossed.
    fn cross(&mut self, to: usize) -> usize {
        let mut columns = std::mem::take(&mut self.left);
        for at in self.at..to {
            if self.bytes[at] == b'\t' {
                columns += 4 - (at - self.tab_stop) % 4;
                self.tab_stop = at + 1;
            } else {
                columns += 1;
            }
        }
        self.at = to;
        columns
    }

    /// Takes up to `wanted` columns of blanks; returns how many it took.
    fn scan(&mut self, wanted: usize) -> usize {
        let taken = self.left.min(wanted);
        self.left -= taken;
        let mut columns = wanted - taken;
        while columns > 0 {
            let width = match self.bytes.get(self.at) {
                Some(b' ') => 1,
                Some(b'\t') => {
                    let width = 4 - (self.at - self.tab_stop) % 4;
                    self.tab_stop = self.at + 1;
                    width
                }
                _ => break,
            };
            self.at += 1;
            let taken = width.min(columns);
            columns -= taken;
            self.left = width - taken;
        }
        wanted - columns
    }
}

/// A column counted past its line's leading quote part: where pulldown-cmark counts a gutter
/// item's indent from, so two lines' indents compare. Past an inner `>`, it is not where that
/// inner quote's items count from; no command compares those (`unquoted`, D10).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Indent(usize);

impl Indent {
    /// Where its line's quote part ends: the same on every line. No byte need lie there, as when
    /// the quote part ends inside a tab; the tab's other columns are indent.
    #[cfg(test)]
    pub(crate) const ORIGIN: Self = Self(0);
}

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
        self.quote().open
    }

    /// The indent of `at`, a byte on its line at or past its quote part, before any inner `>`: an
    /// item part holds markers and blanks only (D8).
    fn indent(&self, text: &str, at: usize) -> Indent {
        let quote_end = self.quote_end().get();
        assert!(quote_end <= at, "{at} lies in a quote part");
        let past = &text.as_bytes()[quote_end..at];
        assert!(!past.contains(&b'>'), "{at} lies past an inner `>`");
        self.past_quote(column_after(
            0,
            &text.as_bytes()[self.range.start.get()..at],
        ))
    }

    /// `column`, counted from its line's start, as an indent.
    fn past_quote(&self, column: usize) -> Indent {
        Indent(column - self.quote().column)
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

mod inner;
mod written;

pub(crate) use inner::InnerWalk;
pub(crate) use written::Written;

#[cfg(test)]
mod tests;
