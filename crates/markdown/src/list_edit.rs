//! The list commands' shared reading of the parse: the caret's line, a line's holder, and the
//! container prefix every inserted `\n` takes (list editing spec, D1, D2, D9).

use std::cell::OnceCell;
use std::ops::Range;

use inkra_text::{ByteOffset, Hunk};

use crate::items::columns::{Indent, Written};
use crate::items::kind::Kind;
use crate::items::{Marker, marker_end};
use crate::spans::{last_before, line_end, line_ranges, line_start, to_offsets, touches};
use crate::structure::Fallback;
use crate::{Gutter, Markdown};
use inner::Inner;

pub use backspace::remove_markup;
pub use indent::{indent_items, outdent_items};
pub use newline::continue_list;

/// A list command's edit, or `⌘L`'s.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListEdit {
    /// In order and disjoint, as `Diff::new` asserts.
    pub hunks: Vec<Hunk>,
    /// Where the caret lands, as an offset in the text before the edit: the hunks move it as an
    /// anchor biased right, `Diff::map(caret, Bias::Right)`.
    pub caret: ByteOffset,
    /// The parse of the text the hunks make, which the judge or `⌘L` read (D10); empty when there
    /// are no hunks, since the text then keeps the parse the caller holds.
    pub parsed: Markdown,
}

/// What `⇥` or `⇧⇥` does on a selection that touches an item (D4).
#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(
    clippy::large_enum_variant,
    reason = "one value per key, moved to the caller and never stored in bulk: the size of \
              `continue_list`'s `Option<ListEdit>`, which clippy does not flag"
)]
pub enum ItemEdit {
    /// The batch, which the judge holds.
    Edit(ListEdit),
    /// No item can move, or the judge refuses the batch: nothing is written.
    Nothing,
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
        Line::new(
            self,
            range.clone(),
            self.markdown.gutter_on(ByteOffset::new(range.start)),
        )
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

    /// Item `at`'s marker as `CommonMark` reads it.
    fn marker(self, at: usize) -> Marker {
        let marker = self.markdown.structure.items[at].marker.get();
        Marker::at(self.text, line_start(self.text, marker), marker)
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

/// A line as the parse reads it: its range without its `\n`, and its gutter; its holder and its
/// inner walk are read once.
struct Line<'a> {
    doc: Doc<'a>,
    range: Range<usize>,
    gutter: Option<&'a Gutter>,
    holder: OnceCell<Option<usize>>,
    inner: OnceCell<Inner>,
}

impl<'a> Line<'a> {
    fn new(doc: Doc<'a>, range: Range<usize>, gutter: Option<&'a Gutter>) -> Self {
        Self {
            doc,
            range,
            gutter,
            holder: OnceCell::new(),
            inner: OnceCell::new(),
        }
    }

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

    /// The empty marker the fallback reads in its item part, past its quote part and leading
    /// blanks, when no item opens on it and no code lies on it. An item part holds markers and
    /// blanks only, so a pass that reads a quote there reads none (D8).
    fn empty_fallback(&self) -> Option<Empty> {
        // Front matter and HTML hold no markdown marker.
        let lines = self.range.start..=self.range.end;
        if touches(&self.doc.markdown.structure.skipped, lines, |range| {
            range.start.get()..range.end.get()
        }) {
            return None;
        }
        let fallback = Fallback::read(self.doc.text, &self.range, self.lead_end())
            .filter(|fallback| fallback.quotes == 0)?;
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
        *self.holder.get_or_init(|| {
            let items = &self.doc.markdown.structure.items;
            self.holder_from(last_before(items, self.range.start, |item| {
                item.marker.get()
            }))
        })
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

    /// What follows a `\n` that starts a line in its quotes: their `>`s, then spaces to `indent`, its
    /// holder's, then the `>`s of the quotes inside its holder that hold it (D2).
    fn container_prefix(&self, indent: Option<Indent>) -> Written {
        let Doc { text, markdown } = self.doc;
        let line = self.range.start;
        let depth = self.gutter.map_or(0, |gutter| gutter.depth);
        let at = markdown
            .gutters
            .partition_point(|gutter| gutter.range.start.get() <= line);
        // A lazy line shows fewer `>`; the quote's lines above it hold one that shows them all.
        let source = markdown.gutters[..at]
            .iter()
            .rev()
            .find(|gutter| gutter.quotes.len() >= depth);
        let mut prefix = Written::quotes(source, text, depth);
        if let Some(indent) = indent {
            prefix.pad_to(indent);
        }
        self.push_inner(&mut prefix);
        prefix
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

    /// Whether it has only blanks past its quote part.
    fn is_blank(&self) -> bool {
        self.is_blank_past(self.quote_end())
    }

    /// Whether it has only blanks past `at`, a byte on it.
    fn is_blank_past(&self, at: usize) -> bool {
        blanks(&self.doc.text[at..self.range.end]) == self.range.end - at
    }

    /// The first byte of its text past its quoted start and the blanks after it; its end when it
    /// has none.
    fn typed_start(&self) -> usize {
        let start = self.quoted_start();
        start + blanks(&self.doc.text[start..self.range.end])
    }

    /// The end of its text before `caret`, without the blanks before `caret`; its quoted start when
    /// it has none.
    fn typed_end(&self, caret: usize) -> usize {
        let start = self.quoted_start();
        start
            + self.doc.text[start..caret]
                .trim_end_matches([' ', '\t'])
                .len()
    }

    /// Whether it continues the paragraph above only by laziness: no item opens on it, and it
    /// shows fewer `>` than it is in, past its quote part or its item part, or is indented less than
    /// its holder's content.
    fn is_lazy(&self) -> bool {
        let gutter = self.gutter;
        let marked = gutter
            .and_then(|gutter| gutter.item.as_ref())
            .is_some_and(|item| item.marked);
        !marked
            && !self.is_blank()
            && (gutter.is_some_and(|gutter| gutter.quotes.len() < gutter.depth)
                || self.shows_fewer_inner()
                || self
                    .holder()
                    .is_some_and(|at| self.indent(self.lead_end()) < self.doc.content_indent(at)))
    }

    /// Its container prefix to `indent` in place of its leading blanks and the inner `>`s it shows,
    /// when it is lazy, which a blank line above would end (D2, rules 2, 6 and 8).
    fn lazy_prefix(&self, indent: Option<Indent>) -> Option<Hunk> {
        self.is_lazy().then(|| {
            let prefix = self.container_prefix(indent).into_string();
            let from = self.quoted_start().max(self.lead_end());
            let end = from + blanks(&self.doc.text[from..self.range.end]);
            hunk(self.range.start..end, prefix)
        })
    }
}

fn is_blank(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t')
}

/// The length of `text`'s leading blanks.
fn blanks(text: &str) -> usize {
    text.bytes().take_while(|&byte| is_blank(byte)).count()
}

mod backspace;
mod check;
mod columns;
mod indent;
mod inner;
mod newline;
mod plans;
mod renumber;
mod shift;

#[cfg(test)]
mod notes;
#[cfg(test)]
mod oracle;
#[cfg(test)]
mod tests;
