//! One test per row of the item table (`numbers/table.rs`): each case turns on every part of its
//! row's answer that shows in an output, so a wrong answer fails by the row's name.

use super::{added, indented_run, numbered, outdented_at, removed};
use crate::list_edit::oracle::Read;

/// `new` passes and every one of `wrong` fails, against `want` on `text`.
fn judged(text: &str, want: &[Read], new: &str, wrong: &[&str]) {
    assert_eq!(numbered(text, new, want), Ok(()), "{text:?} gave {new:?}");
    for wrong in wrong {
        assert!(
            numbered(text, wrong, want).is_err(),
            "{text:?} gave {wrong:?}"
        );
    }
}

/// Upper: its own number (S4).
#[test]
fn the_upper_half_keeps_its_own_number() {
    let text = "1. a\n5. b";
    judged(
        text,
        &added(text, 1),
        "1. a\n5. \n6. b",
        &["1. a\n2. \n3. b"],
    );
}

/// Lower: the upper's number plus one, padded as its own, the stop rule not asked (S4, P1).
#[test]
fn the_lower_half_counts_on_from_the_upper_padded_as_its_own() {
    let text = "1. a\n05. b\n9. c";
    judged(
        text,
        &added(text, 1),
        "1. a\n05. \n06. b\n9. c",
        &[
            "1. a\n05. \n6. b\n9. c",
            "1. a\n05. \n05. b\n9. c",
            "1. a\n05. \n06. b\n07. c",
        ],
    );
}

/// First: the start rule, unpadded on a restart, its own padding else, and the stop rule.
#[test]
fn a_first_item_takes_the_start_rule_and_its_stop() {
    let text = "- p\n05. a\n6. b";
    judged(
        text,
        &removed(text, 0),
        "p\n1. a\n2. b",
        &["p\n01. a\n2. b", "p\n05. a\n6. b"],
    );
    let text = "5. a\n\n06. b";
    judged(
        text,
        &removed(text, 0),
        "a\n\n05. b",
        &["a\n\n5. b", "a\n\n06. b"],
    );
    let text = "5. a\n\n9. b";
    judged(text, &removed(text, 0), "a\n\n9. b", &["a\n\n5. b"]);
}

/// Moved: the previous sibling plus one, padded as the join, the stop rule not asked (E2, P3).
#[test]
fn a_moved_item_counts_on_padded_as_the_join() {
    let text = "1. a\n   01. x\n7. b";
    judged(
        text,
        &indented_run(text, &[2]),
        "1. a\n   01. x\n   02. b",
        &["1. a\n   01. x\n   2. b", "1. a\n   01. x\n   7. b"],
    );
}

/// Joining: an adopted item that joins a list counts up from it, out of sequence or not, padded as
/// the join (S1, S5).
#[test]
fn an_adopted_item_joining_a_list_counts_up_padded_as_the_join() {
    let text = "1. ***\n   10. ***\n       10. q\n   1. c";
    judged(
        text,
        &outdented_at(text, 1),
        "1. ***\n2. ***\n   10. q\n   11. c",
        &["1. ***\n2. ***\n   10. q\n   1. c"],
    );
    let text = "- a\n  - b\n\n    05. x\n  9. c";
    judged(
        text,
        &outdented_at(text, 1),
        "- a\n- b\n\n  05. x\n  06. c",
        &["- a\n- b\n\n  05. x\n  6. c", "- a\n- b\n\n  05. x\n  9. c"],
    );
}

/// Adopted: the run pads as its join, and the stop rule holds (D-c, G6).
#[test]
fn an_adopted_run_pads_as_its_join_and_stops_at_a_gap() {
    let text = "- a\n  - b\n\n    05. x\n  9. c\n  10. d";
    judged(
        text,
        &outdented_at(text, 1),
        "- a\n- b\n\n  05. x\n  06. c\n  07. d",
        &["- a\n- b\n\n  05. x\n  06. c\n  7. d"],
    );
    let text = "- a\n  1. b\n  2. c\n  9. d";
    judged(
        text,
        &outdented_at(text, 1),
        "- a\n- b\n  1. c\n  9. d",
        &["- a\n- b\n  1. c\n  2. d"],
    );
}

/// Handed over: the previous sibling plus one, padded as the run, and the stop rule (D5, D6).
#[test]
fn a_handed_run_counts_on_padded_as_the_run_and_stops_at_a_gap() {
    let text = "- a\n- \n  3. c\n  04. d\n  9. e";
    judged(
        text,
        &removed(text, 1),
        "- a\n  1. c\n  2. d\n  9. e",
        &[
            "- a\n  1. c\n  02. d\n  9. e",
            "- a\n  1. c\n  04. d\n  9. e",
            "- a\n  1. c\n  2. d\n  3. e",
        ],
    );
}

/// Walked: the previous sibling plus one, at the digit count of the sibling above, and the stop
/// rule (D-b, section 5).
#[test]
fn a_walked_sibling_counts_on_at_the_digit_count_of_the_sibling_above() {
    let text = "1. a\n   1. x\n   2. y\n02. b";
    judged(
        text,
        &removed(text, 0),
        "a\n1. x\n2. y\n3. b",
        &["a\n1. x\n2. y\n03. b", "a\n1. x\n2. y\n02. b"],
    );
    let text = "1. a\n   1. x\n   2. y\n07. b";
    judged(
        text,
        &removed(text, 0),
        "a\n1. x\n2. y\n07. b",
        &["a\n1. x\n2. y\n03. b"],
    );
}

/// Untouched: a sibling no walk reaches keeps its number (F2).
#[test]
fn a_sibling_no_walk_reaches_keeps_its_number() {
    let text = "- a\n  - b\n    1. x\n\n  5. c";
    judged(
        text,
        &outdented_at(text, 1),
        "- a\n- b\n  1. x\n\n  5. c",
        &["- a\n- b\n  1. x\n\n  2. c"],
    );
}
