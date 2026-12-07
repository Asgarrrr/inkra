//! Which lists an outdent adopts, and where an adopted run starts: S1 and S2 of `l4/D6-consolidated.md`.

use super::{added, numbered, outdented_at};

/// S1 (D4, R1): an adopted run that joins the list the moved item's block ends with takes its next
/// numbers, its own out of sequence or not.
#[test]
fn s1_an_adopted_run_joining_a_list_counts_up_from_it() {
    let text = "- a\n  - b\n\n    5. x\n  6. c";
    let want = outdented_at(text, 1);
    assert_eq!(numbered(text, "- a\n- b\n\n  5. x\n  6. c", &want), Ok(()));
    assert!(numbered(text, "- a\n- b\n\n  5. x\n  1. c", &want).is_err());
    let text = "1. ***\n   10. ***\n       10. q\n   1. c";
    let want = outdented_at(text, 1);
    assert_eq!(
        numbered(text, "1. ***\n2. ***\n   10. q\n   11. c", &want),
        Ok(())
    );
    assert!(numbered(text, "1. ***\n2. ***\n   10. q\n   1. c", &want).is_err());
}

/// S1: an adopted run of another kind than the list the block ends with opens a list, at `1`.
#[test]
fn s1_an_adopted_run_of_another_kind_restarts() {
    let text = "- a\n  - b\n    1) ***\n  5. c";
    let want = outdented_at(text, 1);
    assert_eq!(numbered(text, "- a\n- b\n  1) ***\n  1. c", &want), Ok(()));
    assert!(numbered(text, "- a\n- b\n  1) ***\n  5. c", &want).is_err());
}

/// S2: `↩` on a setext underline adopts the bullet right below it; `10.` is the rest of the block
/// and keeps its start.
#[test]
fn s2_a_list_further_down_the_block_keeps_its_start() {
    let text = "1. a\n   - \n   - \n   10. ";
    let want = added(text, 0);
    assert_eq!(numbered(text, "1. a\n2. \n   - \n   10. ", &want), Ok(()));
    assert!(numbered(text, "1. a\n2. \n   - \n   1. ", &want).is_err());
}

/// S2 (L2 amendment 3): the child list right below the run is adopted, and restarts.
#[test]
fn s2_the_list_right_below_the_run_is_adopted() {
    let text = "- a\n  - b\n  9. c";
    let want = outdented_at(text, 1);
    assert_eq!(numbered(text, "- a\n- b\n  1. c", &want), Ok(()));
    assert!(numbered(text, "- a\n- b\n  9. c", &want).is_err());
}

/// S2: past an adopted sibling, `9. d` is the rest of the block. The parse holds `c`'s paragraph
/// in `c`'s item, the list in `b`'s alone: not under paragraph text, so it keeps `9.`.
#[test]
fn s2_a_list_below_an_adopted_siblings_text_keeps_its_start() {
    let text = "- a\n  - b\n  - c\n  9. d";
    let want = outdented_at(text, 1);
    assert_eq!(numbered(text, "- a\n- b\n  - c\n  9. d", &want), Ok(()));
    assert!(numbered(text, "- a\n- b\n  - c\n  1. d", &want).is_err());
}

/// S2, D-d (review B1): the first child list below the run holds the adoption slot, adopted or not.
/// With a blank line above `5. c` it is not adopted, and `7. d` further down is not adopted either.
#[test]
fn s2_no_list_below_a_first_child_list_with_a_blank_line_above_is_adopted() {
    let text = "- a\n  - b\n\n  5. c\n  # h\n  7. d";
    let want = outdented_at(text, 1);
    assert_eq!(
        numbered(text, "- a\n- b\n\n  5. c\n  # h\n  7. d", &want),
        Ok(())
    );
    assert!(numbered(text, "- a\n- b\n\n  5. c\n  # h\n  1. d", &want).is_err());
}
