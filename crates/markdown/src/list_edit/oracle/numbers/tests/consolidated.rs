//! Section 6 of `l4/D6-consolidated.md`: every example with its stated output and a rejected
//! neighbour.

use super::{added, indented_run, numbered, outdented_at, removed};

/// What the example's command means: an item added beside, removed, indented or outdented.
#[derive(Debug, Clone, Copy)]
enum By {
    Added(usize),
    Removed(usize),
    Indented(usize),
    Outdented(usize),
}

/// The examples: text, what the command means, the output stated, rejected neighbours.
const ROWS: &[(&str, By, &str, &[&str])] = &[
    ("5. a\n9. b", By::Removed(0), "a\n1. b", &["a\n9. b"]),
    (
        "5. a\n\n6. b",
        By::Removed(0),
        "a\n\n5. b",
        &["a\n\n6. b", "a\n\n1. b"],
    ),
    ("5. a\n\n9. b", By::Removed(0), "a\n\n9. b", &["a\n\n5. b"]),
    ("5. a\n6. ", By::Removed(0), "a\n1. ", &["a\n5. ", "a\n6. "]),
    (
        "- a\n- \n  9. ",
        By::Removed(1),
        "- a\n  9. ",
        &["- a\n  1. "],
    ),
    (
        "- [a]: /u\n- \n  3. c",
        By::Removed(1),
        "- [a]: /u\n  1. c",
        &["- [a]: /u\n  3. c"],
    ),
    (
        "1. > q\nz\n   9. b",
        By::Removed(0),
        "> q\nz\n9. b",
        &["> q\nz\n1. b"],
    ),
    (
        "> 0. b\nz\n> 1. a",
        By::Removed(0),
        "> b\nz\n> 1. a",
        &["> b\nz\n> 0. a"],
    ),
    (
        "- a\n  1. b\n  2. c\n  9. d",
        By::Outdented(1),
        "- a\n- b\n  1. c\n  9. d",
        &["- a\n- b\n  1. c\n  2. d"],
    ),
    (
        "- a\n  1. b\n     1. x\n  5. c",
        By::Outdented(1),
        "- a\n- b\n  1. x\n  2. c",
        &["- a\n- b\n  1. x\n  5. c", "- a\n- b\n  1. x\n  1. c"],
    ),
    (
        "- a\n  - b\n\n    5. x\n  6. c",
        By::Outdented(1),
        "- a\n- b\n\n  5. x\n  6. c",
        &["- a\n- b\n\n  5. x\n  1. c"],
    ),
    (
        "- a\n  - b\n    1. x\n\n  5. c",
        By::Outdented(1),
        "- a\n- b\n  1. x\n\n  5. c",
        &["- a\n- b\n  1. x\n\n  2. c"],
    ),
    (
        "- a\n  - b\n\n  5. c\n  # h\n  7. d",
        By::Outdented(1),
        "- a\n- b\n\n  5. c\n  # h\n  7. d",
        &[
            "- a\n- b\n\n  5. c\n  # h\n  1. d",
            "- a\n- b\n\n  1. c\n  # h\n  7. d",
        ],
    ),
    (
        "1. a\n\n2. b",
        By::Indented(1),
        "1. a\n\n   1. b",
        &["1. a\n\n   2. b"],
    ),
    (
        "1. a\n   01. x\n2. b",
        By::Indented(2),
        "1. a\n   01. x\n   02. b",
        &["1. a\n   01. x\n   2. b"],
    ),
    (
        "- a\n  - b\n\n    01. x\n  1. c\n  2. d",
        By::Outdented(1),
        "- a\n- b\n\n  01. x\n  02. c\n  03. d",
        &["- a\n- b\n\n  01. x\n  02. c\n  3. d"],
    ),
    (
        "- a\n  1. b\n  02. c\n  03. d",
        By::Outdented(1),
        "- a\n- b\n  1. c\n  2. d",
        &["- a\n- b\n  01. c\n  02. d"],
    ),
    (
        "- p\n05. a\n06. b",
        By::Removed(0),
        "p\n1. a\n2. b",
        &["p\n1. a\n02. b"],
    ),
    (
        "> 99) a\n> 100) b c\n> 104) a",
        By::Added(2),
        "> 99) a\n> 100) b c\n> 104) \n> 105) a",
        &["> 99) a\n> 100) b c\n> 101) \n> 102) a"],
    ),
    (
        "1. a\n5. \n6. b",
        By::Removed(1),
        "1. a\n\n2. b",
        &["1. a\n\n6. b"],
    ),
    (
        "1. a\n   1. x\n2. b",
        By::Removed(0),
        "a\n1. x\n2. b",
        &["a\n1. x\n1. b"],
    ),
    (
        "1. a\n   1. x\n   2. y\n2. b",
        By::Removed(0),
        "a\n1. x\n2. y\n3. b",
        &["a\n1. x\n2. y\n2. b"],
    ),
    (
        "8. a\n9. \n10. c",
        By::Removed(1),
        "8. a\n9. c",
        &["8. a\n09. c", "8. a\n10. c"],
    ),
    (
        "- a\n- \n  01. a",
        By::Removed(1),
        "- a\n  01. a",
        &["- a\n  1. a"],
    ),
];

#[test]
fn the_consolidated_examples_read_as_stated() {
    let mut wrong = Vec::new();
    for &(text, by, right, rejected) in ROWS {
        let want = match by {
            By::Added(at) => added(text, at),
            By::Removed(at) => removed(text, at),
            By::Indented(at) => indented_run(text, &[at]),
            By::Outdented(at) => outdented_at(text, at),
        };
        if let Err(message) = numbered(text, right, &want) {
            wrong.push(format!("rejects {right:?}: {message}"));
        }
        for new in rejected {
            if numbered(text, new, &want).is_ok() {
                wrong.push(format!("{text:?} accepts {new:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
