//! Condition 2: the result's quotes are the old ones mapped and the plan's, each nested as deep
//! as before (list editing spec, D10). It reads the quotes that open in the window.

use std::ops::Range;

use inkra_text::ByteOffset;

use super::Check;
use super::cursors::{Below, span};
use crate::list_edit::Doc;
use crate::spans::line_start;
use crate::splice::Map;

impl Check<'_> {
    /// Condition 2: the result's quote openers are the old ones mapped, less those a hunk
    /// replaces, each nested as deep as before, and the ones the plan opens.
    pub(super) fn quotes(&self) -> bool {
        let (old, new) = (self.old, self.new);
        let (old_quotes, new_quotes) = (
            &old.markdown.structure.quotes,
            &new.markdown.structure.quotes,
        );
        let key = |quote: &Range<ByteOffset>| quote.start.get();
        let (gone, opened) = (
            span(old_quotes, &self.window.old, key),
            span(new_quotes, &self.window.new, key),
        );
        let mut map = Map::new(self.hunks);
        let mut nested = Nesting::new(old, self.window.old.start);
        let mut expected: Vec<(usize, Option<usize>)> = old_quotes[gone]
            .iter()
            .map(|quote| quote.start.get())
            .filter_map(|quote| {
                if map.replaces(quote) {
                    None
                } else {
                    Some((map.at(quote), Some(nested.of(quote))))
                }
            })
            .collect();
        expected.extend(self.plan.opened.iter().map(|quote| (quote.get(), None)));
        expected.sort_by_key(|&(quote, _)| quote);
        let mut nesting = Nesting::new(new, self.window.new.start);
        let new_quotes = &new_quotes[opened];
        new_quotes.len() == expected.len()
            && new_quotes
                .iter()
                .zip(expected)
                .all(|(quote, (want, nested))| {
                    quote.start.get() == want
                        && nested.is_none_or(|nested| nesting.of(want) == nested)
                })
    }
}

/// A parse's quotes' nestings, asked at ascending openers.
struct Nesting<'a> {
    doc: Doc<'a>,
    gutters: Below<'a, crate::Gutter>,
}

impl<'a> Nesting<'a> {
    fn new(doc: Doc<'a>, from: usize) -> Self {
        Self {
            doc,
            gutters: Below::new(
                &doc.markdown.gutters,
                |gutter| gutter.range.start.get(),
                from,
            ),
        }
    }

    /// A quote's nesting: its `>`'s place among its line's leading `>`s, counted from 1; 0 for a
    /// quote that is no leading one.
    fn of(&mut self, quote: usize) -> usize {
        let line = line_start(self.doc.text, quote);
        self.gutters
            .first_from(line)
            .filter(|gutter| gutter.range.start.get() == line)
            .and_then(|gutter| gutter.quotes.iter().position(|&at| at.get() == quote))
            .map_or(0, |at| at + 1)
    }
}
