//! The oracle: each item, leading quote and leaf block as a pulldown-cmark pass of its own reads
//! them. It shares no reading with the judge: no parse, no structure, no span helper.

use std::ops::Range;

use pulldown_cmark::{Event, Parser, Tag};

use crate::ListEdit;
use crate::cmark::options;
use crate::testing::landing;

mod leaves;
mod limits;
mod numbers;
mod regular;
mod relaxed;

pub(super) use leaves::{
    blocks, caret_text, is_fallback_line, kinds_kept, text_kind_kept, text_starts,
};
pub(super) use limits::{Key, Limit, Removes, known_limit, removed};
pub(super) use numbers::numbered;
use numbers::{Number, number_at};
pub(super) use regular::{regular, unpadded};
pub(super) use relaxed::{holders_kept, meant_held, opens_fallback, read_in, relaxed, required};

/// The start of the line holding `at`.
fn line_start(text: &str, at: usize) -> usize {
    text[..at].rfind('\n').map_or(0, |newline| newline + 1)
}

/// The end of the line holding `at`, before its `\n`.
fn line_end(text: &str, at: usize) -> usize {
    text[at..].find('\n').map_or(text.len(), |len| at + len)
}

/// The start of each line of `text`.
fn line_starts(text: &str) -> impl Iterator<Item = usize> + '_ {
    std::iter::once(0).chain(text.match_indices('\n').map(|(at, _)| at + 1))
}

/// Whether `line` holds nothing past its blanks and `>`s.
fn is_blank_line(line: &str) -> bool {
    line.trim_matches([' ', '\t', '>']).is_empty()
}

/// An item as the oracle reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Read {
    pub(super) marker: usize,
    pub(super) end: usize,
    /// Its item ancestors.
    pub(super) depth: usize,
    /// Its list's index, in document order.
    pub(super) list: usize,
    /// Whether its ancestors are leading quotes, gutter items and their lists.
    pub(super) gutter: bool,
    /// The innermost quote it is in, leading or not, by its start.
    pub(super) quote: Option<usize>,
    /// Its number, when ordered.
    pub(super) number: Option<Number>,
}

/// Each item, and each quote's range, leading or not, by a pulldown-cmark pass of its own.
pub(super) fn oracle(text: &str) -> (Vec<Read>, Vec<Range<usize>>) {
    let text = format!("{text}\n");
    // Each open element: its tag kind, whether it is in the gutter, its list's index, whether it
    // is a leading quote, and the innermost quote it is or is in.
    let mut open: Vec<(u8, bool, usize, bool, Option<usize>)> = Vec::new();
    let (mut items, mut quotes, mut lists) = (Vec::new(), Vec::new(), 0);
    for (event, range) in Parser::new_ext(&text, options()).into_offset_iter() {
        match event {
            Event::Start(tag) => {
                let parent = open.last().copied();
                let (leading, gutter) = placed(container(&tag), parent.map(|p| (p.3, p.1)));
                let list = match tag {
                    Tag::List(_) => {
                        lists += 1;
                        lists - 1
                    }
                    _ => parent.map_or(0, |p| p.2),
                };
                let quote = parent.and_then(|p| p.4);
                if matches!(tag, Tag::Item) {
                    let marker = marker_at(&text, range.start);
                    items.push(Read {
                        marker,
                        end: range.end,
                        depth: open.iter().filter(|element| element.0 == 1).count(),
                        list,
                        gutter,
                        quote,
                        number: number_at(&text, marker),
                    });
                }
                if matches!(tag, Tag::BlockQuote(_)) {
                    quotes.push(range.clone());
                }
                let kind = u8::from(matches!(tag, Tag::Item));
                let quote = matches!(tag, Tag::BlockQuote(_))
                    .then_some(range.start)
                    .or(quote);
                open.push((kind, gutter, list, leading, quote));
            }
            Event::End(_) => {
                open.pop();
            }
            _ => {}
        }
    }
    (items, quotes)
}

/// An item's marker: its range's start past the blanks, line endings and `>`s pulldown-cmark
/// puts before it.
fn marker_at(text: &str, start: usize) -> usize {
    let skip = text.as_bytes()[start..]
        .iter()
        .take_while(|b| b" \t\n>".contains(b))
        .count();
    start + skip
}

/// A container the gutter rule reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Container {
    Quote,
    List,
    Item,
}

fn container(tag: &Tag<'_>) -> Option<Container> {
    match tag {
        Tag::BlockQuote(_) => Some(Container::Quote),
        Tag::List(_) => Some(Container::List),
        Tag::Item => Some(Container::Item),
        _ => None,
    }
}

/// Whether a container leads, as a quote, and whether it is in the gutter, leading or listed,
/// under a parent with those two flags: a quote leads under leading quotes alone, and a list or an
/// item is listed under gutter containers alone.
pub(super) fn placed(container: Option<Container>, parent: Option<(bool, bool)>) -> (bool, bool) {
    let leading = container == Some(Container::Quote) && parent.is_none_or(|(leading, _)| leading);
    let listed = matches!(container, Some(Container::List | Container::Item))
        && parent.is_none_or(|(_, gutter)| gutter);
    (leading, leading || listed)
}

/// Each quote, list and item, in document order: its kind, its start, an item's at its marker, and
/// its end.
pub(super) fn containers_in(text: &str) -> Vec<(Container, usize, usize)> {
    let text = format!("{text}\n");
    let mut out = Vec::new();
    for (event, range) in Parser::new_ext(&text, options()).into_offset_iter() {
        let Event::Start(tag) = event else {
            continue;
        };
        let Some(kind) = container(&tag) else {
            continue;
        };
        let start = if kind == Container::Item {
            marker_at(&text, range.start)
        } else {
            range.start
        };
        out.push((kind, start, range.end));
    }
    out
}

/// The quotes, leading or not, and the gutter items holding the line starting at `line`, or
/// opening on it.
pub(super) fn containers(text: &str, line: usize) -> (usize, usize) {
    let (items, quotes) = oracle(text);
    let inside = quotes
        .iter()
        .filter(|quote| line_start(text, quote.start) <= line && line < quote.end)
        .count();
    let held = items
        .iter()
        .filter(|item| item.gutter && line_start(text, item.marker) <= line && line < item.end)
        .count();
    (inside, held)
}

/// A list no item of the old text is in.
pub(super) const FRESH: usize = usize::MAX;

/// The item a command acts on for the line starting at `line`: the innermost gutter item opening
/// on it, else its holder: the last item whose marker lies before it, walked up through its parents
/// until a gutter item ends past it (D1).
pub(super) fn caret_item(text: &str, items: &[Read], line: usize) -> Option<usize> {
    let opening = items
        .iter()
        .rposition(|item| item.gutter && line_start(text, item.marker) == line);
    opening.or_else(|| {
        let mut at = items.iter().rposition(|item| item.marker < line)?;
        while !(items[at].gutter && line < block_end(text, &items[at])) {
            at = parent(items, at)?;
        }
        Some(at)
    })
}

/// Where `item`'s block ends: its range's end without its last line ending (D1).
fn block_end(text: &str, item: &Read) -> usize {
    // The `\n` the oracle appends to parse is not the note's, so no range runs past the text.
    let end = item.end.min(text.len());
    end - usize::from(text[..end].ends_with('\n'))
}

/// The nearest item above `at` one level up.
pub(super) fn parent(items: &[Read], at: usize) -> Option<usize> {
    let depth = items[at].depth.checked_sub(1)?;
    items[..at].iter().rposition(|item| item.depth == depth)
}

/// The nearest item above `at` in its list.
pub(super) fn previous_sibling(items: &[Read], at: usize) -> Option<usize> {
    items[..at]
        .iter()
        .rposition(|item| item.list == items[at].list)
}

/// `at` and its descendants, as indices.
pub(super) fn subtree(items: &[Read], at: usize) -> Range<usize> {
    let depth = items[at].depth;
    let count = items[at + 1..]
        .iter()
        .take_while(|item| item.depth > depth)
        .count();
    at..at + 1 + count
}

/// The items `⇥` means for `at`: it and its descendants one level down, it in the list its new
/// parent's last child ends that parent's block with, else in a list of its own (D4). `None` when
/// it has no previous sibling.
pub(super) fn indented(text: &str, items: &[Read], at: usize) -> Option<Vec<Read>> {
    let parent = previous_sibling(items, at)?;
    let joins = last_child(text, items, parent);
    let mut want = items.to_vec();
    for item in &mut want[subtree(items, at)] {
        item.depth += 1;
    }
    want[at].list = joins.map_or(FRESH, |child| items[child].list);
    Some(want)
}

/// Whether only blank lines follow `child`'s block in `parent`'s.
fn ends_block(text: &str, items: &[Read], child: usize, parent: usize) -> bool {
    let end = items[parent].end.min(text.len());
    // An item an earlier step nested under `child` ends past `child`'s own, older end.
    let child_end = subtree(items, child).fold(0, |far, at| far.max(items[at].end));
    text[child_end.min(end)..end]
        .trim_matches([' ', '\t', '\n', '>'])
        .is_empty()
}

/// The child list `at`'s block ends with, by its last child, when that list is in `at`'s quote.
fn last_child(text: &str, items: &[Read], at: usize) -> Option<usize> {
    let depth = items[at].depth + 1;
    subtree(items, at)
        .rev()
        .find(|&child| items[child].depth == depth)
        .filter(|&child| {
            items[child].quote == items[at].quote && ends_block(text, items, child, at)
        })
}

/// The items `⇧⇥` means for `at`: it and its descendants one level up in its parent's list. The
/// siblings below it, or a list of its parent's right below it, become its children, each list
/// with its own kind (D4, amendment 3, the owner's decision of 2026-11-25). `None` when it has no
/// parent.
pub(super) fn outdented(text: &str, items: &[Read], at: usize) -> Option<Vec<Read>> {
    let parent = parent(items, at)?;
    let mut want = items.to_vec();
    let subtree = subtree(items, at);
    for item in &mut want[subtree.clone()] {
        item.depth -= 1;
    }
    want[at].list = items[parent].list;
    let below = subtree.end;
    let list = items.get(below).and_then(|item| {
        let line = line_start(text, item.marker);
        let right_below = !text[line_start(text, line.saturating_sub(1))..line]
            .trim_matches([' ', '\t', '\n', '>'])
            .is_empty();
        (item.depth == items[at].depth && (item.list == items[at].list || right_below))
            .then_some(item.list)
    });
    // Its own siblings below start a list of their own; a list of its parent's keeps its own.
    if list == Some(items[at].list) {
        for item in want[below..]
            .iter_mut()
            .filter(|item| item.list == items[at].list)
        {
            item.list = FRESH;
        }
    }
    // Two of its child lists, one right after the other, of one kind and in one quote, merge, as any
    // two do: a renumbered adopted sibling writes its number, so its list shows (R1).
    let depth = items[at].depth;
    let children: Vec<usize> = (at + 1..items.len())
        .take_while(|&next| want[next].depth >= depth)
        .filter(|&next| want[next].depth == depth)
        .collect();
    for pair in children.windows(2) {
        let (above, next) = (pair[0], pair[1]);
        let line = line_start(text, items[next].marker);
        let adjacent = text[items[above].end.min(line)..line]
            .trim_matches([' ', '\t', '\n', '>'])
            .is_empty();
        let (from, to) = (want[next].list, want[above].list);
        if from != to
            && adjacent
            && items[next].quote == items[above].quote
            && kind(text, items[next].marker) == kind(text, items[above].marker)
        {
            for item in &mut want[next..] {
                if item.list == from {
                    item.list = to;
                }
            }
        }
    }
    Some(want)
}

/// A marker's kind as a list continues it: its bullet, or the delimiter after its digits.
fn kind(text: &str, marker: usize) -> Option<u8> {
    text.bytes()
        .skip(marker)
        .find(|byte| !byte.is_ascii_digit())
}

/// Whether `at` is an empty item above a blank line: it ends at the blank line, and cannot hold
/// the siblings it adopts past it (Known limits).
pub(super) fn empty_above_blank(text: &str, items: &[Read], at: usize) -> bool {
    let end = line_end(text, items[at].marker);
    let below = text
        .get(end + 1..)
        .map(|below| &below[..line_end(below, 0)]);
    is_empty_item(text, items, at) && below.is_some_and(is_blank_line)
}

/// Whether every quote of `text` the edit does not delete still opens in `new`, as deep.
pub(super) fn quotes_kept(text: &str, edit: &ListEdit, new: &str) -> Result<(), String> {
    let (_, old_quotes) = oracle(text);
    let (_, new_quotes) = oracle(new);
    let deleted = |at: usize| {
        edit.hunks
            .iter()
            .any(|hunk| (hunk.range.start.get()..hunk.range.end.get()).contains(&at))
    };
    // A quote's nesting: the quotes holding its opener, itself included.
    let level = |quotes: &[Range<usize>], at: usize| {
        quotes.iter().filter(|quote| quote.contains(&at)).count()
    };
    for quote in old_quotes.iter().filter(|quote| !deleted(quote.start)) {
        let (to, nesting) = (landing(edit, quote.start), level(&old_quotes, quote.start));
        if !new_quotes
            .iter()
            .any(|new| new.start == to && level(&new_quotes, new.start) == nesting)
        {
            return Err(format!(
                "quote at {} lost: {text:?} gave {new:?}",
                quote.start
            ));
        }
    }
    Ok(())
}

/// Whether an item opens on the line starting at `line`, and the line holds nothing past its
/// innermost marker and its box.
pub(super) fn is_empty_marker(text: &str, items: &[Read], line: usize) -> bool {
    items
        .iter()
        .rposition(|item| line_start(text, item.marker) == line)
        .is_some_and(|at| is_empty_item(text, items, at))
}

/// Whether `at`'s marker line holds nothing past its marker and its box.
pub(super) fn is_empty_item(text: &str, items: &[Read], at: usize) -> bool {
    let marker = items[at].marker;
    let rest = text[marker..line_end(text, marker)]
        .trim_start_matches(|c: char| !c.is_ascii_whitespace())
        .trim();
    ["[ ]", "[x]"]
        .iter()
        .find_map(|task| rest.strip_prefix(task))
        .unwrap_or(rest)
        .trim()
        .is_empty()
}

#[cfg(test)]
mod tests;
