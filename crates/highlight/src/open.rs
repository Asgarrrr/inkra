//! Which block chunks the open function lands (code highlighting spec, D8).

use inkra_markdown::{Markdown, ParsedText};

use crate::batch::{block_chunk, lexes_in};
use crate::{BlockChunk, MAIN_THREAD_BUDGET};

/// The block chunks `parsed` lands at open, in document order: the empty chunk of each block with
/// an unknown language or over `BLOCK_LIMIT`, and each other block's while `before_deadline` holds
/// before it is lexed (deviation 11). A block over `MAIN_THREAD_BUDGET` gets none: the background
/// task lexes it.
#[must_use]
pub fn open_chunks(
    parsed: &ParsedText,
    mut before_deadline: impl FnMut() -> bool,
) -> Vec<BlockChunk> {
    let text = parsed.text();
    let Markdown {
        spans, code_blocks, ..
    } = parsed.markdown();
    let mut on_time = true;
    code_blocks
        .iter()
        .filter_map(|block| {
            let Some(language) = lexes_in(text, block) else {
                return Some((block.range.clone(), block.shape, Vec::new()));
            };
            if block.range.end - block.range.start > MAIN_THREAD_BUDGET {
                return None;
            }
            on_time = on_time && before_deadline();
            on_time.then(|| block_chunk(text, spans, block, language))
        })
        .collect()
}

#[cfg(test)]
mod tests;
