//! A gutter's conceals, the cut of every span around its quote part, and the atom a caret snaps
//! past (markdown blocks spec, D1; task boxes spec, D2).

use inkra_text::{Bias, ByteOffset};

use crate::items::gutter::Gutter;
use crate::spans::push;
use crate::{Conceal, Markdown, Span, Styles};

pub(crate) use crate::items::columns::{Indent, InnerWalk, Written};

impl Markdown {
    /// `offset`, or an atom's edge when it lies inside one: its start, the end of the line before,
    /// for `Bias::Left`, and its text start for `Bias::Right`. An atom is an item part with no
    /// mark that holds a blank; its inside runs from the `\n` before it through its quote part
    /// and its blanks (D2).
    #[must_use]
    pub fn snap(&self, offset: ByteOffset, bias: Bias) -> ByteOffset {
        // The one gutter whose line can hold `offset` inside: the last starting at or before it.
        let at = self
            .gutters
            .partition_point(|gutter| gutter.range.start <= offset);
        let Some(gutter) = at.checked_sub(1).map(|at| &self.gutters[at]) else {
            return offset;
        };
        let atom = gutter
            .item
            .as_ref()
            .is_some_and(|item| !item.marked && item.start < gutter.range.end);
        if !atom || offset >= gutter.range.end {
            return offset;
        }
        // An atom's line is never the first: a marker line holds it.
        let edge = gutter.range.start - 1;
        match bias {
            Bias::Left => edge,
            Bias::Right => gutter.range.end,
        }
    }
}

/// One conceal per `>`, all with the element from the gutter's start through its last `>`, so a
/// line's `>`s reveal together and a caret after the last one's space reveals none. An item part's
/// conceal follows, so the two parts reveal apart: its element and marker run through its last
/// mark. A part with no mark has none, as blanks show nothing to reveal (D2).
pub(crate) fn gutter_conceals<'g>(
    text: &'g str,
    gutters: &'g [Gutter],
) -> impl Iterator<Item = Conceal> + 'g {
    gutters.iter().flat_map(move |gutter| {
        let last = gutter
            .quotes
            .last()
            .map_or(gutter.range.start, |&last| last + 1);
        let element = gutter.range.start..last;
        let quotes = gutter.quotes.iter().map(move |&quote| Conceal {
            element: element.clone(),
            marker: quote..quote + 1,
            replacement: "",
        });
        let item = gutter.item.as_ref().filter(|item| item.marked).map(|item| {
            let part = &text[item.start.get()..gutter.range.end.get()];
            let end = item.start + part.trim_end_matches([' ', '\t']).len();
            Conceal {
                element: item.start..end,
                marker: item.start..end,
                replacement: "",
            }
        });
        quotes.chain(item)
    })
}

/// A gutter's quote part is styled by the gutter alone: every span is cut around it, whatever
/// element emitted it. A leading quote's styles are `QUOTE`, its ancestors being quotes. An item
/// part keeps its gap style; no inline element crosses an item's start (S3 correction 11).
pub(crate) fn cut(text: &str, spans: &mut Vec<Span>, gutters: &[Gutter]) {
    // A gutter span must stay on one line, as every span does.
    debug_assert!(
        gutters
            .iter()
            .all(|gutter| !text[gutter.range.start.get()..gutter.range.end.get()].contains('\n')),
        "a gutter crosses a line"
    );
    // A lazy line or an item outside a quote has no quote part; a note with none keeps its spans.
    let mut gutters = gutters
        .iter()
        .map(|gutter| gutter.range.start.get()..gutter.quote_end().get())
        .filter(|part| !part.is_empty())
        .peekable();
    if gutters.peek().is_none() {
        return;
    }
    let marker = Styles::QUOTE | Styles::MARKER;
    // Everything before this byte is a gutter's or already re-emitted.
    let mut cut = 0;
    for span in std::mem::take(spans) {
        let range = span.range.start.get()..span.range.end.get();
        while let Some(gutter) = gutters.next_if(|gutter| gutter.start < range.end) {
            push(spans, range.start.max(cut)..gutter.start, span.styles);
            cut = gutter.end;
            push(spans, gutter, marker);
        }
        push(spans, range.start.max(cut)..range.end, span.styles);
    }
    for gutter in gutters {
        push(spans, gutter, marker);
    }
}
