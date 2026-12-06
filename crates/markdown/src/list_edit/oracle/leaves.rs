//! The oracle's leaf blocks: each line's block as a pulldown-cmark pass of its own reads it, and
//! the D8 transient reading: the lines it leaves out, the blocks it reads as paragraphs (list
//! editing spec, D10, P0a).

use std::iter;
use std::ops::Range;

use pulldown_cmark::{Event, Parser, Tag, TagEnd};

use super::relaxed::lead_end;
use super::{Read, is_empty_marker, line_end, line_start, oracle};
use crate::ListEdit;
use crate::cmark::options;
use crate::testing::landing;

/// A leaf block's kind, as the oracle names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::list_edit) enum Block {
    Paragraph,
    Heading,
    Code,
    Html,
    Table,
    Rule,
    Definition,
    FrontMatter,
}

/// Each leaf block's range and kind; a tight item's paragraph by each of its inline events.
pub(in crate::list_edit) fn blocks(text: &str) -> Vec<(Range<usize>, Block)> {
    let text = format!("{text}\n");
    let events = Parser::new_ext(&text, options()).into_offset_iter();
    let mut out: Vec<(Range<usize>, Block)> = events
        .reference_definitions()
        .iter()
        .map(|(_, definition)| (definition.span.clone(), Block::Definition))
        .collect();
    let mut inside = 0usize;
    for (event, range) in events {
        let block = match &event {
            Event::Start(tag) => leaf(tag),
            Event::Rule => Some(Block::Rule),
            Event::Text(_)
            | Event::Code(_)
            | Event::InlineHtml(_)
            | Event::SoftBreak
            | Event::HardBreak => (inside == 0).then_some(Block::Paragraph),
            _ => None,
        };
        if let Event::End(end) = &event
            && ends_leaf(*end)
        {
            inside -= 1;
        }
        if let Some(block) = block {
            if matches!(event, Event::Start(_)) {
                inside += 1;
            }
            out.push((range, block));
        }
    }
    out
}

fn leaf(tag: &Tag<'_>) -> Option<Block> {
    Some(match tag {
        Tag::Paragraph => Block::Paragraph,
        Tag::Heading { .. } => Block::Heading,
        Tag::CodeBlock(_) => Block::Code,
        Tag::HtmlBlock => Block::Html,
        Tag::Table(_) => Block::Table,
        Tag::MetadataBlock(_) => Block::FrontMatter,
        _ => return None,
    })
}

fn ends_leaf(end: TagEnd) -> bool {
    matches!(
        end,
        TagEnd::Paragraph
            | TagEnd::Heading(_)
            | TagEnd::CodeBlock
            | TagEnd::HtmlBlock
            | TagEnd::Table
            | TagEnd::MetadataBlock(_)
    )
}

/// The first byte of the last character of the line starting at `line` that is no blank, `None`
/// on a blank line.
pub(in crate::list_edit) fn last_byte(text: &str, line: usize) -> Option<usize> {
    let end = line_end(text, line);
    let trimmed = text[line..end].trim_end_matches([' ', '\t']);
    trimmed.char_indices().last().map(|(at, _)| line + at)
}

/// The kind of the block that holds byte `at`.
pub(in crate::list_edit) fn kind_at(blocks: &[(Range<usize>, Block)], at: usize) -> Option<Block> {
    blocks
        .iter()
        .find(|(range, _)| range.contains(&at))
        .map(|&(_, block)| block)
}

/// The kind of the line starting at `line`, by the block holding its last byte that is no blank.
pub(in crate::list_edit) fn line_kind(
    text: &str,
    blocks: &[(Range<usize>, Block)],
    line: usize,
) -> Option<Block> {
    last_byte(text, line).and_then(|at| kind_at(blocks, at))
}

/// The lines the D8 transient reading leaves out, each a bare marker no item opens on, read as
/// paragraph or heading text; and
/// `blocks` with each block such a line ends read as a paragraph, as it reads once the item opens.
pub(in crate::list_edit) fn transient(
    text: &str,
    items: &[Read],
    blocks: &mut [(Range<usize>, Block)],
) -> Vec<Range<usize>> {
    let texts = text_starts(text);
    let mut out = Vec::new();
    let mut start = 0;
    while start <= text.len() {
        let end = line_end(text, start);
        if is_fallback_line(text, items, (blocks, &texts), start) {
            out.push(start..end + 1);
        }
        start = end + 1;
    }
    for (range, block) in blocks.iter_mut() {
        let end = range.end.min(text.len());
        let last = line_start(text, end - usize::from(text[..end].ends_with('\n')));
        if out.iter().any(|line| line.start == last) {
            *block = Block::Paragraph;
        }
    }
    out
}

/// Whether the line starting at `line` is a bare marker no item opens on, read as paragraph or
/// heading text: a marker in HTML or code is no markdown marker. `texts` are `text_starts(text)`.
pub(in crate::list_edit) fn is_fallback_line(
    text: &str,
    items: &[Read],
    (blocks, texts): (&[(Range<usize>, Block)], &[usize]),
    line: usize,
) -> bool {
    let opens = items
        .iter()
        .any(|item| line_start(text, item.marker.min(text.len())) == line);
    let text_block = last_byte(text, line)
        .and_then(|at| kind_at(blocks, at))
        .is_some_and(|block| matches!(block, Block::Paragraph | Block::Heading));
    let end = line_end(text, line);
    // A `>` the parse reads as text, as on a lazy line, is no quote marker: the text starts the
    // marker. A setext underline is no text, and its `>`s are quote markers.
    let rest = texts
        .iter()
        .find(|&&at| (line..end).contains(&at))
        .map_or_else(
            || text[line..end].trim_start_matches([' ', '\t', '>']),
            |&from| &text[from..end],
        );
    is_bare_marker(rest) && !opens && text_block
}

/// The start of each text event the parse reads, in event order: a line's first one in its range
/// is where its text starts.
pub(in crate::list_edit) fn text_starts(text: &str) -> Vec<usize> {
    let source = format!("{text}\n");
    Parser::new_ext(&source, options())
        .into_offset_iter()
        .filter_map(|(event, range)| matches!(event, Event::Text(_)).then_some(range.start))
        .collect()
}

/// Each line of `text` with text past its blanks and `>`s that the edit keeps whole: no hunk writes
/// on it past them, none splits it, writing a line break past its start, and none joins it,
/// removing the line break at either end (D10, P0a).
pub(in crate::list_edit) fn kept_lines(
    text: &str,
    edit: &ListEdit,
) -> impl Iterator<Item = Range<usize>> {
    let starts = iter::once(0).chain(text.match_indices('\n').map(|(at, _)| at + 1));
    starts
        .filter(move |&line| line < text.len())
        .map(|line| line..line_end(text, line))
        .filter(move |line| {
            let lead = lead_end(&text[..line.end], line.start);
            lead < line.end
                && edit.hunks.iter().all(|hunk| {
                    let (start, stop) = (hunk.range.start.get(), hunk.range.end.get());
                    let splits = start > line.start && hunk.text.contains('\n');
                    stop < line.start
                        || start > line.end
                        || (start >= line.start && stop <= lead && !splits)
                })
        })
}

/// Every non-blank line kept whole, the caret's included, keeps its leaf kind, with the D8
/// exemption's reading: a fallback line is left out where the result reads one too. A line the
/// edit splits or joins is not judged, neither its head nor its tail (D10, P0a).
pub(in crate::list_edit) fn kinds_kept(
    text: &str,
    caret: usize,
    edit: &ListEdit,
    new: &str,
) -> Result<(), String> {
    let (mut old_blocks, mut new_blocks) = (blocks(text), blocks(new));
    let (old_items, new_items) = (oracle(text).0, oracle(new).0);
    let (old_left, new_left) = (
        transient(text, &old_items, &mut old_blocks),
        transient(new, &new_items, &mut new_blocks),
    );
    let fallback = |left: &[Range<usize>], at| left.iter().any(|range| range.contains(&at));
    let empty = |text: &str, items: &[Read], left: &[Range<usize>], at: usize| {
        fallback(left, at) || is_empty_marker(text, items, line_start(text, at))
    };
    for line in kept_lines(text, edit) {
        let start = line.start;
        let last = last_byte(text, start).expect("a kept line has text");
        let to = landing(edit, last);
        let left =
            empty(text, &old_items, &old_left, last) && empty(new, &new_items, &new_left, to);
        if !left
            && line_kind(text, &old_blocks, start)
                != line_kind(new, &new_blocks, line_start(new, to))
        {
            return Err(format!(
                "line {start} of {text:?} at {caret} gave {new:?}: its leaf kind changed"
            ));
        }
    }
    Ok(())
}

/// The last byte of the caret's text, past the caret on its line, where the edit keeps it: `None`
/// on a line blank past the caret, or where a hunk removes that byte.
pub(in crate::list_edit) fn caret_text(text: &str, caret: usize, edit: &ListEdit) -> Option<usize> {
    let gone = |last: usize| {
        edit.hunks
            .iter()
            .any(|hunk| (hunk.range.start.get()..hunk.range.end.get()).contains(&last))
    };
    last_byte(text, line_start(text, caret)).filter(|&last| last >= caret && !gone(last))
}

/// The caret's line keeps its leaf kind where the edit keeps its last byte and the caret stands
/// before it: `⌫` writes before the text, which the line keeps (D5, P0a).
pub(in crate::list_edit) fn text_kind_kept(
    text: &str,
    caret: usize,
    edit: &ListEdit,
    new: &str,
) -> Result<(), String> {
    let line = line_start(text, caret);
    let Some(last) = caret_text(text, caret, edit) else {
        return Ok(());
    };
    let (mut old_blocks, mut new_blocks) = (blocks(text), blocks(new));
    transient(text, &oracle(text).0, &mut old_blocks);
    transient(new, &oracle(new).0, &mut new_blocks);
    let to = line_start(new, landing(edit, last));
    if line_kind(text, &old_blocks, line) == line_kind(new, &new_blocks, to) {
        return Ok(());
    }
    Err(format!(
        "the caret's line of {text:?} at {caret} gave {new:?}: its leaf kind changed"
    ))
}

/// Whether `line`, past its blanks, is a list marker and nothing else.
fn is_bare_marker(line: &str) -> bool {
    let rest = line.trim_matches([' ', '\t']);
    let digits = rest.trim_end_matches(['.', ')']);
    matches!(rest, "-" | "*" | "+")
        || (rest.len() == digits.len() + 1
            && (1..=9).contains(&digits.len())
            && digits.bytes().all(|byte| byte.is_ascii_digit()))
}
