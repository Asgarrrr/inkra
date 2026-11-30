//! The quotes that open inside a line's gutter holder, past its content column: no gutter counts
//! them, so a line reads them from `Structure::quotes` (list editing spec, D2).

use inkra_text::ByteOffset;

use super::{Line, is_blank};
use crate::spans::line_start;

impl<'a> Line<'a> {
    /// How many quotes that open inside its innermost gutter holder hold it, one opening among the
    /// `>`s it shows included: no gutter counts them.
    pub(super) fn inner_quotes(&self) -> usize {
        let Some(holder) = self.holder() else {
            return 0;
        };
        let doc = self.doc;
        let quotes = &doc.markdown.structure.quotes;
        let marker = doc.markdown.structure.items[holder].marker.get();
        let content = ByteOffset::new(doc.line_at(marker).text_start());
        let last = ByteOffset::new(self.inner_markers().last().unwrap_or(self.range.start));
        let line = ByteOffset::new(self.range.start);
        let inside = quotes.partition_point(|quote| quote.start < content)
            ..quotes.partition_point(|quote| quote.start <= last);
        quotes[inside]
            .iter()
            .filter(|quote| quote.end >= line)
            .count()
    }

    /// The `>`s past its text start, each where it stands, with the blank after it.
    pub(super) fn inner_markers(&self) -> impl Iterator<Item = usize> + use<'a> {
        let (text, start) = (self.doc.text, self.text_start());
        let run = text[start..self.range.end]
            .bytes()
            .take_while(|&byte| byte == b'>' || is_blank(byte));
        (start..)
            .zip(run)
            .filter_map(|(at, byte)| (byte == b'>').then_some(at))
    }

    /// Its inner quotes' `>`s as the nearest line at or above it in its holder that shows them all
    /// writes them, from that line's text start, each with one space after it.
    pub(super) fn inner_prefix(&self) -> String {
        let quotes = self.inner_quotes();
        let (Some(last), Some(holder)) = (quotes.checked_sub(1), self.holder()) else {
            return String::new();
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
    /// blank after it: where `↩` reads its text from. A lazy line shows fewer.
    pub(super) fn quoted_start(&self) -> usize {
        self.inner_markers()
            .take(self.inner_quotes())
            .last()
            .map_or(self.text_start(), |quote| self.past_blank(quote))
    }

    /// The byte past the `>` at `quote` and the blank after it, on the line.
    fn past_blank(&self, quote: usize) -> usize {
        let blank = self.doc.text.as_bytes()[quote + 1..self.range.end]
            .first()
            .is_some_and(|&byte| is_blank(byte));
        quote + 1 + usize::from(blank)
    }
}
