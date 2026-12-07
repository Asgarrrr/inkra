use std::ops::Range;

use super::numbered;
use crate::list_edit::hunk;
use crate::list_edit::oracle::{FRESH, Read, indented, oracle, outdented};
use crate::testing::apply;

/// What D6 says of the numbers `hunks` write on `text`, the items `want` meant.
fn numbers(text: &str, hunks: &[(Range<usize>, &str)], want: &[Read]) -> Result<(), String> {
    let hunks: Vec<_> = hunks
        .iter()
        .map(|(range, text)| hunk(range.clone(), (*text).to_owned()))
        .collect();
    numbered(text, &apply(text, &hunks), want)
}

/// What D6 says of `new`, written over `text`, the items `want` meant.
fn judged(text: &str, new: &str, want: &[Read]) -> Result<(), String> {
    numbered(text, new, want)
}

/// `text`'s items with `at` twice: `↩` adds an item beside it.
fn added(text: &str, at: usize) -> Vec<Read> {
    let mut want = oracle(text).0;
    want.insert(at, want[at]);
    want
}

/// `text`'s items without `at`: `⌫` removes it.
fn removed(text: &str, at: usize) -> Vec<Read> {
    let mut want = oracle(text).0;
    want.remove(at);
    want
}

/// `⇥` on each item of `run` in turn, each new list named apart, as a selection means it.
fn indented_run(text: &str, run: &[usize]) -> Vec<Read> {
    let mut want = oracle(text).0;
    for (step, &at) in run.iter().enumerate() {
        want = indented(text, &want, at).expect("a previous sibling");
        for item in want.iter_mut().filter(|item| item.list == FRESH) {
            item.list = FRESH - 1 - step;
        }
    }
    want
}

/// `⇧⇥` on `at`, or `↩`'s outdent of an empty child (D3).
fn outdented_at(text: &str, at: usize) -> Vec<Read> {
    outdented(text, &oracle(text).0, at).expect("a parent")
}

/// `↩` past `1. a` renumbers the sibling below the new item.
#[test]
fn the_sibling_below_a_new_item_is_renumbered() {
    let (text, want) = ("1. a\n2. b", added("1. a\n2. b", 0));
    assert!(numbers(text, &[(4..4, "\n2. "), (5..6, "3")], &want).is_ok());
    assert!(numbers(text, &[(4..4, "\n2. ")], &want).is_err());
}

/// A list numbered by hand, `1. 1. 1.`, keeps its numbers below a new item.
#[test]
fn a_hand_numbered_list_is_left_alone() {
    let text = "1. a\n1. b\n1. c";
    let want = added(text, 0);
    assert!(numbers(text, &[(4..4, "\n2. ")], &want).is_ok());
    let renumbered = [(4..4, "\n2. "), (5..6, "3"), (10..11, "4")];
    assert!(numbers(text, &renumbered, &want).is_err());
}

/// G1: a renumbered sibling keeps the width its leading zeros gave it: `08. a|\n09. b` gives
/// `09. \n10. b`, and `1. a|\n02. b` gives `2. \n03. b`, padded to `02.`, not to the new `2.`.
#[test]
fn a_renumbered_sibling_keeps_its_own_padding() {
    let text = "08. a\n09. b";
    let want = added(text, 0);
    assert!(numbers(text, &[(5..5, "\n09. "), (6..8, "10")], &want).is_ok());
    assert!(numbers(text, &[(5..5, "\n09. ")], &want).is_err());
    let text = "1. a\n02. b";
    let want = added(text, 0);
    assert!(numbers(text, &[(4..4, "\n2. "), (5..7, "03")], &want).is_ok());
    assert!(numbers(text, &[(4..4, "\n2. "), (5..7, "3")], &want).is_err());
}

/// `⌫` on a first item leaves its text above the next sibling, which restarts at `1`, the one
/// number that opens a list under text (Q1).
#[test]
fn a_first_item_removed_under_its_text_restarts_the_list() {
    let (text, want) = ("1. a\n2. b", removed("1. a\n2. b", 0));
    assert!(numbers(text, &[(0..3, ""), (5..6, "1")], &want).is_ok());
    assert!(numbers(text, &[(0..3, "")], &want).is_err());
}

/// Past a blank line, the next sibling of a removed first item takes the list's start (Q1).
#[test]
fn a_first_item_removed_past_a_blank_line_keeps_the_start() {
    let (text, want) = ("5. a\n\n6. b", removed("5. a\n\n6. b", 0));
    assert!(numbers(text, &[(0..3, ""), (6..7, "5")], &want).is_ok());
    assert!(numbers(text, &[(0..3, ""), (6..7, "1")], &want).is_err());
}

/// A sibling the walk would number past nine digits opens no item: no edit is right.
#[test]
fn a_number_past_nine_digits_is_no_marker() {
    let text = "999999998. a\n999999999. b";
    let want = added(text, 0);
    let new = (12..12, "\n999999999. ");
    assert!(numbers(text, &[new.clone(), (13..22, "1000000000")], &want).is_err());
    assert!(numbers(text, &[new], &want).is_err());
}

/// The walk starts below the edit: siblings above it keep their numbers, in sequence or not.
#[test]
fn the_walk_starts_below_the_edit() {
    let text = "1. a\n5. b\n6. c";
    let want = added(text, 1);
    assert!(numbers(text, &[(9..9, "\n6. "), (10..11, "7")], &want).is_ok());
    assert!(numbers(text, &[(5..6, "2"), (9..9, "\n3. "), (10..11, "4")], &want).is_err());
}

/// The walk stops at the first sibling out of sequence before the edit.
#[test]
fn the_walk_stops_at_a_gap() {
    let text = "1. a\n2. b\n5. c";
    let want = added(text, 0);
    assert!(numbers(text, &[(4..4, "\n2. "), (5..6, "3")], &want).is_ok());
    assert!(numbers(text, &[(4..4, "\n2. "), (5..6, "3"), (10..11, "4")], &want).is_err());
}

/// `↩` at a text start adds the item above, at the caret item's number, which moves down one.
#[test]
fn an_item_added_above_takes_the_caret_items_number() {
    let text = "1. a\n2. b";
    let want = added(text, 0);
    assert!(numbers(text, &[(0..1, "1. \n2"), (5..6, "3")], &want).is_ok());
    assert!(numbers(text, &[(0..0, "1. \n")], &want).is_err());
}

/// `⇥` moves an item into a list of its own at `1`, and renumbers the list it leaves.
#[test]
fn an_indented_item_restarts_and_its_old_list_closes_up() {
    let text = "1. a\n2. b\n3. c";
    let (items, _) = oracle(text);
    let want = indented(text, &items, 1).expect("a previous sibling");
    assert!(numbers(text, &[(5..6, "   1"), (10..11, "2")], &want).is_ok());
    assert!(numbers(text, &[(5..6, "   1")], &want).is_err());
    assert!(numbers(text, &[(5..6, "   2"), (10..11, "2")], &want).is_err());
}

/// G1: a renumbered sibling written with no leading zero narrows: `10.` becomes `9.`, not `09.`.
#[test]
fn an_unpadded_sibling_narrows() {
    let (text, want) = ("8. a\n9. b\n10. c", removed("8. a\n9. b\n10. c", 1));
    assert!(numbers(text, &[(5..7, "  "), (10..12, "9")], &want).is_ok());
    assert!(numbers(text, &[(5..7, "  "), (10..12, "09")], &want).is_err());
}

/// A child list `⌫` hands to the item above restarts at `1` right under its text, and keeps its
/// start past a blank line (D5's examples).
#[test]
fn a_handed_over_child_list_restarts_under_text_alone() {
    let text = "- a\n- \n  3. c";
    let want = removed(text, 1);
    assert!(numbers(text, &[(3..6, ""), (9..10, "1")], &want).is_ok());
    assert!(numbers(text, &[(3..6, "")], &want).is_err());
    let text = "- a\n\n- \n  3. c";
    let want = removed(text, 1);
    assert!(numbers(text, &[(4..7, "")], &want).is_ok());
    assert!(numbers(text, &[(4..7, ""), (10..11, "1")], &want).is_err());
}

/// E5: a bare first child keeps its number under text, which reads it as text anyway: `↩` then
/// `⌫` on `- a|\n  9. ` gives it back (D5, D8).
#[test]
fn an_empty_first_child_keeps_its_number() {
    let text = "- a\n- \n  9. ";
    let want = removed(text, 1);
    assert!(numbers(text, &[(3..6, "")], &want).is_ok());
    assert!(numbers(text, &[(3..6, ""), (9..10, "1")], &want).is_err());
}

/// `↩` mid-text splits a line: the item keeps the line its marker is on, the new one opens below.
#[test]
fn a_split_line_keeps_its_marker_above() {
    let text = "1. a b\n2. c";
    let want = added(text, 0);
    assert!(numbers(text, &[(4..5, "\n2. "), (7..8, "3")], &want).is_ok());
    assert!(numbers(text, &[(4..5, "\n2. ")], &want).is_err());
}

/// A line the edit leaves whole keeps its place, though an equal line below it is split.
#[test]
fn a_split_line_under_an_equal_one_keeps_the_lines_above() {
    let text = "1. b c\n2. b c";
    let want = added(text, 1);
    assert_eq!(judged(text, "1. b c\n2. b\n3. c", &want), Ok(()));
    assert!(judged(text, "1. b c\n2. b\n2. c", &want).is_err());
}

/// E4: an adopted run restarts at `1`, an empty first item too: `⇧⇥` on `- b` adopts `9. `.
#[test]
fn e4_an_adopted_empty_first_item_restarts() {
    let text = "- a\n  - b\n  9. ";
    let want = outdented_at(text, 1);
    assert_eq!(judged(text, "- a\n- b\n  1. ", &want), Ok(()));
    assert!(judged(text, "- a\n- b\n  9. ", &want).is_err());
}

/// E4: `↩` on a bare marker under `- a`, a fallback line, moves its item beside `a` (D3, D8); the
/// list below it is adopted and restarts at `1`.
#[test]
fn e4_an_outdent_on_enter_restarts_the_adopted_list() {
    let text = "- a\n  - \n  9. ";
    let want = added(text, 0);
    assert_eq!(judged(text, "- a\n- \n  1. ", &want), Ok(()));
    assert!(judged(text, "- a\n- \n  9. ", &want).is_err());
}

/// E4 (G8): an adopted list with a blank line above it moves with the block and keeps its numbers.
#[test]
fn e4_an_adopted_list_under_a_blank_line_keeps_its_numbers() {
    let text = "- a\n  - b\n\n  9. c";
    let want = outdented_at(text, 1);
    assert_eq!(judged(text, "- a\n- b\n\n  9. c", &want), Ok(()));
    assert!(judged(text, "- a\n- b\n\n  1. c", &want).is_err());
}

/// E1: a handed list that goes on the heir's last list of its kind keeps its numbers (D5, R1).
#[test]
fn e1_a_handed_list_joining_the_heirs_list_keeps_its_numbers() {
    let text = "- a\n  1. x\n- \n  3. c";
    let want = removed(text, 2);
    assert_eq!(judged(text, "- a\n  1. x\n  3. c", &want), Ok(()));
    assert!(judged(text, "- a\n  1. x\n  1. c", &want).is_err());
    assert!(judged(text, "- a\n  1. x\n  2. c", &want).is_err());
}

/// E5: the empty exception is `⌫`'s hand-over alone: an adopted empty item and an empty first
/// item under text restart at `1`.
#[test]
fn e5_the_empty_exception_is_the_hand_overs_alone() {
    let text = "- a\n  1. b\n  2. ";
    let want = outdented_at(text, 1);
    assert_eq!(judged(text, "- a\n- b\n  1. ", &want), Ok(()));
    assert!(judged(text, "- a\n- b\n  2. ", &want).is_err());
    let text = "5. a\n6. ";
    let want = removed(text, 0);
    assert_eq!(judged(text, "a\n1. ", &want), Ok(()));
    assert!(judged(text, "a\n6. ", &want).is_err());
    assert!(judged(text, "a\n5. ", &want).is_err());
}

/// G9: a handed task item is no bare marker: under text it restarts at `1`.
#[test]
fn g9_a_handed_task_item_restarts_under_text() {
    let text = "- a\n- \n  9. [ ] ";
    let want = removed(text, 1);
    assert_eq!(judged(text, "- a\n  1. [ ] ", &want), Ok(()));
    assert!(judged(text, "- a\n  9. [ ] ", &want).is_err());
}

/// G9, measured: under a paragraph, a task item past `1` reads as text and one at `1` opens; a
/// bare marker opens at neither. So `9. [ ]` and `1. [ ]` read apart, and D5's empty exception
/// holds for a marker with nothing after it alone.
#[test]
fn g9_a_task_box_reads_as_content_under_a_paragraph() {
    let opens = |text: String| !oracle(&text).0.is_empty();
    for delimiter in ['.', ')'] {
        assert!(!opens(format!("a\n9{delimiter} [x] ")));
        assert!(opens(format!("a\n1{delimiter} [x] ")));
        assert!(!opens(format!("a\n9{delimiter} [ ] ")));
        assert!(opens(format!("a\n1{delimiter} [ ] ")));
        assert!(!opens(format!("a\n9{delimiter} ")));
        assert!(!opens(format!("a\n1{delimiter} ")));
    }
}

/// G3: a first item right under paragraph text is `1.`, though its old number was out of
/// sequence; the walk goes on below it.
#[test]
fn g3_the_restart_beats_the_stop_rule() {
    let text = "5. a\n9. b\n10. c";
    let want = removed(text, 0);
    assert_eq!(judged(text, "a\n1. b\n2. c", &want), Ok(()));
    assert!(judged(text, "a\n9. b\n10. c", &want).is_err());
    assert!(judged(text, "a\n1. b\n10. c", &want).is_err());
}

/// G4: only paragraph text forces `1.`: under a thematic break the list keeps its start.
#[test]
fn g4_a_rule_above_is_no_paragraph_text() {
    let text = "> 9. ---\n> 10. ---";
    let want = removed(text, 0);
    assert_eq!(judged(text, "> ---\n> 9. ---", &want), Ok(()));
    assert!(judged(text, "> ---\n> 1. ---", &want).is_err());
}

/// G5: a handed list under a fence keeps its numbers.
#[test]
fn g5_a_handed_list_under_a_fence_keeps_its_numbers() {
    let text = "- a\n- \n  ```\n  x\n  ```\n  3. c";
    let want = removed(text, 1);
    assert_eq!(
        judged(text, "- a\n  ```\n  x\n  ```\n  3. c", &want),
        Ok(())
    );
    assert!(judged(text, "- a\n  ```\n  x\n  ```\n  1. c", &want).is_err());
}

/// Paragraph text in another container is not right above: under `- a`'s text, a list at no
/// indent keeps its start.
#[test]
fn a_paragraph_in_another_container_is_no_text_above() {
    let text = "- a\n5. \n6. b";
    let want = removed(text, 1);
    assert_eq!(judged(text, "- a\n5. b", &want), Ok(()));
    assert!(judged(text, "- a\n1. b", &want).is_err());
}

/// A lazy line is paragraph text right above: `⌫` on `1.` hands `9.` over under the lazy `z`.
#[test]
fn a_lazy_line_above_is_paragraph_text() {
    let text = "1. > q\nz\n   9. b";
    let want = removed(text, 0);
    assert_eq!(judged(text, "> q\nz\n1. b", &want), Ok(()));
    assert!(judged(text, "> q\nz\n9. b", &want).is_err());
}

/// E2: `⇥`'s join pads to the last child's width.
#[test]
fn e2_a_join_pads_to_the_lists_width() {
    let text = "1. a\n   01. x\n2. b";
    let want = indented(text, &oracle(text).0, 2).expect("a previous sibling");
    assert_eq!(judged(text, "1. a\n   01. x\n   02. b", &want), Ok(()));
    assert!(judged(text, "1. a\n   01. x\n   2. b", &want).is_err());
}

/// G2: a moved item takes the width of the list it joins, not its own padding.
#[test]
fn g2_a_moved_item_takes_the_width_of_the_list_it_joins() {
    let text = "8. a\n   01. b";
    let want = outdented_at(text, 1);
    assert_eq!(judged(text, "8. a\n9. b", &want), Ok(()));
    assert!(judged(text, "8. a\n09. b", &want).is_err());
}

/// E3: a moved run counts up from its first number, whatever numbers it had: from `1` in a list
/// of its own, from `2` when it joins a list that ends at `1`.
#[test]
fn e3_a_moved_run_counts_up() {
    let text = "1. a\n2. b\n9. c\n10. d";
    let want = indented_run(text, &[1, 2]);
    assert_eq!(judged(text, "1. a\n   1. b\n   2. c\n2. d", &want), Ok(()));
    assert!(judged(text, "1. a\n   1. b\n   9. c\n2. d", &want).is_err());
    let text = "1. a\n   1. x\n2. b\n5. c";
    let want = indented_run(text, &[2, 3]);
    assert_eq!(
        judged(text, "1. a\n   1. x\n   2. b\n   3. c", &want),
        Ok(())
    );
    assert!(judged(text, "1. a\n   1. x\n   2. b\n   5. c", &want).is_err());
}

/// G6: the stop rule holds for an adopted run's walk too.
#[test]
fn g6_an_adopted_run_stops_at_a_gap() {
    let text = "- a\n  1. b\n  2. c\n  9. d";
    let want = outdented_at(text, 1);
    assert_eq!(judged(text, "- a\n- b\n  1. c\n  9. d", &want), Ok(()));
    assert!(judged(text, "- a\n- b\n  1. c\n  2. d", &want).is_err());
}

/// E6: the delimiter is part of the number: a moved item takes the one of the list it joins, and
/// a list of another delimiter is another list.
#[test]
fn e6_the_delimiter_is_part_of_the_number() {
    let text = "1) a\n   1. x\n2) b";
    let want = indented(text, &oracle(text).0, 2).expect("a previous sibling");
    assert_eq!(judged(text, "1) a\n   1. x\n   2. b", &want), Ok(()));
    assert!(judged(text, "1) a\n   1. x\n   2) b", &want).is_err());
    let text = "1. a\n2. b\n3) c";
    let want = added(text, 0);
    assert_eq!(judged(text, "1. a\n2. \n3. b\n3) c", &want), Ok(()));
    assert!(judged(text, "1. a\n2. \n3) b\n3) c", &want).is_err());
}

/// One final text gives one verdict, whatever hunks write it.
#[test]
fn one_final_text_gives_one_verdict_whatever_the_hunks() {
    let text = "1. a\n2. b";
    let want = added(text, 0);
    let shapes: [&[(Range<usize>, &str)]; 4] = [
        &[(4..4, "\n2. "), (5..6, "3")],
        &[(4..4, "\n2. "), (5..8, "3. ")],
        &[(5..9, "2. \n3. b")],
        &[(4..6, "\n2. \n3")],
    ];
    for hunks in shapes {
        assert_eq!(numbers(text, hunks, &want), Ok(()), "{hunks:?}");
    }
}

/// An added item opens on the line the edit wrote, not on an old fallback line above it: `⇧⇥` on
/// the last of two bare markers under `1. a`.
#[test]
fn an_added_item_opens_on_the_line_the_edit_wrote() {
    let text = "1. a\n   - \n   b\n   - ";
    let want = added(text, 0);
    assert_eq!(judged(text, "1. a\n   - \n   b\n2. ", &want), Ok(()));
    assert!(judged(text, "1. a\n   - \n   b\n3. ", &want).is_err());
    let text = "1. a\n   2. \n   b\n   - ";
    let want = added(text, 0);
    assert_eq!(judged(text, "1. a\n   2. \n   b\n2. ", &want), Ok(()));
    assert!(judged(text, "1. a\n   2. \n   b\n3. ", &want).is_err());
    assert!(judged(text, "1. a\n   2. \n   b\n7. ", &want).is_err());
}

/// G7: a removed item that was itself a jump: the sibling below takes the previous sibling's number
/// plus one.
#[test]
fn g7_a_removed_jump_closes_up_from_the_number_above() {
    let text = "1. a\n5. \n6. b";
    let want = removed(text, 1);
    assert_eq!(judged(text, "1. a\n\n2. b", &want), Ok(()));
    assert!(judged(text, "1. a\n\n6. b", &want).is_err());
}

mod hand;

/// The children an item `↩` adds takes from the old one keep their numbers (decision 6, D6).
#[test]
fn the_children_an_added_item_takes_keep_their_numbers() {
    let text = "1. ***\n   5. x";
    let want = added(text, 0);
    assert_eq!(judged(text, "1. ***\n2. \n   5. x", &want), Ok(()));
    assert!(judged(text, "1. ***\n2. \n   1. x", &want).is_err());
}
