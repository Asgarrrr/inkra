//! The oracle's leaf blocks: each line's block as a pulldown-cmark pass of its own reads it, and
//! the D8 transient reading: the lines it leaves out, the blocks it reads as paragraphs (list
//! editing spec, D10, P0a).

use std::ops::Range;

use pulldown_cmark::{Event, Parser, Tag, TagEnd};

use super::{Read, line_end, line_start};
use crate::cmark::options;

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
    let mut out = Vec::new();
    let mut start = 0;
    while start <= text.len() {
        let end = line_end(text, start);
        if is_fallback_line(text, items, blocks, start) {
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
/// heading text: a marker in HTML or code is no markdown marker.
pub(in crate::list_edit) fn is_fallback_line(
    text: &str,
    items: &[Read],
    blocks: &[(Range<usize>, Block)],
    line: usize,
) -> bool {
    let opens = items
        .iter()
        .any(|item| line_start(text, item.marker.min(text.len())) == line);
    let text_block = last_byte(text, line)
        .and_then(|at| kind_at(blocks, at))
        .is_some_and(|block| matches!(block, Block::Paragraph | Block::Heading));
    is_bare_marker(&text[line..line_end(text, line)]) && !opens && text_block
}

/// Whether `line`, past its blanks and `>`s, is a list marker and nothing else.
fn is_bare_marker(line: &str) -> bool {
    let rest = line.trim_matches([' ', '\t', '>']);
    let digits = rest.trim_end_matches(['.', ')']);
    matches!(rest, "-" | "*" | "+")
        || (rest.len() == digits.len() + 1
            && (1..=9).contains(&digits.len())
            && digits.bytes().all(|byte| byte.is_ascii_digit()))
}
