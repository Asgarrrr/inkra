//! Condition 2: the result's quotes are the old ones mapped and the plan's, each nested as deep
//! as before (list editing spec, D10). It reads the quotes that open in the window.

use std::ops::Range;

use inkra_text::ByteOffset;

use super::cursors::{Below, span};
use super::{Check, lines};
use crate::list_edit::{Doc, Line};
use crate::spans::{line_end, line_start};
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

    /// A quote's nesting: the quotes that hold its line's text, leading or opened in an item's
    /// text, less those that open past it on its line.
    fn of(&mut self, quote: usize) -> usize {
        let text = self.doc.text;
        let range = line_start(text, quote)..line_end(text, quote);
        let gutter = self
            .gutters
            .first_from(range.start)
            .filter(|gutter| gutter.range.start.get() == range.start);
        let quotes = &self.doc.markdown.structure.quotes;
        let past = quotes.partition_point(|at| at.start.get() <= quote);
        let later = quotes[past..]
            .iter()
            .take_while(|at| range.contains(&at.start.get()))
            .count();
        lines::quotes(&Line::new(self.doc, range, gutter)).saturating_sub(later)
    }
}
