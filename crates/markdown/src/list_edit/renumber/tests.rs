//! The walk per case, through the keys that start one: `⇧⇥` on its adopted siblings, `⌫` on the
//! list it hands over. Each case is written `text` with `|` for the caret; clause ids are those of
//! `l4/D6-consolidated.md` (list editing spec, D6, D7).

use inkra_text::ByteOffset;

use crate::list_edit::{outdent_items, remove_markup};
use crate::testing::edited;
use crate::{ItemEdit, parse};

/// `case`'s text and its caret.
fn split(case: &str) -> (String, ByteOffset) {
    let caret = case.find('|').expect("a caret");
    (case.replacen('|', "", 1), ByteOffset::new(caret))
}

/// `case`'s text after `⇧⇥` at its caret; `None` when nothing commits.
fn shift_tab(case: &str) -> Option<String> {
    let (text, caret) = split(case);
    match outdent_items(&text, &parse(&text), caret..caret)? {
        ItemEdit::Edit(edit) => Some(edited(&text, &edit).0),
        ItemEdit::Nothing => None,
    }
}

/// `case`'s text after `⌫` at its caret; `None` for the plain key.
fn backspace(case: &str) -> Option<String> {
    let (text, caret) = split(case);
    let edit = remove_markup(&text, &parse(&text), caret)?;
    Some(edited(&text, &edit).0)
}

fn check(key: fn(&str) -> Option<String>, cases: &[(&str, &str)]) {
    for &(case, want) in cases {
        assert_eq!(key(case).as_deref(), Some(want), "{case:?}");
    }
}

/// Section 4, the stop rule (G6): past its first, the walk reaches a sibling only if it was the
/// previous one plus one before the edit.
#[test]
fn a_walk_stops_at_the_first_sibling_out_of_sequence() {
    check(
        shift_tab,
        &[
            ("- a\n  1. b|\n  2. c\n  9. d", "- a\n- b\n  1. c\n  9. d"),
            (
                "- a\n  1. b|\n  2. c\n  3. d\n  9. e",
                "- a\n- b\n  1. c\n  2. d\n  9. e",
            ),
        ],
    );
    check(
        backspace,
        &[(
            "- a\n- |\n  3. x\n  4. y\n  9. z",
            "- a\n  1. x\n  2. y\n  9. z",
        )],
    );
}

/// Section 3 (S1): an adopted run that joins a list counts on from it, past the stop rule.
#[test]
fn an_adopted_run_that_joins_a_list_counts_on_from_it() {
    check(
        shift_tab,
        &[
            (
                "- a\n  1. b|\n     1. x\n  5. c",
                "- a\n- b\n  1. x\n  2. c",
            ),
            (
                "- a\n  - b|\n\n    5. x\n  6. c",
                "- a\n- b\n\n  5. x\n  6. c",
            ),
        ],
    );
}

/// Section 5, a join (D-c): every adopted item takes the digit count of the sibling it joins.
#[test]
fn an_adopted_run_that_joins_takes_the_joined_digit_count() {
    check(
        shift_tab,
        &[(
            "- a\n  - b|\n\n    01. x\n  1. c\n  2. d",
            "- a\n- b\n\n  01. x\n  02. c\n  03. d",
        )],
    );
}

/// Section 5, a restart and the walk it heads (P2): `1`, `2`, unpadded.
#[test]
fn a_restart_and_its_walk_write_unpadded() {
    check(
        shift_tab,
        &[("- a\n  1. b|\n  02. c\n  03. d", "- a\n- b\n  1. c\n  2. d")],
    );
    check(
        backspace,
        &[("- a\n- |\n  05. x\n  06. y", "- a\n  1. x\n  2. y")],
    );
}

/// Sections 1 and 5 (S3): a number whose value does not change keeps its bytes, padding included,
/// on a restart.
#[test]
fn a_restarted_number_whose_value_stays_keeps_its_bytes() {
    check(
        shift_tab,
        &[(
            "- a\n  - b|\n  01. c\n  02. d",
            "- a\n- b\n  01. c\n  02. d",
        )],
    );
}

/// S3 on a join: the joined digit count does not rewrite a value that stays (D-c).
#[test]
fn a_joined_number_whose_value_stays_keeps_its_bytes() {
    check(
        shift_tab,
        &[(
            "- a\n  - b|\n    1. x\n  02. c\n  3. d",
            "- a\n- b\n  1. x\n  02. c\n  3. d",
        )],
    );
}

/// S3 on a handed-over list.
#[test]
fn a_handed_over_number_whose_value_stays_keeps_its_bytes() {
    check(backspace, &[("- a\n- |\n  01. a", "- a\n  01. a")]);
}

/// Section 2, a handed-over list (D5, D-a): a bare first marker keeps its number; a definition
/// above restarts it.
#[test]
fn a_handed_over_list_restarts_unless_its_first_marker_is_bare() {
    check(
        backspace,
        &[
            ("- a\n- |\n  9. ", "- a\n  9. "),
            ("- [a]: /u\n- |\n  3. c", "- [a]: /u\n  1. c"),
        ],
    );
}

/// D7: a walked marker whose digit count changes moves its held lines and children with its
/// content column, wider or narrower.
#[test]
fn a_walked_marker_whose_width_changes_shifts_its_lines() {
    check(
        shift_tab,
        &[
            (
                "- a\n  - b|\n\n    9. x\n  9. c\n     y\n     - z",
                "- a\n- b\n\n  9. x\n  10. c\n      y\n      - z",
            ),
            (
                "- a\n  - b|\n  10. c\n      y\n      - z",
                "- a\n- b\n  1. c\n     y\n     - z",
            ),
        ],
    );
    check(
        backspace,
        &[("- a\n- |\n  10. x\n      y", "- a\n  1. x\n     y")],
    );
}
