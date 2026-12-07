//! Which siblings the walk reaches and on which list: D-b of `l4/D6-consolidated.md` and F2.

use super::{numbered, outdented_at, removed};

/// D-b: a kept sibling is walked on the list the result parses. `⌫` on `1. a` hands `x` over, `x`
/// and `b` parse as one list, and `b` takes the number after the handed run.
#[test]
fn d_b_a_kept_sibling_counts_on_the_list_it_parses_in() {
    let text = "1. a\n   1. x\n2. b";
    let want = removed(text, 0);
    assert_eq!(numbered(text, "a\n1. x\n2. b", &want), Ok(()));
    assert!(numbered(text, "a\n1. x\n1. b", &want).is_err());
    let text = "1. a\n   1. x\n   2. y\n2. b";
    let want = removed(text, 0);
    assert_eq!(numbered(text, "a\n1. x\n2. y\n3. b", &want), Ok(()));
    assert!(numbered(text, "a\n1. x\n2. y\n2. b", &want).is_err());
}

/// D-b: the stop rule still reads the numbers before the edit: `5. b` was out of sequence.
#[test]
fn d_b_the_stop_rule_reads_the_numbers_before_the_edit() {
    let text = "1. a\n   1. x\n5. b";
    let want = removed(text, 0);
    assert_eq!(numbered(text, "a\n1. x\n5. b", &want), Ok(()));
    assert!(numbered(text, "a\n1. x\n2. b", &want).is_err());
}

/// F2 (D-b, D-d): a walk starts only below an ordered item added, removed or moved. A child list
/// with a blank line above it is not adopted: it moves with the block and keeps its numbers.
#[test]
fn f2_a_list_no_ordered_edit_reaches_keeps_its_numbers() {
    let text = "- a\n  - b\n    1. x\n\n  5. c";
    let want = outdented_at(text, 1);
    assert_eq!(numbered(text, "- a\n- b\n  1. x\n\n  5. c", &want), Ok(()));
    assert!(numbered(text, "- a\n- b\n  1. x\n\n  2. c", &want).is_err());
    let text = "- a\n  - b\n    01. x\n\n  5. c";
    let want = outdented_at(text, 1);
    assert_eq!(numbered(text, "- a\n- b\n  01. x\n\n  5. c", &want), Ok(()));
    for wrong in [
        "- a\n- b\n  01. x\n\n  02. c",
        "- a\n- b\n  01. x\n\n  2. c",
    ] {
        assert!(numbered(text, wrong, &want).is_err(), "{wrong:?}");
    }
}

/// D-b (sixth corrections): a first item whose number stays starts no walk below it, whatever list
/// it came from: a walk starts below an ordered item added, removed or moved, and the handed `1.`
/// keeps its number, so `99.` below it in the parse keeps its own.
#[test]
fn a_first_item_whose_number_stays_starts_no_walk() {
    let text = "| a |\n| - |\n1) \n   1. > q\n99. ";
    let want = removed(text, 0);
    assert_eq!(numbered(text, "| a |\n| - |\n1. > q\n99. ", &want), Ok(()));
    assert!(numbered(text, "| a |\n| - |\n1. > q\n2. ", &want).is_err());
}

/// N1: a stop ends the walk of its old list's run alone. `5. y` stops the handed run, and `b`, of
/// another old list, is walked on its own grounds.
#[test]
fn n1_a_stop_ends_only_its_old_lists_run() {
    let text = "1. a\n   1. x\n   5. y\n2. b";
    let want = removed(text, 0);
    assert_eq!(numbered(text, "a\n1. x\n5. y\n6. b", &want), Ok(()));
    assert!(numbered(text, "a\n1. x\n5. y\n2. b", &want).is_err());
}
