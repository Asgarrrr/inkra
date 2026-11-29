//! The list commands' shared reading of the parse: the caret's line, a line's holder, and the
//! container prefix every inserted `\n` takes (list editing spec, D1, D2, D9).

use std::ops::Range;

use inkra_text::{ByteOffset, Hunk};

use crate::items::{Marker, column_after, marker_end};
use crate::spans::{last_before, line_end, line_ranges, line_start, to_offsets, touches};
use crate::structure::Fallback;
use crate::{Gutter, Markdown};

pub use indent::{indent_items, outdent_items};
pub use newline::continue_list;

use kind::Kind;

/// A list command's edit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListEdit {
    /// In order and disjoint, as `Diff::new` asserts.
    pub hunks: Vec<Hunk>,
    /// Where the caret lands, as an offset in the text before the edit: the hunks move it as an
    /// anchor biased right, `Diff::map(caret, Bias::Right)`.
    pub caret: ByteOffset,
    /// The parse of the text the hunks make, which the judge read (D10); empty when there are no
    /// hunks, since the text then keeps the parse the caller holds.
    pub parsed: Markdown,
}

fn hunk(range: Range<usize>, text: String) -> Hunk {
    Hunk {
        range: to_offsets(range),
        text,
    }
}

/// A note's text and its parse, which every list command reads together.
#[derive(Clone, Copy)]
struct Doc<'a> {
    text: &'a str,
    markdown: &'a Markdown,
}

impl<'a> Doc<'a> {
    /// The line holding `offset`.
    fn line_at(self, offset: usize) -> Line<'a> {
        let start = line_start(self.text, offset);
        self.line(start..line_end(self.text, start))
    }

    fn line(self, range: Range<usize>) -> Line<'a> {
        Line {
            doc: self,
            gutter: self.markdown.gutter_on(ByteOffset::new(range.start)),
            range,
        }
    }

    /// Whether item `at` is a gutter item: its marker lies in its marker line's gutter, so in its
    /// item part, since no marker lies in a quote part.
    fn is_gutter_item(self, at: usize) -> bool {
        let marker = self.markdown.structure.items[at].marker;
        let line = ByteOffset::new(line_start(self.text, marker.get()));
        self.markdown
            .gutter_on(line)
            .is_some_and(|gutter| marker < gutter.range.end)
    }

    /// The column where item `at`'s content starts on its marker line (`CommonMark` 5.2).
    fn content_column(self, at: usize) -> usize {
        self.marker(at).content_column
    }

    /// Item `at`'s marker as `CommonMark` reads it.
    fn marker(self, at: usize) -> Marker {
        let marker = self.markdown.structure.items[at].marker.get();
        Marker::at(self.text, line_start(self.text, marker), marker)
    }

    /// The column of item `at`'s marker, counted from its line's start.
    fn marker_column(self, at: usize) -> usize {
        let marker = self.markdown.structure.items[at].marker.get();
        column_after(
            0,
            &self.text.as_bytes()[line_start(self.text, marker)..marker],
        )
    }

    /// The column of item `at`'s marker past its marker line's quote part.
    fn marker_indent(self, at: usize) -> usize {
        self.marker_column(at) - self.quote_column(at)
    }

    /// The column where item `at`'s content starts past its marker line's quote part.
    /// pulldown-cmark holds a line in an item by the item's indent past its parent's content, so
    /// two lines nest alike when their columns past their quote parts do, whatever those parts.
    fn content_indent(self, at: usize) -> usize {
        self.content_column(at) - self.quote_column(at)
    }

    /// The column where item `at`'s marker line's quote part ends.
    fn quote_column(self, at: usize) -> usize {
        let marker = self.markdown.structure.items[at].marker.get();
        quote_part_end(self.text.as_bytes(), line_start(self.text, marker)..marker)
    }

    /// The nearest item above `at` in its list, found by walking from the item before it up
    /// through its parents to its own parent (D1).
    fn previous_sibling(self, at: usize) -> Option<usize> {
        let items = &self.markdown.structure.items;
        let mut walk = at.checked_sub(1);
        while let Some(above) = walk {
            if items[above].list() == items[at].list() {
                return Some(above);
            }
            if items[at].parent() == Some(above) {
                return None;
            }
            walk = items[above].parent();
        }
        None
    }

    /// The first item past `at`'s block, when it is in `at`'s list: only `at`'s descendants lie
    /// between two siblings (D1).
    fn next_sibling(self, at: usize) -> Option<usize> {
        let items = &self.markdown.structure.items;
        let next = items.partition_point(|item| item.marker < items[at].end);
        items
            .get(next)
            .filter(|item| item.list() == items[at].list())
            .map(|_| next)
    }

    /// The child of `at` its block ends with: the last item of the block, walked up to `at`.
    fn last_child(self, at: usize) -> Option<usize> {
        let items = &self.markdown.structure.items;
        let mut last = items.partition_point(|item| item.marker < items[at].end) - 1;
        while last > at {
            match items[last].parent() {
                Some(parent) if parent == at => return Some(last),
                parent => last = parent?,
            }
        }
        None
    }
}

/// An empty marker the fallback reads on a line where no item opens (D8).
struct Empty {
    marker: usize,
    text_start: usize,
}

/// A line as the parse reads it: its range without its `\n`, and its gutter.
struct Line<'a> {
    doc: Doc<'a>,
    range: Range<usize>,
    gutter: Option<&'a Gutter>,
}

impl<'a> Line<'a> {
    /// The lines below it.
    fn below(&self) -> impl Iterator<Item = Line<'a>> + use<'a> {
        let doc = self.doc;
        line_ranges(doc.text, self.range.start)
            .skip(1)
            .map(move |range| doc.line(range))
    }

    /// The innermost gutter item opening on it: the last item whose marker lies in its item part.
    fn item(&self) -> Option<usize> {
        let gutter = self.gutter?;
        gutter.item.as_ref().filter(|item| item.marked)?;
        last_before(
            &self.doc.markdown.structure.items,
            gutter.range.end,
            |item| item.marker,
        )
    }

    /// The lines item `item`, opening on it, holds below it, blank ones left out.
    fn held(&self, item: usize) -> impl Iterator<Item = Line<'a>> + use<'a> {
        let end = self.doc.markdown.structure.items[item].end.get();
        self.below()
            .take_while(move |held| held.range.start < end)
            .filter(|held| !held.is_blank())
    }

    /// Whether a code block touches it.
    fn in_code(&self) -> bool {
        touches(
            &self.doc.markdown.code_blocks,
            self.range.start..=self.range.end,
            |block| block.range.start.get()..block.range.end.get(),
        )
    }

    /// The empty marker the fallback reads past its quote part and leading blanks, when no item
    /// opens on it and no code lies on it (D8).
    fn empty_fallback(&self) -> Option<Empty> {
        // Front matter and HTML hold no markdown marker.
        let lines = self.range.start..=self.range.end;
        if touches(&self.doc.markdown.structure.skipped, lines, |range| {
            range.start.get()..range.end.get()
        }) {
            return None;
        }
        let fallback = Fallback::read(self.doc.text, &self.range, self.lead_end())?;
        let piece = &fallback.piece;
        let end = marker_end(piece, fallback.marker);
        let rest = &piece[end..piece.len() - 1];
        (blanks(rest) == rest.len()).then(|| Empty {
            marker: fallback.in_text(fallback.marker),
            text_start: fallback.in_text(end) + usize::from(!rest.is_empty()),
        })
    }

    /// The innermost gutter item holding it: the last item whose marker lies before it, walked up
    /// through its parents until a gutter item ends past it (D1).
    fn holder(&self) -> Option<usize> {
        let items = &self.doc.markdown.structure.items;
        self.holder_from(last_before(items, self.range.start, |item| {
            item.marker.get()
        }))
    }

    /// `holder`, walked up from `last`, the last item whose marker lies before it.
    fn holder_from(&self, last: Option<usize>) -> Option<usize> {
        let line = self.range.start;
        let items = &self.doc.markdown.structure.items;
        let mut at = last?;
        loop {
            if items[at].end.get() > line && self.doc.is_gutter_item(at) {
                return Some(at);
            }
            at = items[at].parent()?;
        }
    }

    /// What follows a `\n` that starts a line in its quotes: their `>`s, then spaces to `column`,
    /// then the `>`s of the quotes inside its holder that hold it (D2).
    fn container_prefix(&self, column: usize) -> String {
        let Doc { text, markdown } = self.doc;
        let line = self.range.start;
        let mut prefix = String::new();
        let depth = self.gutter.map_or(0, |gutter| gutter.depth);
        let at = markdown
            .gutters
            .partition_point(|gutter| gutter.range.start.get() <= line);
        // A lazy line shows fewer `>`; the quote's lines above it hold one that shows them all.
        let source = markdown.gutters[..at]
            .iter()
            .rev()
            .find(|gutter| gutter.quotes.len() >= depth);
        if let Some(source) = source {
            let mut from = source.range.start.get();
            for quote in &source.quotes[..depth] {
                prefix.push_str(&text[from..quote.get()]);
                prefix.push_str("> ");
                from = quote.get() + 1;
                from += usize::from(text.as_bytes().get(from).is_some_and(|&b| is_blank(b)));
            }
        }
        let written = column_after(0, prefix.as_bytes());
        prefix.extend(std::iter::repeat_n(' ', column.saturating_sub(written)));
        prefix.push_str(&self.inner_prefix());
        prefix
    }

    /// How many quotes that open inside its innermost gutter holder hold it: no gutter counts them.
    fn inner_quotes(&self) -> usize {
        let Some(holder) = self.holder() else {
            return 0;
        };
        let quotes = &self.doc.markdown.structure.quotes;
        let marker = self.doc.markdown.structure.items[holder].marker;
        let line = ByteOffset::new(self.range.start);
        let inside = quotes.partition_point(|quote| quote.start <= marker)
            ..quotes.partition_point(|quote| quote.start < line);
        quotes[inside]
            .iter()
            .filter(|quote| quote.end >= line)
            .count()
    }

    /// The `>`s past its text start, each where it stands, with the blank after it.
    fn inner_markers(&self) -> impl Iterator<Item = usize> + use<'a> {
        let (text, start) = (self.doc.text, self.text_start());
        let run = text[start..self.range.end]
            .bytes()
            .take_while(|&byte| byte == b'>' || is_blank(byte));
        (start..)
            .zip(run)
            .filter_map(|(at, byte)| (byte == b'>').then_some(at))
    }

    /// Its inner quotes' `>`s as the nearest line at or above it that shows them all writes them,
    /// from that line's text start, each with one space after it.
    fn inner_prefix(&self) -> String {
        let quotes = self.inner_quotes();
        let Some(last) = quotes.checked_sub(1) else {
            return String::new();
        };
        let doc = self.doc;
        let starts = std::iter::successors(Some(self.range.start), |&start| {
            start.checked_sub(1).map(|end| line_start(doc.text, end))
        });
        let source = starts
            .map(|start| doc.line_at(start))
            .find(|line| line.inner_markers().nth(last).is_some());
        let mut prefix = String::new();
        if let Some(source) = source {
            let mut from = source.text_start();
            for quote in source.inner_markers().take(quotes) {
                prefix.push_str(&doc.text[from..quote]);
                prefix.push_str("> ");
                from = source.past_blank(quote);
            }
        }
        prefix
    }

    /// The first byte past its text start and the `>`s of its inner quotes it shows, each with the
    /// blank after it: where `↩` reads its text from.
    fn quoted_start(&self) -> usize {
        let quotes = self.inner_quotes();
        quotes
            .checked_sub(1)
            .and_then(|last| self.inner_markers().nth(last))
            .map_or(self.text_start(), |quote| self.past_blank(quote))
    }

    /// The byte past the `>` at `quote` and the blank after it, on the line.
    fn past_blank(&self, quote: usize) -> usize {
        let blank = self.doc.text.as_bytes()[quote + 1..self.range.end]
            .first()
            .is_some_and(|&byte| is_blank(byte));
        quote + 1 + usize::from(blank)
    }

    /// The first byte past its quote part and item part.
    fn text_start(&self) -> usize {
        self.gutter
            .map_or(self.range.start, |gutter| gutter.range.end.get())
    }

    /// The end of its quote part, past its last `>` and the blank after it.
    fn quote_end(&self) -> usize {
        self.gutter
            .map_or(self.range.start, |gutter| gutter.quote_end().get())
    }

    /// The end of its quote part without the blank after its last `>`, which a line left blank
    /// keeps (D2).
    fn trimmed_quote_end(&self) -> usize {
        let end = self.quote_end();
        let blank = end > self.range.start && is_blank(self.doc.text.as_bytes()[end - 1]);
        end - usize::from(blank)
    }

    /// The end of its leading blanks past its quote part.
    fn lead_end(&self) -> usize {
        let from = self.quote_end();
        from + blanks(&self.doc.text[from..self.range.end])
    }

    /// The column of `at`, a byte on the line, counted from its start.
    fn column(&self, at: usize) -> usize {
        column_after(0, &self.doc.text.as_bytes()[self.range.start..at])
    }

    /// Whether it has only blanks past its quote part.
    fn is_blank(&self) -> bool {
        self.is_blank_past(self.quote_end())
    }

    /// Whether it has only blanks past `at`, a byte on it.
    fn is_blank_past(&self, at: usize) -> bool {
        blanks(&self.doc.text[at..self.range.end]) == self.range.end - at
    }

    /// The end of its text before `caret`, without the blanks before `caret`; its text start when
    /// it has none.
    fn typed_end(&self, caret: usize) -> usize {
        let start = self.text_start();
        start
            + self.doc.text[start..caret]
                .trim_end_matches([' ', '\t'])
                .len()
    }

    /// Whether it continues the paragraph above only by laziness: no item opens on it, and it
    /// shows fewer `>` than it is in, past its quote part or its item part, or starts left of its
    /// holder's content column.
    fn is_lazy(&self) -> bool {
        let gutter = self.gutter;
        let marked = gutter
            .and_then(|gutter| gutter.item.as_ref())
            .is_some_and(|item| item.marked);
        !marked
            && !self.is_blank()
            && (gutter.is_some_and(|gutter| gutter.quotes.len() < gutter.depth)
                || self.inner_markers().count() < self.inner_quotes()
                || self
                    .holder()
                    .is_some_and(|at| self.column(self.lead_end()) < self.doc.content_column(at)))
    }

    /// Its container prefix to `column` in place of its leading blanks, when it is lazy, which a
    /// blank line above would end (D2, rules 2, 6 and 8).
    fn lazy_prefix(&self, column: usize) -> Option<Hunk> {
        self.is_lazy().then(|| {
            let prefix = self.container_prefix(column);
            hunk(self.range.start..self.lead_end(), prefix)
        })
    }
}

/// The column where pulldown-cmark's scan of the quote markers in `prefix`, a line's start to a
/// byte past its quote part, ends. Each `>` takes one column of the blank past it, a tab's
/// included. A continued quote's three columns before its `>` can end inside a tab: the `>` still
/// matches, and the rest of that tab stands for the column it takes.
fn quote_part_end(bytes: &[u8], prefix: Range<usize>) -> usize {
    let quotes = bytes[prefix.clone()].iter().enumerate();
    let quotes = quotes.filter_map(|(at, &byte)| (byte == b'>').then_some(prefix.start + at));
    let (end, ..) = quotes.fold((0, 0, prefix.start), |(end, column, from), quote| {
        let column = column_after(column, &bytes[from..quote]);
        let end = match (column - end).checked_sub(3) {
            Some(left @ 1..) => column + 2 - left,
            _ => column + 1 + usize::from(is_blank(bytes[quote + 1])),
        };
        (end, column, quote)
    });
    end
}

fn is_blank(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t')
}

/// The length of `text`'s leading blanks.
fn blanks(text: &str) -> usize {
    text.bytes().take_while(|&byte| is_blank(byte)).count()
}

mod check;
mod indent;
mod kind;
mod newline;
mod plans;
mod shift;

#[cfg(test)]
mod notes;
#[cfg(test)]
mod oracle;
#[cfg(test)]
mod tests;
