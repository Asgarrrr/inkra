//! The known limits where `⇥` and `⇧⇥` refuse, as the oracle reads them (list editing spec, Known
//! limits): P0b lets a key refuse only on one of them.

use std::ops::Range;

use super::leaves::{Block, blocks, line_kind};
use super::{Read, is_empty_marker, is_fallback_line, line_end, line_start};

/// Whether the line starting at `line` is an empty marker line, an item's or a fallback one, right
/// under a paragraph line and above a non-blank line. Read as an empty item, it holds no lazy line;
/// read as paragraph text, it lets the line below go on with the paragraph (D8).
pub(in crate::list_edit) fn empty_between_text(text: &str, items: &[Read], line: usize) -> bool {
    let Some(above) = line.checked_sub(1).map(|end| line_start(text, end)) else {
        return false;
    };
    let below = text.get(line_end(text, line) + 1..).is_some_and(|below| {
        !below[..line_end(below, 0)]
            .trim_matches([' ', '\t', '>'])
            .is_empty()
    });
    let blocks = blocks(text);
    below
        && line_kind(text, &blocks, above) == Some(Block::Paragraph)
        && (is_empty_marker(text, items, line) || is_fallback_line(text, items, &blocks, line))
}

/// Whether item `at`'s block ends in a quote right above one that opens past it: once `⇧⇥` makes
/// the siblings below its children, the two quotes merge.
pub(in crate::list_edit) fn quote_above_quote(
    text: &str,
    items: &[Read],
    quotes: &[Range<usize>],
    at: usize,
) -> bool {
    let item = items[at];
    let next = line_start(text, item.end.min(text.len()));
    let ends_in_quote = quotes
        .iter()
        .any(|quote| quote.start > item.marker && quote.end == item.end);
    ends_in_quote
        && next >= item.end
        && quotes
            .iter()
            .any(|quote| line_start(text, quote.start) == next)
}
