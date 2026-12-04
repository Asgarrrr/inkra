//! One listener call's clears, lexed blocks and pending blocks, from the parse and the layer's
//! chunks (code highlighting spec, D7, D10 and deviation 9).

use std::ops::Range;

use inkra_markdown::{CodeBlock, Markdown, Span, content_lines};
use inkra_text::ByteOffset;

use crate::plan::{MAIN_THREAD_BUDGET, Plan, plan};
use crate::{Language, TokenClass, highlight, info_language};

/// The longest block, in bytes, fences included, that is ever lexed; a longer one gets an empty chunk
/// (D10, deviation 11).
pub const BLOCK_LIMIT: usize = 262_144;

const _: () = assert!(
    MAIN_THREAD_BUDGET <= BLOCK_LIMIT,
    "a block the main thread may lex"
);

/// A code block's range, its shape and its tokens: one block chunk of the syntax layer.
pub type BlockChunk = (Range<ByteOffset>, u64, Vec<(Range<ByteOffset>, TokenClass)>);

#[derive(Debug, PartialEq, Eq)]
pub struct Batch {
    /// Each held chunk that is no block's range, in order (deviation 6).
    pub clear: Vec<Range<ByteOffset>>,
    /// In order, the empty chunk of each block `plan` lexes with an unknown language or over
    /// `BLOCK_LIMIT` (deviation 11), and the chunk of each the main thread lexes (D10).
    pub lexed: Vec<BlockChunk>,
    /// The index of each other block `plan` lexes, in order, with its language: the backlog's
    /// (D10).
    pub pending: Vec<(usize, Language)>,
}

/// What one listener call publishes over `text`, parsed as `markdown`, given the layer's `held`
/// chunks, and what it leaves pending (D7, D10); the clears go first in the publish. The main thread
/// lexes the blocks `dirty` meets, touching included, while they fit in `MAIN_THREAD_BUDGET`.
#[must_use]
pub fn batch(
    text: &str,
    markdown: &Markdown,
    held: &[(Range<ByteOffset>, Option<u64>)],
    dirty: Option<Range<ByteOffset>>,
) -> Batch {
    let blocks: Vec<_> = markdown
        .code_blocks
        .iter()
        .map(|block| (block.range.clone(), block.shape))
        .collect();
    let Plan { clear, lex } = plan(&blocks, held);
    let meets = move |block: &Range<ByteOffset>| {
        dirty
            .as_ref()
            .is_some_and(|dirty| dirty.start <= block.end && block.start <= dirty.end)
    };
    let (mut lexed, mut pending) = (Vec::new(), Vec::new());
    let mut budget = MAIN_THREAD_BUDGET;
    for index in lex {
        let block = &markdown.code_blocks[index];
        let len = block.range.end - block.range.start;
        match lexes_in(text, block) {
            None => lexed.push((block.range.clone(), block.shape, Vec::new())),
            Some(language) if len <= budget && meets(&block.range) => {
                budget -= len;
                lexed.push(block_chunk(text, &markdown.spans, block, language));
            }
            Some(language) => pending.push((index, language)),
        }
    }
    Batch {
        clear,
        lexed,
        pending,
    }
}

/// `block`'s tokens over its content lines; none when its info word names no known language.
#[must_use]
pub fn block_marks(
    text: &str,
    spans: &[Span],
    block: &CodeBlock,
) -> Vec<(Range<ByteOffset>, TokenClass)> {
    let mut tokens = Vec::new();
    if let Some(language) = info_language(text, block.language.clone()) {
        highlight(language, content_lines(text, spans, block), &mut tokens);
    }
    tokens
}

/// `block`'s chunk, its content lines lexed in `language`.
pub(crate) fn block_chunk(
    text: &str,
    spans: &[Span],
    block: &CodeBlock,
    language: Language,
) -> BlockChunk {
    let mut tokens = Vec::new();
    highlight(language, content_lines(text, spans, block), &mut tokens);
    (block.range.clone(), block.shape, tokens)
}

/// The language `block` lexes in; `None`, for an empty chunk with no lex, when its info word names
/// no known language or it is over `BLOCK_LIMIT` (deviation 11).
pub(crate) fn lexes_in(text: &str, block: &CodeBlock) -> Option<Language> {
    if block.range.end - block.range.start > BLOCK_LIMIT {
        return None;
    }
    info_language(text, block.language.clone())
}

#[cfg(test)]
mod tests;
