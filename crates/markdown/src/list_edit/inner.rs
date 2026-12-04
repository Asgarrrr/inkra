//! The quotes that open inside a line's gutter holder, past its content column: no gutter counts
//! them, so a line reads them from `Structure::quotes` (list editing spec, D2).

use std::ops::Range;

use inkra_text::ByteOffset;

use super::Line;
use crate::items::columns::{InnerWalk, Written};
use crate::items::marker_end;
use crate::spans::line_start;

/// What the walk to a line's inner `>`s reads, once per line.
pub(super) struct Inner {
    /// The quotes that open inside its innermost gutter holder and hold it.
    quotes: usize,
    /// The inner `>`s it shows; a lazy line shows fewer than hold it.
    shown: usize,
    /// The first byte past its text start and the inner `>`s it shows, each with its blank.
    quoted_start: usize,
    /// The walk, when an item opens on it or holds it.
    walk: Option<InnerWalk>,
}

impl<'a> Line<'a> {
    /// How many quotes that open inside its innermost gutter holder hold it, one opening among the
    /// `>`s it shows included: no gutter counts them.
    pub(super) fn inner_quotes(&self) -> usize {
        self.inner().quotes
    }

    /// The first byte past its text start and the `>`s of its inner quotes it shows, each with the
    /// blank after it: where `↩` reads its text from.
    pub(super) fn quoted_start(&self) -> usize {
        self.inner().quoted_start
    }

    /// Whether it shows fewer inner `>`s than quotes inside its holder hold it.
    pub(super) fn shows_fewer_inner(&self) -> bool {
        let inner = self.inner();
        inner.shown < inner.quotes
    }

    fn inner(&self) -> &Inner {
        self.inner.get_or_init(|| self.read_inner())
    }

    /// One walk to its inner `>`s; a line that shows none allocates nothing.
    fn read_inner(&self) -> Inner {
        let walk = self.inner_walk();
        let marks = || walk.iter().flat_map(InnerWalk::marks);
        let shown = marks().count();
        let line = ByteOffset::new(self.range.start);
        let last = ByteOffset::new(marks().next_back().map_or(self.range.start, |(at, _)| at));
        let quotes = self
            .quotes_in_holder()
            .iter()
            .take_while(|quote| quote.start <= last)
            .filter(|quote| quote.end >= line)
            .count();
        let read_through = quotes.min(shown).checked_sub(1);
        let quoted_start = read_through.and_then(|at| marks().nth(at));
        Inner {
            quotes,
            shown,
            quoted_start: quoted_start.map_or(self.text_start(), |(_, end)| end),
            walk,
        }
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

    /// The walk to its inner `>`s, when an item opens on it or holds it.
    fn inner_walk(&self) -> Option<InnerWalk> {
        let doc = self.doc;
        let item = self.item();
        let content = doc.content_indent(item.or_else(|| self.holder())?);
        let items = &doc.markdown.structure.items;
        let line = ByteOffset::new(self.range.start);
        let quotes = self.quotes_in_holder();
        // No such quote starts at a line's start (`no_holder_quote_starts_a_line`): one arm serves.
        let (Ok(above) | Err(above)) = quotes.binary_search_by_key(&line, |quote| quote.start);
        let open = quotes[..above]
            .iter()
            .filter(|quote| quote.end >= line)
            .count();
        Some(InnerWalk::new(
            doc.text,
            self.range.clone(),
            self.gutter.map_or(0, |gutter| gutter.depth),
            item.map(|at| marker_end(doc.text, items[at].marker.get())),
            content,
            open,
        ))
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
        let above = std::iter::successors(Some(self.range.start), |&start| {
            start.checked_sub(1).map(|end| line_start(doc.text, end))
        })
        .skip(1)
        .take_while(|&start| start >= first)
        .map(|start| Some(doc.line_at(start)));
        // `None` stands for this line, whose walk is already read.
        for line in std::iter::once(None).chain(above) {
            let inner = line.as_ref().unwrap_or(self).inner();
            if inner.shown > last {
                if let Some(walk) = &inner.walk {
                    walk.write(quotes, prefix);
                }
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests;
