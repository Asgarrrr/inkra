//! The oracle's leaf blocks: each line's block as a pulldown-cmark pass of its own reads it, and
//! the lines the D8 transient reading leaves out (list editing spec, D10, P0a).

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

/// The byte ranges whose lines the D8 transient reading leaves out: each line that is a bare
/// marker no item opens on, the block holding it, and the block holding the line above it.
pub(in crate::list_edit) fn transient(
    text: &str,
    items: &[Read],
    blocks: &[(Range<usize>, Block)],
) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut start = 0;
    while start <= text.len() {
        let end = line_end(text, start);
        let opens = items
            .iter()
            .any(|item| line_start(text, item.marker.min(text.len())) == start);
        if is_bare_marker(&text[start..end]) && !opens {
            out.push(start..end + 1);
            let above = start.checked_sub(1).map(|end| line_start(text, end));
            let held = [Some(start), above]
                .into_iter()
                .flatten()
                .filter_map(|line| last_byte(text, line));
            out.extend(held.filter_map(|at| {
                blocks
                    .iter()
                    .find(|(range, _)| range.contains(&at))
                    .map(|(range, _)| range.clone())
            }));
        }
        start = end + 1;
    }
    out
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
