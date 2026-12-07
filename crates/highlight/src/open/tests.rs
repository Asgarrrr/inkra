use std::ops::Range;

use inkra_markdown::parse;
use inkra_text::ByteOffset;

use super::*;
use crate::fixtures::{TWO_BLOCKS, r};
use crate::{BLOCK_LIMIT, MAIN_THREAD_BUDGET, TokenClass};

fn ranges(chunks: &[BlockChunk]) -> Vec<Range<ByteOffset>> {
    chunks.iter().map(|(range, _, _)| range.clone()).collect()
}

fn opened(text: &str, before_deadline: impl FnMut() -> bool) -> Vec<BlockChunk> {
    open_chunks(&ParsedText::new(text.to_owned()), before_deadline)
}

/// A rust block, then prose up to `len` bytes.
fn padded(len: usize) -> String {
    let block = "```rust\nlet\n```\n";
    format!("{block}{}", "x".repeat(len - block.len()))
}

#[test]
fn open_colours_every_block_before_its_deadline() {
    let shapes: Vec<_> = parse(TWO_BLOCKS)
        .code_blocks
        .iter()
        .map(|block| block.shape)
        .collect();

    let chunks = opened(TWO_BLOCKS, || true);

    assert_eq!(
        chunks,
        [
            (r(0, 15), shapes[0], vec![(r(8, 11), TokenClass::Keyword)]),
            (r(17, 32), shapes[1], vec![(r(23, 26), TokenClass::Keyword)]),
        ]
    );
}

#[test]
fn open_past_its_deadline_lands_only_the_seed() {
    let chunks = opened(TWO_BLOCKS, || false);

    assert_eq!(chunks, []);
}

/// The core parsed the text before the open: a text's size gates nothing, only the deadline.
#[test]
fn a_long_text_is_coloured_before_its_deadline() {
    let chunks = opened(&padded(4_000_000), || true);

    assert_eq!(ranges(&chunks), [r(0, 15)]);
}

/// An unknown-language block, a rust one, then another unknown-language one.
const NOPE_RUST_NOPE: &str = "```nope\nx\n```\n\n```rust\nlet\n```\n\n```nope\ny\n```\n";

#[test]
fn past_its_deadline_open_lands_the_empty_chunks_of_unknown_language_blocks() {
    let shapes: Vec<_> = parse(NOPE_RUST_NOPE)
        .code_blocks
        .iter()
        .map(|block| block.shape)
        .collect();

    let chunks = opened(NOPE_RUST_NOPE, || false);

    assert_eq!(
        chunks,
        [
            (r(0, 13), shapes[0], vec![]),
            (r(32, 45), shapes[2], vec![])
        ]
    );
}

#[test]
fn an_unknown_language_block_spends_no_deadline_check() {
    let text = format!("{NOPE_RUST_NOPE}\n```rust\nmut\n```\n");
    let mut calls = 0;

    let chunks = opened(&text, || {
        calls += 1;
        calls == 1
    });

    assert_eq!(ranges(&chunks), [r(0, 13), r(15, 30), r(32, 45)]);
}

#[test]
fn open_asks_no_deadline_once_it_passed() {
    let text = format!("{TWO_BLOCKS}\n```rust\nfn\n```\n");
    let mut calls = 0;

    let chunks = opened(&text, || {
        calls += 1;
        assert!(calls <= 2, "a deadline asked once it passed");
        calls == 1
    });

    assert_eq!(ranges(&chunks), [r(0, 15)]);
}

/// The background task lexes it: the open function must not spend its deadline on it (D8).
#[test]
fn a_block_over_the_main_thread_budget_gets_no_chunk_and_spends_no_deadline_check() {
    let fences = "```rust\nlet \n```".len();
    let over = format!(
        "```rust\nlet {}\n```\n",
        "x".repeat(MAIN_THREAD_BUDGET + 1 - fences)
    );
    let text = format!("{over}\n```rust\nlet\n```\n");
    let blocks = parse(&text).code_blocks;
    assert_eq!(
        blocks[0].range.end - blocks[0].range.start,
        MAIN_THREAD_BUDGET + 1
    );
    let mut calls = 0;

    let chunks = opened(&text, || {
        calls += 1;
        calls == 1
    });

    assert_eq!(ranges(&chunks), [blocks[1].range.clone()]);
}

#[test]
fn a_block_at_the_main_thread_budget_is_coloured_at_open() {
    let fences = "```rust\nlet \n```".len();
    let at = format!(
        "```rust\nlet {}\n```\n",
        "x".repeat(MAIN_THREAD_BUDGET - fences)
    );

    let chunks = opened(&at, || true);

    assert_eq!(ranges(&chunks), [r(0, MAIN_THREAD_BUDGET)]);
}

#[test]
fn past_its_deadline_open_lands_the_empty_chunk_of_a_block_over_the_block_limit() {
    let fences = "```rust\nlet \n```".len();
    let over = format!(
        "```rust\nlet {}\n```\n",
        "x".repeat(BLOCK_LIMIT + 1 - fences)
    );
    let text = format!("{over}\n```rust\nlet\n```\n");
    let block = &parse(&text).code_blocks[0];
    assert_eq!(block.range.end - block.range.start, BLOCK_LIMIT + 1);

    let chunks = opened(&text, || false);

    assert_eq!(chunks, [(block.range.clone(), block.shape, vec![])]);
}
