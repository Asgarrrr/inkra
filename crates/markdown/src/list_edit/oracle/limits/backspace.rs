//! The known limits where `⌫` refuses a candidate P0a accepts, each as the oracle reads its cause
//! (list editing spec, Known limits, L3').

use std::ops::Range;

use pulldown_cmark::{Event, Parser, Tag};

use super::super::{
    Read, caret_item, containers, is_empty_item, is_fallback_line, line_end, line_start, oracle,
    parent, previous_sibling, subtree, text_starts,
};
use super::{
    Block, Limit, bare, blocks, ends_open, fenced, first_line_from, is_bare, last_byte,
    last_line_before, line_kind,
};
use crate::cmark::options;

/// What `⌫` at `at` removes.
pub(in crate::list_edit) enum Removes {
    /// No item opens on the caret's line.
    NoItem,
    /// Markup that leaves the items: a fallback item's marker, or a task's box.
    Markup,
    /// The item that opens on the caret's line.
    Item(usize),
}

/// What `⌫` at `at` of `text`, whose items are `items`, removes.
pub(in crate::list_edit) fn removed(text: &str, items: &[Read], at: usize) -> Removes {
    let line = line_start(text, at);
    if is_fallback_line(text, items, (&blocks(text), &text_starts(text)), line) {
        return Removes::Markup;
    }
    let Some(item) = caret_item(text, items, line)
        .filter(|&item| line_start(text, items[item].marker) == line && items[item].marker <= at)
    else {
        return Removes::NoItem;
    };
    if !is_empty_item(text, items, item) && text[items[item].marker..at].contains('[') {
        return Removes::Markup;
    }
    Removes::Item(item)
}

/// The known limit `⌫` at byte `at` of `text` meets, when it meets one.
pub(super) fn known_limit(text: &str, at: usize) -> Option<Limit> {
    let (items, _) = oracle(text);
    let blocks = blocks(text);
    let line = line_start(text, at);
    if is_fallback_line(text, &items, (&blocks, &text_starts(text)), line) {
        return text_below(text, &items, &blocks, line).then_some(Limit::TextAroundFallback);
    }
    let Removes::Item(item) = removed(text, &items, at) else {
        return None;
    };
    let past = past_block(text, &items, item);
    let first = previous_sibling(&items, item).is_none();
    [
        (
            Limit::EmptyUnderParagraph,
            empty_under_text(text, &items, &blocks, item),
        ),
        (
            Limit::OpenBlockAbove,
            first && past.is_some_and(|next| ends_open(text, &items, &blocks, item, next)),
        ),
        (
            Limit::UnjudgedLine,
            shifts(text, &items, item) && unjudged_held(text, &items, (item, line), past),
        ),
        (
            Limit::IndentedCodeJoins,
            past.is_some_and(|next| code_joins(text, &blocks, next)),
        ),
    ]
    .into_iter()
    .find_map(|(limit, holds)| holds.then_some(limit))
}

/// Whether the line right below the fallback line starting at `line`, which lies under text, is
/// text in the same quotes that no item opens on: a paragraph line, or a setext heading's text.
fn text_below(text: &str, items: &[Read], blocks: &[(Range<usize>, Block)], line: usize) -> bool {
    let below = line_end(text, line) + 1;
    let text_line = || match line_kind(text, blocks, below) {
        Some(Block::Paragraph) => true,
        Some(Block::Heading) => !bare(text, below).starts_with('#'),
        _ => false,
    };
    below < text.len()
        && !items
            .iter()
            .any(|item| line_start(text, item.marker) == below)
        && text_line()
        && containers(text, below).0 == containers(text, line).0
}

/// Whether removing `at`, which has no previous sibling to take its lines, leaves the first item
/// past its block, a bare marker at its depth, right under a paragraph line of `at`'s.
fn empty_under_text(
    text: &str,
    items: &[Read],
    blocks: &[(Range<usize>, Block)],
    at: usize,
) -> bool {
    let Some(next) = items.get(subtree(items, at).end) else {
        return false;
    };
    let line = line_start(text, next.marker);
    let Some(above) = line.checked_sub(1).map(|end| line_start(text, end)) else {
        return false;
    };
    previous_sibling(items, at).is_none()
        && next.depth == items[at].depth
        && is_bare(text, next.marker)
        && line_kind(text, blocks, above) == Some(Block::Paragraph)
        && caret_item(text, items, above) == Some(at)
}

/// The first non-blank line past item `at`'s block, inside its parent's.
fn past_block(text: &str, items: &[Read], at: usize) -> Option<usize> {
    let end = subtree(items, at).fold(0, |far, item| far.max(items[item].end));
    let bound = parent(items, at).map_or(text.len(), |parent| items[parent].end);
    (end < text.len())
        .then(|| first_line_from(text, line_start(text, end)))
        .flatten()
        .filter(|&line| line < bound.min(text.len()))
}

/// Whether rule 3 moves item `at`'s held lines: no previous sibling takes them at its own content
/// column, and `at` is no empty item on the note's first line, whose lines stay.
fn shifts(text: &str, items: &[Read], at: usize) -> bool {
    let column = content_column(text, items, at);
    let stays = line_start(text, items[at].marker) == 0 && is_empty_item(text, items, at);
    !stays
        && previous_sibling(items, at)
            .is_none_or(|heir| content_column(text, items, heir) != column)
}

/// The column item `at`'s content starts at: past its marker and the blanks after it, or one past
/// its marker when none or more than four columns of blanks follow it.
fn content_column(text: &str, items: &[Read], at: usize) -> usize {
    let marker = items[at].marker;
    let line = &text[marker..line_end(text, marker)];
    let width = line.find([' ', '\t']).unwrap_or(line.len());
    let rest = &line[width..];
    let start = marker + line.len() - rest.trim_start_matches([' ', '\t']).len();
    let (after, column) = (column(text, marker + width), column(text, start));
    if start == marker + line.len() || column - after > 4 {
        after + 1
    } else {
        column
    }
}

/// The column byte `at` lies at on its line, a tab running to the next multiple of four.
fn column(text: &str, at: usize) -> usize {
    text[line_start(text, at)..at].chars().fold(0, |column, c| {
        if c == '\t' {
            column / 4 * 4 + 4
        } else {
            column + 1
        }
    })
}

/// Whether a line below the caret's, starting at `caret`, that item `at`'s moved lines hold or can
/// take in has no text P0a judges: blanks and `>`s alone, a tab among them, or past its `>`s a bare
/// marker, read alone, on a line where no item opens. Those lines run to `past`, or with none to
/// the end of `at`'s parent.
fn unjudged_held(
    text: &str,
    items: &[Read],
    (at, caret): (usize, usize),
    past: Option<usize>,
) -> bool {
    // Item ends count the `\n` the oracle appends to parse.
    let bound = parent(items, at).map_or(text.len() + 1, |parent| items[parent].end);
    let starts = text[caret..]
        .match_indices('\n')
        .map(|(at, _)| caret + at + 1)
        .take_while(|&line| {
            line < text.len() && past.map_or(line_end(text, line) < bound, |past| line <= past)
        });
    starts.into_iter().any(|line| {
        let whole = &text[line..line_end(text, line)];
        let rest = whole.trim_start_matches([' ', '\t', '>']);
        let lead = &whole[..whole.len() - rest.len()];
        let opens = items
            .iter()
            .any(|item| line_start(text, item.marker) == line);
        lead.contains('>')
            && (rest.trim().is_empty() && lead.contains('\t')
                || !opens && is_bare(text, line + lead.len()) && opens_item(rest))
    })
}

/// Whether the line starting at `next` and the last non-blank line above it are both indented code.
fn code_joins(text: &str, blocks: &[(Range<usize>, Block)], next: usize) -> bool {
    let indented = |line: usize| {
        last_byte(text, line)
            .and_then(|at| blocks.iter().find(|(range, _)| range.contains(&at)))
            .is_some_and(|(range, block)| *block == Block::Code && !fenced(text, range))
    };
    last_line_before(text, next).is_some_and(indented) && indented(next)
}

/// Whether `rest`, read alone, opens an item.
fn opens_item(rest: &str) -> bool {
    Parser::new_ext(&format!("{rest}\n"), options())
        .any(|event| matches!(event, Event::Start(Tag::Item)))
}
