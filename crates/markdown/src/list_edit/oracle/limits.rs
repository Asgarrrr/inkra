//! The known limits where `⇥`, `⇧⇥` and `↩` refuse, each as the oracle reads its cause (list
//! editing spec, Known limits): P0b lets a key refuse only on one of them.

use std::ops::Range;

use pulldown_cmark::{Event, Parser, Tag};

use super::leaves::{Block, blocks, last_byte, line_kind};
use super::{
    Read, caret_item, containers, empty_above_blank, empty_line_above_blank, is_empty_item,
    is_fallback_line, line_end, line_start, oracle, parent, previous_sibling, subtree,
};
use crate::cmark::options;

/// A key whose refusals P0b reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::list_edit) enum Key {
    Tab,
    ShiftTab,
    Enter,
}

/// A refusal the spec's Known limits name, one variant per entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::list_edit) enum Limit {
    /// An empty item above a blank line holds nothing past it, since the parse ends it there.
    EmptyAboveBlank,
    /// An empty item a move leaves right under a paragraph reads as its text, so the line below
    /// goes on with that paragraph, or turns into text.
    EmptyUnderParagraph,
    /// A fallback item whose paragraph goes on below its line: the key ends that paragraph, so a
    /// line below changes.
    ParagraphBelowFallback,
    /// A quote the outdented block ends with merges with a quote that opens right below it.
    QuoteAboveQuote,
    /// The moved lines land in a block that runs to its item's end: an HTML block, an open fence or
    /// a table.
    OpenBlockAbove,
    /// The first line below the moved block keeps its column, which the moved block reaches once
    /// moved: it goes into the new parent, or into the block's last item or indented code.
    LineBelowJoins,
    /// A marker `⇧⇥` rewrites narrower moves its item's content column left, so the line below its
    /// block goes into the item.
    MarkerNarrows,
}

/// The known limit `key` at byte `at` of `text` meets, when it meets one.
pub(in crate::list_edit) fn known_limit(text: &str, at: usize, key: Key) -> Option<Limit> {
    let (items, quotes) = oracle(text);
    let blocks = blocks(text);
    let line = line_start(text, at);
    let fallback = is_fallback_line(text, &items, &blocks, line);
    if key == Key::Enter {
        // D3's `↩` on a nested empty item, a fallback item's included, moves it as `⇧⇥` does: the
        // item would take the lines past the blank line. On a top-level one it ends the item, so
        // the line past the blank line goes into the item above.
        let opening = items
            .iter()
            .rposition(|item| line_start(text, item.marker) == line);
        let takes = opening.is_some_and(|at| {
            empty_above_blank(text, &items, at)
                && match parent(&items, at) {
                    Some(_) => rest(text, &items, at).is_some(),
                    None => joins_above(text, &items, line),
                }
        });
        return [
            (
                Limit::EmptyAboveBlank,
                takes
                    || opening.is_none()
                        && caret_item(text, &items, line).is_some()
                        && fallback_above_blank(text, &items, line),
            ),
            (
                Limit::ParagraphBelowFallback,
                fallback && goes_on(text, &blocks, line),
            ),
        ]
        .into_iter()
        .find_map(|(limit, holds)| holds.then_some(limit));
    }
    // On a blank line the key moves the line's holder (D1): the limit is the one met at its marker.
    if is_blank(&text[line..line_end(text, line)]) {
        return caret_item(text, &items, line)
            .and_then(|holder| known_limit(text, items[holder].marker, key));
    }
    let outdent = key == Key::ShiftTab;
    // The item that moves: a fallback item on its own line, else the caret item.
    let item = caret_item(text, &items, line).filter(|_| !fallback);
    let marker_line = item.map_or(line, |item| line_start(text, items[item].marker));
    // The sibling `⇧⇥` makes the item's child first.
    let adopted = item
        .filter(|_| outdent)
        .and_then(|item| adopted(&items, item));
    let above_blank = match (key, item) {
        // The line past the blank line goes into the new parent.
        (Key::Tab, Some(item)) => {
            empty_line_above_blank(text, &items, marker_line)
                && line_below_joins(text, &items, &blocks, key, item)
        }
        // The item would take the lines past the blank line in its parent.
        (_, Some(item)) => {
            empty_line_above_blank(text, &items, marker_line) && rest(text, &items, item).is_some()
        }
        (_, None) => fallback_above_blank(text, &items, line),
    };
    let owner = |item: usize| previous_sibling(&items, item);
    let under_paragraph = match (key, item) {
        (Key::Tab, Some(item)) => owner(item).is_some_and(|owner| {
            lands_under_paragraph(text, &items, &blocks, (item, owner), false)
        }),
        (_, Some(item)) => adopted.is_some_and(|adopted| {
            lands_under_paragraph(text, &items, &blocks, (adopted, item), true)
        }),
        _ => false,
    };
    let open_block = match (key, item) {
        (Key::Tab, Some(item)) => {
            owner(item).is_some_and(|owner| ends_open(text, &items, &blocks, owner, marker_line))
        }
        (_, Some(item)) => rest(text, &items, item)
            .is_some_and(|rest| ends_open(text, &items, &blocks, item, rest)),
        _ => false,
    };
    [
        (Limit::EmptyAboveBlank, above_blank),
        (Limit::EmptyUnderParagraph, under_paragraph),
        (
            Limit::ParagraphBelowFallback,
            outdent && fallback && goes_on(text, &blocks, line),
        ),
        (
            Limit::QuoteAboveQuote,
            outdent && item.is_some_and(|item| quote_above_quote(text, &items, &quotes, item)),
        ),
        (Limit::OpenBlockAbove, open_block),
        (
            Limit::LineBelowJoins,
            item.is_some_and(|item| line_below_joins(text, &items, &blocks, key, item)),
        ),
        (
            Limit::MarkerNarrows,
            outdent && item.is_some_and(|item| narrows(text, &items, item)),
        ),
    ]
    .into_iter()
    .find_map(|(limit, holds)| holds.then_some(limit))
}

/// Whether the line starting at `line` is a fallback item above a blank line with a line past the
/// blank lines in its holder, which the item, once it opens, cannot hold.
fn fallback_above_blank(text: &str, items: &[Read], line: usize) -> bool {
    let holder = |line: usize| {
        items.iter().rposition(|item| {
            item.gutter && line_start(text, item.marker) < line && line < item.end
        })
    };
    empty_line_above_blank(text, items, line)
        && first_line_from(text, line_end(text, line) + 1)
            .is_some_and(|next| holder(next) == holder(line))
}

/// Whether the first non-blank line past the line starting at `line` would go into the top-level
/// item whose block holds the last non-blank line above, were `line` blank: it stands at that
/// item's content column or past it, and that item does not hold it.
fn joins_above(text: &str, items: &[Read], line: usize) -> bool {
    let root = last_line_before(text, line).and_then(|above| {
        items.iter().position(|item| {
            item.depth == 0 && line_start(text, item.marker) <= above && above < item.end
        })
    });
    // An empty item whose block is its marker line alone ends at a blank line too.
    let root = root.filter(|&root| {
        !is_empty_item(text, items, root)
            || items[root].end > line_end(text, items[root].marker) + 1
    });
    let next = first_line_from(text, line_end(text, line) + 1);
    root.zip(next).is_some_and(|(root, next)| {
        column(text, lead_end(text, next)) >= content_column(text, &items[root])
            && next >= items[root].end
    })
}

/// The sibling right below item `at`'s block, which `⇧⇥` on `at` makes its first child.
fn adopted(items: &[Read], at: usize) -> Option<usize> {
    let below = subtree(items, at).end;
    items
        .get(below)
        .is_some_and(|below| below.depth == items[at].depth)
        .then_some(below)
}

/// Whether the item `at`, a bare marker, lands right under a paragraph line `owner` holds in its
/// own quotes, once the move ends `owner`'s block above it, and a line below changes once it reads
/// as text. Under `⇧⇥`, `at` is an adopted sibling, and the siblings below it move with it.
fn lands_under_paragraph(
    text: &str,
    items: &[Read],
    blocks: &[(Range<usize>, Block)],
    (at, owner): (usize, usize),
    siblings: bool,
) -> bool {
    let line = line_start(text, items[at].marker);
    let Some(above) = line.checked_sub(1).map(|end| line_start(text, end)) else {
        return false;
    };
    is_bare(text, items[at].marker)
        && line_kind(text, blocks, above) == Some(Block::Paragraph)
        && caret_item(text, items, above) == Some(owner)
        && containers(text, above).0 == containers(text, line).0
        && below_changes(text, items, blocks, at, siblings)
}

/// Whether a line below the bare item `at`'s marker line changes once `at` reads as text: an item
/// with text that moves with `at` turns into text, and a line that is no paragraph a bare item
/// from `at` down holds goes on with the paragraph. A bare item that moves with `at` reads as text
/// too (D8), so the line below it is read as well.
fn below_changes(
    text: &str,
    items: &[Read],
    blocks: &[(Range<usize>, Block)],
    at: usize,
    siblings: bool,
) -> bool {
    let quotes = text[line_start(text, items[at].marker)..items[at].marker]
        .matches('>')
        .count();
    let rest = |line: usize| &text[quoted_rest(text, line, quotes)..line_end(text, line)];
    let mut bare = vec![at];
    let mut read = vec![rest(line_start(text, items[at].marker))];
    let mut below = line_end(text, items[at].marker) + 1;
    while below < text.len() && !is_blank(&text[below..line_end(text, below)]) {
        let opening = items
            .iter()
            .rposition(|item| line_start(text, item.marker) == below);
        let moves = opening.is_some_and(|item| {
            siblings && items[item].list == items[at].list
                || parent(items, item).is_some_and(|parent| bare.contains(&parent))
        });
        read.push(rest(below));
        let next = line_end(text, below) + 1;
        // The line after it, which can make it a table's header row.
        let after = (next < text.len()).then(|| rest(next));
        match opening {
            // An item that stays keeps its list.
            Some(_) if !moves => return false,
            Some(item) if is_bare(text, items[item].marker) => bare.push(item),
            Some(_) => return goes_on_with_text(&read, after),
            // A paragraph a bare item holds merges with the one above, under its heir.
            None => {
                let held = caret_item(text, items, below).is_some_and(|by| bare.contains(&by));
                let merges = held && line_kind(text, blocks, below) == Some(Block::Paragraph);
                return !merges && goes_on_with_text(&read, after);
            }
        }
        below = line_end(text, below) + 1;
    }
    false
}

/// Whether nothing follows the marker at `marker` on its line, a box included: under a paragraph
/// such an item cannot open, and reads as text (D8).
fn is_bare(text: &str, marker: usize) -> bool {
    !text[marker..line_end(text, marker)]
        .trim_end()
        .contains([' ', '\t'])
}

/// Whether `lines`, each one line's text past its blanks, read right below a paragraph line and
/// above `after`, go on with that paragraph to the last: none opens a block that can interrupt
/// one, or underlines it.
fn goes_on_with_text(lines: &[&str], after: Option<&str>) -> bool {
    let read = lines.join("\n");
    let last = "p\n".len() + read.len() - lines.last().map_or(0, |line| line.len());
    let source = format!("p\n{read}\n{}\n", after.unwrap_or_default());
    Parser::new_ext(&source, options())
        .into_offset_iter()
        .find(|(event, _)| matches!(event, Event::Start(_)))
        .is_some_and(|(event, range)| {
            matches!(event, Event::Start(Tag::Paragraph)) && range.end > last
        })
}

/// Whether the paragraph, or the setext heading's text, holding the line starting at `line` goes
/// on below it.
fn goes_on(text: &str, blocks: &[(Range<usize>, Block)], line: usize) -> bool {
    let end = line_end(text, line);
    let heading = last_byte(text, line).is_some_and(|last| {
        blocks.iter().any(|(range, block)| {
            *block == Block::Heading && range.contains(&last) && range.contains(&(end + 1))
        })
    });
    let source = format!("{text}\n");
    heading
        || Parser::new_ext(&source, options())
            .into_offset_iter()
            .any(|(event, range)| {
                matches!(event, Event::SoftBreak | Event::HardBreak) && range.contains(&end)
            })
}

/// The first non-blank line past item `at`'s block in its parent's, which `⇧⇥` moves to `at`'s
/// content column.
fn rest(text: &str, items: &[Read], at: usize) -> Option<usize> {
    let parent = items[..at]
        .iter()
        .rposition(|item| item.depth + 1 == items[at].depth)?;
    let end = subtree(items, at).fold(0, |far, item| far.max(items[item].end));
    first_line_from(text, line_start(text, end.min(text.len())))
        .filter(|&line| line < items[parent].end.min(text.len()))
}

/// Whether the last non-blank line above the line starting at `next` is `owner`'s own, in a block
/// the line at `next` would go on with: an HTML block right above it, a table right above it when
/// no item opens at `next`, since an item ends a table, or an open fence.
fn ends_open(
    text: &str,
    items: &[Read],
    blocks: &[(Range<usize>, Block)],
    owner: usize,
    next: usize,
) -> bool {
    let Some(last) = last_line_before(text, next) else {
        return false;
    };
    let adjacent = line_end(text, last) + 1 == next;
    let opens = items
        .iter()
        .any(|item| line_start(text, item.marker) == next);
    caret_item(text, items, last) == Some(owner)
        && match line_kind(text, blocks, last) {
            Some(Block::Html) => adjacent,
            Some(Block::Table) => adjacent && !opens,
            Some(Block::Code) => last_byte(text, last)
                .and_then(|at| blocks.iter().find(|(range, _)| range.contains(&at)))
                .is_some_and(|(range, _)| fenced(text, range) && !closed(text, range)),
            _ => false,
        }
}

/// The fence the code block over `range` opens with, by its character and its width.
fn fence(text: &str, range: &Range<usize>) -> Option<(char, usize)> {
    let first = bare(text, range.start);
    let fence = ['`', '~']
        .into_iter()
        .find(|&fence| first.starts_with(&fence.to_string().repeat(3)))?;
    Some((fence, first.len() - first.trim_start_matches(fence).len()))
}

/// Whether the code block over `range` opens with a fence.
fn fenced(text: &str, range: &Range<usize>) -> bool {
    fence(text, range).is_some()
}

/// Whether a closing fence ends the fenced code block over `range`.
fn closed(text: &str, range: &Range<usize>) -> bool {
    let Some((fence, width)) = fence(text, range) else {
        return true;
    };
    let end = range.end.min(text.len()).saturating_sub(1).max(range.start);
    let last = line_start(text, end);
    let closing = bare(text, last).trim_end();
    last != line_start(text, range.start)
        && closing.len() >= width
        && closing.chars().all(|c| c == fence)
}

/// The line starting at `line` past its blanks and `>`s.
fn bare(text: &str, line: usize) -> &str {
    text[line..line_end(text, line)].trim_start_matches([' ', '\t', '>'])
}

/// Whether the first non-blank line below item `at`'s block goes deeper once `key` moves the block:
/// under `⇥`, its column reaches the new parent's content column, which the move keeps open; under
/// `⇧⇥`, it stands past its parent's content column, and the block ends in a descendant or in
/// indented code that the shifted line then lands in.
fn line_below_joins(
    text: &str,
    items: &[Read],
    blocks: &[(Range<usize>, Block)],
    key: Key,
    at: usize,
) -> bool {
    let block = subtree(items, at);
    let end = block.clone().fold(0, |far, item| far.max(items[item].end));
    let Some(next) = first_line_from(text, line_start(text, end.min(text.len()))) else {
        return false;
    };
    let column = column(text, lead_end(text, next));
    let holder = caret_item(text, items, next);
    if key == Key::Tab {
        return previous_sibling(items, at).is_some_and(|parent| {
            column >= content_column(text, &items[parent])
                && holder != Some(parent)
                && !holder.is_some_and(|holder| block.contains(&holder))
        });
    }
    let Some(parent) = items[..at]
        .iter()
        .rposition(|item| item.depth + 1 == items[at].depth)
    else {
        return false;
    };
    let Some(last) = last_line_before(text, next) else {
        return false;
    };
    let deeper =
        caret_item(text, items, last).is_some_and(|holder| holder > at && block.contains(&holder));
    let code = line_kind(text, blocks, last) == Some(Block::Code)
        && !last_byte(text, last)
            .and_then(|byte| blocks.iter().find(|(range, _)| range.contains(&byte)))
            .is_some_and(|(range, _)| fenced(text, range));
    holder == Some(parent) && column > content_column(text, &items[parent]) && (deeper || code)
}

/// Whether `⇧⇥` on item `at` rewrites a marker, its own or an adopted sibling's, that the line
/// right past its block stands under: left of its content column, but no further left than the
/// marker can narrow, to one character before its delimiter.
fn narrows(text: &str, items: &[Read], at: usize) -> bool {
    let Some(parent) = items[..at]
        .iter()
        .rposition(|item| item.depth + 1 == items[at].depth)
    else {
        return false;
    };
    let siblings = (at..items.len())
        .take_while(|&item| items[item].depth >= items[at].depth)
        .filter(|&item| items[item].depth == items[at].depth);
    siblings.into_iter().any(|sibling| {
        let block = subtree(items, sibling);
        let end = block.fold(0, |far, item| far.max(items[item].end));
        let next = first_line_from(text, line_start(text, end.min(text.len())))
            .filter(|&next| next < items[parent].end.min(text.len()));
        let marker = &text[items[sibling].marker..line_end(text, items[sibling].marker)];
        let width = marker.find([' ', '\t']).unwrap_or(marker.len());
        let content = content_column(text, &items[sibling]);
        next.is_some_and(|next| {
            let quotes = text[line_start(text, items[sibling].marker)..items[sibling].marker]
                .matches('>')
                .count();
            let column = text_column(text, next, quotes);
            column < content && column + width > content
        })
    })
}

/// The column of the first non-blank byte of the line starting at `line` past `quotes` `>`s.
fn text_column(text: &str, line: usize, quotes: usize) -> usize {
    column(text, quoted_rest(text, line, quotes))
}

/// The first non-blank byte of the line starting at `line` past `quotes` `>`s.
fn quoted_rest(text: &str, line: usize, quotes: usize) -> usize {
    let mut at = line;
    let mut left = quotes;
    for (offset, c) in text[line..line_end(text, line)].char_indices() {
        at = line + offset;
        match c {
            ' ' | '\t' => {}
            '>' if left > 0 => left -= 1,
            _ => break,
        }
    }
    at
}

/// The first non-blank line from the line starting at `line` on.
fn first_line_from(text: &str, mut line: usize) -> Option<usize> {
    while line < text.len() {
        if !is_blank(&text[line..line_end(text, line)]) {
            return Some(line);
        }
        line = line_end(text, line) + 1;
    }
    None
}

/// The last non-blank line above the line starting at `next`.
fn last_line_before(text: &str, next: usize) -> Option<usize> {
    let mut line = next;
    while let Some(above) = line.checked_sub(1).map(|end| line_start(text, end)) {
        line = above;
        if !is_blank(&text[line..line_end(text, line)]) {
            return Some(line);
        }
    }
    None
}

/// The byte past the blanks and `>`s the line starting at `line` begins with.
fn lead_end(text: &str, line: usize) -> usize {
    let rest = &text[line..line_end(text, line)];
    line + rest.len() - rest.trim_start_matches([' ', '\t', '>']).len()
}

/// Byte `at`'s column in its line, a tab stopping at the next multiple of four.
fn column(text: &str, at: usize) -> usize {
    text[line_start(text, at)..at].chars().fold(0, |column, c| {
        if c == '\t' {
            column + 4 - column % 4
        } else {
            column + 1
        }
    })
}

/// `item`'s content column: past its marker and the blanks after it, or one past its marker when
/// nothing follows it or five blanks or more do (`CommonMark` 5.2).
fn content_column(text: &str, item: &Read) -> usize {
    let line = &text[item.marker..line_end(text, item.marker)];
    let width = line
        .find(|c: char| !(c.is_ascii_digit() || matches!(c, '-' | '*' | '+' | '.' | ')')))
        .unwrap_or(line.len());
    let marker = column(text, item.marker + width);
    let rest = &line[width..];
    let past = column(
        text,
        item.marker + line.len() - rest.trim_start_matches([' ', '\t']).len(),
    );
    if rest.trim().is_empty() || past - marker >= 5 {
        marker + 1
    } else {
        past
    }
}

/// Whether item `at`'s block ends in a quote right above one that opens past it: once `⇧⇥` makes
/// the siblings below its children, the two quotes merge.
fn quote_above_quote(text: &str, items: &[Read], quotes: &[Range<usize>], at: usize) -> bool {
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

/// Whether `line`, one line's text, holds only blanks and `>`s.
fn is_blank(line: &str) -> bool {
    line.trim_matches([' ', '\t', '>']).is_empty()
}
