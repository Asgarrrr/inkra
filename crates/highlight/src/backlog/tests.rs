use inkra_markdown::parse;

use super::*;
use crate::{Language, TokenClass, block_marks};

/// A rust block whose range is `len` bytes, fences included.
fn rust_block(len: usize) -> String {
    let fences = "```rust\nlet \n```".len();
    format!("```rust\nlet {}\n```\n", "x".repeat(len - fences))
}

/// The blocks at `indices`, pending in `language`.
fn pending(indices: &[usize], language: Language) -> Vec<(usize, Language)> {
    indices.iter().map(|&index| (index, language)).collect()
}

/// How many of the rust blocks at `indices` in `text` one backlog takes.
fn taken(text: &str, indices: &[usize]) -> usize {
    lex_backlog(backlog(
        text,
        &parse(text),
        &pending(indices, Language::Rust),
    ))
    .len()
}

#[test]
fn a_backlog_stops_before_the_block_past_task_bytes() {
    let half = TASK_BYTES / 2;
    let text = [rust_block(half), rust_block(half), rust_block(64)].join("\n");

    assert_eq!(taken(&text, &[0, 1, 2]), 2);
}

#[test]
fn a_first_block_over_task_bytes_still_goes() {
    let text = [rust_block(TASK_BYTES + 1), rust_block(64)].join("\n");

    assert_eq!(taken(&text, &[0, 1]), 1);
}

/// A caller that spawns a task for nothing would respawn it after every landing.
#[test]
#[should_panic(expected = "a backlog of no block")]
fn a_backlog_of_no_block_panics() {
    let _ = backlog(TWO, &parse(TWO), &[]);
}

const TWO: &str = "```rust\nlet\n```\n";

/// Blocks in a quote, in a list item, with empty lines, with no content, and one no backlog takes.
const NOTE: &str = "> ```rust
> let a = 1;
>
> fn b() {}
> ```

- item

  ```rust
  let c;

  mut d
  ```

```rust
```

```nope
let e
```

```rs
/* f */ g();
```
";

#[test]
fn lex_backlog_gives_the_marks_block_marks_gives_on_the_pending_blocks() {
    let markdown = parse(NOTE);
    assert_eq!(markdown.code_blocks.len(), 5);
    let pending = pending(&[0, 1, 2, 4], Language::Rust);

    let lexed = lex_backlog(backlog(NOTE, &markdown, &pending));

    let expected: Vec<_> = pending
        .iter()
        .map(|&(index, _)| {
            let block = &markdown.code_blocks[index];
            let marks = block_marks(NOTE, &markdown.spans, block);
            (block.range.clone(), block.shape, marks)
        })
        .collect();
    let coloured = expected.iter().filter(|(_, _, marks)| !marks.is_empty());
    assert_eq!(coloured.count(), 3);
    assert_eq!(lexed, expected);
}

#[test]
fn a_block_cut_inside_a_bash_conditional_leaves_the_next_block_in_commands() {
    let text = "```bash\n[[ a &&\n```\n\n```bash\n[[ a =~ (b\n```\n\n```bash\nls x\n```\n";
    let markdown = parse(text);

    let lexed = lex_backlog(backlog(
        text,
        &markdown,
        &pending(&[0, 1, 2], Language::Bash),
    ));

    let ls = text.find("ls x").expect("the last block's line");
    let at = ByteOffset::new;
    assert_eq!(
        lexed[2].2,
        [
            (at(ls)..at(ls + 2), TokenClass::Function),
            (at(ls + 3)..at(ls + 4), TokenClass::String)
        ]
    );
}

#[test]
fn lex_pending_lexes_every_pending_block_across_backlogs() {
    let half = TASK_BYTES / 2;
    let text = [
        rust_block(half),
        rust_block(half),
        rust_block(half),
        rust_block(64),
    ]
    .join("\n");
    let markdown = parse(&text);
    let indices = [0, 2, 3];
    assert_eq!(taken(&text, &indices), 2);

    let lexed = lex_pending(&text, &markdown, &pending(&indices, Language::Rust));

    let ranges: Vec<_> = lexed.iter().map(|(range, _, _)| range.clone()).collect();
    let expected: Vec<_> = indices
        .iter()
        .map(|&index| markdown.code_blocks[index].range.clone())
        .collect();
    assert_eq!(ranges, expected);
    assert!(lexed.iter().all(|(_, _, marks)| !marks.is_empty()));
}
