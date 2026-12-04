//! Indents: columns counted past a line's quote part, read from a parsed line's gutter or from a
//! written line's own scan (list editing spec, Terms, D2, D9), and the scan of a line's `>`s that
//! ends its quote part (task boxes spec, D1).

use std::ops::{Range, Sub};

use inkra_text::ByteOffset;

use super::kind::Kind;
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
    let mut blanks = Blanks::new(bytes);
    let quote = blanks.quotes(depth, |at, _| push(at));
    (blanks.at, quote)
}

/// A line held by a gutter item, as pulldown-cmark's container walk crosses it from its start to the
/// `>`s of the quotes inside that item's content (list editing spec, D2).
pub(crate) struct InnerWalk {
    line: Range<usize>,
    /// Its leading quotes, `>` or not: a line that shows fewer is lazy and shows no inner `>`.
    quotes: usize,
    /// The end of the innermost marker opening on it.
    marker_end: Option<usize>,
    /// The content indent of that item, or else of the item holding it.
    content: Indent,
    /// The inner quotes open above it, which it continues before it opens any.
    open: usize,
}

impl InnerWalk {
    pub(crate) fn new(
        line: Range<usize>,
        quotes: usize,
        marker_end: Option<usize>,
        content: Indent,
        open: usize,
    ) -> Self {
        Self {
            line,
            quotes,
            marker_end,
            content,
            open,
        }
    }

    /// Its inner `>`s, each with the byte past its blank.
    pub(crate) fn marks<'t>(
        &self,
        text: &'t str,
    ) -> impl Iterator<Item = (usize, usize)> + use<'t> {
        self.walk(text).map(|(at, _, end)| (at, end))
    }

    /// Its first `count` inner `>`s, written next in `written`, anew: each at the columns past the
    /// content it stood at, in spaces, and closed by one space, so they read again at any tab stop.
    /// Text already written past the content counts toward the first.
    pub(crate) fn write(&self, text: &str, count: usize, written: &mut Written) {
        let mut marks = self.walk(text).take(count).peekable();
        let mut target = self.content;
        while let Some((at, before, end)) = marks.next() {
            written.pad_to(Indent(target.0 + before));
            written.push_str(">");
            if end > at + 1 || marks.peek().is_none() {
                written.push_str(" ");
            }
            target = written.indent();
        }
    }

    /// Its inner `>`s, each with the columns of blanks before it and the byte past its blank.
    fn walk<'t>(&self, text: &'t str) -> impl Iterator<Item = (usize, usize, usize)> + use<'t> {
        let (start, open) = (self.line.start, self.open);
        let mut blanks = Blanks::new(&text.as_bytes()[self.line.clone()]);
        let mut found = 0;
        blanks.quotes(self.quotes, |_, _| found += 1);
        let crossed = self.marker_end.map_or(0, |end| blanks.cross(end - start));
        let wanted = self.content.0.saturating_sub(crossed);
        // The walk stops at the first container the line does not continue.
        let held = found == self.quotes && blanks.scan(wanted) == wanted;
        held.then_some(blanks)
            .into_iter()
            .flat_map(move |mut blanks| {
                (0..).map_while(move |count| {
                    let (at, before, _) = blanks.quote(count >= open)?;
                    Some((start + at, before, start + blanks.at))
                })
            })
    }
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
    fn quotes(&mut self, depth: usize, mut push: impl FnMut(usize, usize)) -> QuoteEnd {
        let mut quote = QuoteEnd::NONE;
        for _ in 0..depth {
            let Some((at, before, after)) = self.quote(false) else {
                break;
            };
            push(at, before);
            quote = QuoteEnd {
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

/// The columns of text written at a line's start, with its quote part's end as a gutter knows one.
#[derive(Clone, Copy)]
struct Pen {
    column: usize,
    quote: QuoteEnd,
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

    /// `count` spaces written next.
    fn spaces(&mut self, count: usize) {
        if count > 0 {
            self.close(true);
            self.column += count;
        }
    }

    /// Text written next, starting with a blank or not: a blank right past an open quote is the
    /// quote's.
    fn close(&mut self, blank: bool) {
        if self.quote.open {
            self.quote = QuoteEnd {
                column: self.quote.column + usize::from(blank),
                open: false,
            };
        }
    }

    /// The spaces that take it to `columns` more columns of indent, after the blank an open quote
    /// takes.
    fn pad(self, columns: usize) -> usize {
        columns + usize::from(self.quote.open)
    }

    /// The spaces that take its indent to `target`.
    fn pad_to(self, target: Indent) -> usize {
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
        pen.spaces(pen.pad_to(target));
        pen.content(kind.width(step), blanks.as_bytes())
    }
}

/// Text a command writes at a line's start, with its quote part's end known as `gutter` knows one.
pub(crate) struct Written {
    text: String,
    pen: Pen,
}

impl Written {
    /// `source`'s bytes through its `depth`th `>`, then a space when that `>` has no blank there.
    /// A prefix of a line scans as the line did, so every `>` keeps the columns it took.
    pub(crate) fn quotes(source: Option<&Gutter>, text: &str, depth: usize) -> Self {
        let mut written = Self::through(source, text, depth);
        if written.pen.quote.open {
            written.push_str(" ");
        }
        written
    }

    /// `line`'s bytes through its last `>`, as they scan: open when that `>`'s blank lies past it.
    pub(crate) fn reopened(line: Option<&Gutter>, text: &str) -> Self {
        Self::through(line, text, shown(line))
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

    fn spaces(&mut self, count: usize) {
        self.pen.spaces(count);
        self.text.extend(std::iter::repeat_n(' ', count));
    }

    /// `columns` more columns of indent, as spaces, after the blank an open quote takes: a command
    /// writes text past them.
    pub(crate) fn pad(&mut self, columns: usize) {
        let spaces = self.pen.pad(columns);
        self.spaces(spaces);
    }

    /// Spaces until its indent reaches `target`.
    pub(crate) fn pad_to(&mut self, target: Indent) {
        let spaces = self.pen.pad_to(target);
        self.spaces(spaces);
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

#[cfg(test)]
mod tests;
