//! The quotes that open inside a line's gutter holder, past its content column: no gutter counts
//! them, so a line reads them from `Structure::quotes` (list editing spec, D2).

use std::ops::Range;

use inkra_text::ByteOffset;

use super::Line;
use crate::gutters::{InnerWalk, Written};
use crate::items::marker_end;
use crate::spans::line_start;

impl<'a> Line<'a> {
    /// How many quotes that open inside its innermost gutter holder hold it, one opening among the
    /// `>`s it shows included: no gutter counts them.
    pub(super) fn inner_quotes(&self) -> usize {
        let last = self
            .inner_markers()
            .last()
            .map_or(self.range.start, |(at, _)| at);
        let last = ByteOffset::new(last);
        let line = ByteOffset::new(self.range.start);
        self.quotes_in_holder()
            .iter()
            .take_while(|quote| quote.start <= last)
            .filter(|quote| quote.end >= line)
            .count()
    }

    /// The quotes that open inside its innermost gutter holder's content, in start order.
    fn quotes_in_holder(&self) -> &'a [Range<ByteOffset>] {
        let doc = self.doc;
        let quotes = &doc.markdown.structure.quotes;
        let Some(holder) = self.holder() else {
            return &[];
        };
        let marker = doc.markdown.structure.items[holder].marker.get();
        let content = ByteOffset::new(doc.line_at(marker).text_start());
        &quotes[quotes.partition_point(|quote| quote.start < content)..]
    }

    /// The `>`s of the quotes inside its holder's content that it shows, each with the byte past
    /// its blank, as pulldown-cmark reads them.
    pub(super) fn inner_markers(&self) -> impl Iterator<Item = (usize, usize)> + use<'a> {
        let text = self.doc.text;
        self.inner_walk()
            .into_iter()
            .flat_map(move |walk| walk.marks(text))
    }

    /// The walk to its inner `>`s, when an item opens on it or holds it.
    fn inner_walk(&self) -> Option<InnerWalk> {
        let doc = self.doc;
        let item = self.item();
        let content = doc.content_indent(item.or_else(|| self.holder())?);
        let items = &doc.markdown.structure.items;
        let line = ByteOffset::new(self.range.start);
        let open = self
            .quotes_in_holder()
            .iter()
            .take_while(|quote| quote.start < line)
            .filter(|quote| quote.end >= line)
            .count();
        Some(InnerWalk {
            line: self.range.clone(),
            quotes: self.gutter.map_or(0, |gutter| gutter.depth),
            marker_end: item.map(|at| marker_end(doc.text, items[at].marker.get())),
            content,
            open,
        })
    }

    /// Its inner quotes' `>`s as the nearest line at or above it in its holder that shows them all
    /// reads them, written next in `prefix`.
    pub(super) fn push_inner(&self, prefix: &mut Written) {
        let quotes = self.inner_quotes();
        let (Some(last), Some(holder)) = (quotes.checked_sub(1), self.holder()) else {
            return;
        };
        let doc = self.doc;
        let first = line_start(doc.text, doc.markdown.structure.items[holder].marker.get());
        let starts = std::iter::successors(Some(self.range.start), |&start| {
            start.checked_sub(1).map(|end| line_start(doc.text, end))
        })
        .take_while(|&start| start >= first);
        let source = starts
            .map(|start| doc.line_at(start))
            .find(|line| line.inner_markers().nth(last).is_some());
        if let Some(walk) = source.and_then(|source| source.inner_walk()) {
            walk.write(doc.text, quotes, prefix);
        }
    }

    /// The first byte past its text start and the `>`s of its inner quotes it shows, each with the
    /// blank after it: where `↩` reads its text from. A lazy line shows fewer.
    pub(super) fn quoted_start(&self) -> usize {
        self.inner_markers()
            .take(self.inner_quotes())
            .last()
            .map_or(self.text_start(), |(_, end)| end)
    }
}

#[cfg(test)]
mod tests;
