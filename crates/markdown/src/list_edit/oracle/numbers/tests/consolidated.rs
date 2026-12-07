//! Section 6 of `l4/D6-consolidated.md`: every example with its stated output and a rejected
//! neighbour.

use super::{added, indented_run, numbered, outdented_at, removed};
use crate::list_edit::oracle::Read;

/// One example: its text, what the command means, the output stated, and rejected neighbours.
type Row = (
    &'static str,
    Vec<Read>,
    &'static str,
    &'static [&'static str],
);

fn row(
    text: &'static str,
    want: fn(&str) -> Vec<Read>,
    right: &'static str,
    wrong: &'static [&'static str],
) -> Row {
    (text, want(text), right, wrong)
}

#[test]
fn the_consolidated_examples_read_as_stated() {
    let rows: [Row; 24] = {
        [
            row("5. a\n9. b", |t| removed(t, 0), "a\n1. b", &["a\n9. b"]),
            row(
                "5. a\n\n6. b",
                |t| removed(t, 0),
                "a\n\n5. b",
                &["a\n\n6. b", "a\n\n1. b"],
            ),
            row(
                "5. a\n\n9. b",
                |t| removed(t, 0),
                "a\n\n9. b",
                &["a\n\n5. b"],
            ),
            row(
                "5. a\n6. ",
                |t| removed(t, 0),
                "a\n1. ",
                &["a\n5. ", "a\n6. "],
            ),
            row(
                "- a\n- \n  9. ",
                |t| removed(t, 1),
                "- a\n  9. ",
                &["- a\n  1. "],
            ),
            row(
                "- [a]: /u\n- \n  3. c",
                |t| removed(t, 1),
                "- [a]: /u\n  1. c",
                &["- [a]: /u\n  3. c"],
            ),
            row(
                "1. > q\nz\n   9. b",
                |t| removed(t, 0),
                "> q\nz\n9. b",
                &["> q\nz\n1. b"],
            ),
            row(
                "> 0. b\nz\n> 1. a",
                |t| removed(t, 0),
                "> b\nz\n> 1. a",
                &["> b\nz\n> 0. a"],
            ),
            row(
                "- a\n  1. b\n  2. c\n  9. d",
                |t| outdented_at(t, 1),
                "- a\n- b\n  1. c\n  9. d",
                &["- a\n- b\n  1. c\n  2. d"],
            ),
            row(
                "- a\n  1. b\n     1. x\n  5. c",
                |t| outdented_at(t, 1),
                "- a\n- b\n  1. x\n  2. c",
                &["- a\n- b\n  1. x\n  5. c", "- a\n- b\n  1. x\n  1. c"],
            ),
            row(
                "- a\n  - b\n\n    5. x\n  6. c",
                |t| outdented_at(t, 1),
                "- a\n- b\n\n  5. x\n  6. c",
                &["- a\n- b\n\n  5. x\n  1. c"],
            ),
            row(
                "- a\n  - b\n    1. x\n\n  5. c",
                |t| outdented_at(t, 1),
                "- a\n- b\n  1. x\n\n  5. c",
                &["- a\n- b\n  1. x\n\n  2. c"],
            ),
            row(
                "- a\n  - b\n\n  5. c\n  # h\n  7. d",
                |t| outdented_at(t, 1),
                "- a\n- b\n\n  5. c\n  # h\n  7. d",
                &[
                    "- a\n- b\n\n  5. c\n  # h\n  1. d",
                    "- a\n- b\n\n  1. c\n  # h\n  7. d",
                ],
            ),
            row(
                "1. a\n\n2. b",
                |t| indented_run(t, &[1]),
                "1. a\n\n   1. b",
                &["1. a\n\n   2. b"],
            ),
            row(
                "1. a\n   01. x\n2. b",
                |t| indented_run(t, &[2]),
                "1. a\n   01. x\n   02. b",
                &["1. a\n   01. x\n   2. b"],
            ),
            row(
                "- a\n  - b\n\n    01. x\n  1. c\n  2. d",
                |t| outdented_at(t, 1),
                "- a\n- b\n\n  01. x\n  02. c\n  03. d",
                &["- a\n- b\n\n  01. x\n  02. c\n  3. d"],
            ),
            row(
                "- a\n  1. b\n  02. c\n  03. d",
                |t| outdented_at(t, 1),
                "- a\n- b\n  1. c\n  2. d",
                &["- a\n- b\n  01. c\n  02. d"],
            ),
            row(
                "- p\n05. a\n06. b",
                |t| removed(t, 0),
                "p\n1. a\n2. b",
                &["p\n1. a\n02. b"],
            ),
            row(
                "> 99) a\n> 100) b c\n> 104) a",
                |t| added(t, 2),
                "> 99) a\n> 100) b c\n> 104) \n> 105) a",
                &["> 99) a\n> 100) b c\n> 101) \n> 102) a"],
            ),
            row(
                "1. a\n5. \n6. b",
                |t| removed(t, 1),
                "1. a\n\n2. b",
                &["1. a\n\n6. b"],
            ),
            row(
                "1. a\n   1. x\n2. b",
                |t| removed(t, 0),
                "a\n1. x\n2. b",
                &["a\n1. x\n1. b"],
            ),
            row(
                "1. a\n   1. x\n   2. y\n2. b",
                |t| removed(t, 0),
                "a\n1. x\n2. y\n3. b",
                &["a\n1. x\n2. y\n2. b"],
            ),
            row(
                "8. a\n9. \n10. c",
                |t| removed(t, 1),
                "8. a\n9. c",
                &["8. a\n09. c", "8. a\n10. c"],
            ),
            row(
                "- a\n- \n  01. a",
                |t| removed(t, 1),
                "- a\n  01. a",
                &["- a\n  1. a"],
            ),
        ]
    };
    let mut wrong = Vec::new();
    for (text, want, right, rejected) in &rows {
        if let Err(message) = numbered(text, right, want) {
            wrong.push(format!("rejects {right:?}: {message}"));
        }
        for new in *rejected {
            if numbered(text, new, want).is_ok() {
                wrong.push(format!("{text:?} accepts {new:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
