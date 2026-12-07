use std::ops::Range;

use inkra_text::ByteOffset;

use super::numbers::numbered;
use super::{
    Read, blocks, caret_item, indented, is_fallback_line, oracle, quotes_kept, read_in, relaxed,
    text_starts,
};
use crate::list_edit::hunk;
use crate::testing::apply;
use crate::{ListEdit, parse};

/// `⇥` on `9. `, written as one hunk that indents and renumbers it, into a line that reads `1.` as
/// text: the meant item may be absent there, though its marker lands past the hunk (R2).
#[test]
fn a_rewritten_marker_on_a_fallback_line_may_be_absent() {
    let text = "1. [a]: /u\n9. ";
    let hunks = vec![hunk(11..12, "   1".to_owned())];
    let new = apply(text, &hunks);
    let edit = ListEdit {
        hunks,
        caret: ByteOffset::new(14),
        parsed: parse(&new),
    };
    let (items, _) = oracle(text);
    let want = indented(text, &items, 1).expect("a previous sibling");
    assert_eq!(relaxed(text, &edit, &new, &want, 11), Ok(()));
}

/// An item meant on a line the result reads as a fallback leaves its children to its own parent,
/// one level up, as D8's transient reading does until text arrives.
#[test]
fn an_absent_items_children_move_up_to_its_parent() {
    let text = "9. a\n1. \n   1. b";
    let hunks = vec![hunk(5..5, "   ".to_owned()), hunk(9..9, "   ".to_owned())];
    let new = apply(text, &hunks);
    let edit = ListEdit {
        hunks,
        caret: ByteOffset::new(8),
        parsed: parse(&new),
    };
    let (items, _) = oracle(text);
    let want = indented(text, &items, 1).expect("a previous sibling");
    assert_eq!(relaxed(text, &edit, &new, &want, 5), Ok(()));
    assert_eq!(
        read_in(&edit, &new, &want),
        [(0, false), (1, true), (1, false)]
    );
}

/// `⇧⇥` on `- b` brings `r`'s quote right under `q`'s, at its column: the two merge, so `r`'s
/// opener no longer opens a quote.
#[test]
fn a_quote_that_merges_into_the_one_above_is_lost() {
    let text = "- a\n  - b\n    > q\n  > r";
    let hunks = vec![hunk(4..6, String::new()), hunk(10..12, String::new())];
    let new = apply(text, &hunks);
    let edit = ListEdit {
        hunks,
        caret: ByteOffset::new(5),
        parsed: parse(&new),
    };
    assert!(quotes_kept(text, &edit, &new).is_err(), "{new:?}");
}

/// A blank line past an item's last line is its parent's: an item's block ends before its range's
/// last line ending (D1).
#[test]
fn a_blank_line_below_an_items_last_line_is_held_by_its_parent() {
    let text = "- a\n  - b\n\n  c";
    let (items, _) = oracle(text);
    assert_eq!(
        caret_item(text, &items, 10).map(|at| items[at].marker),
        Some(0)
    );
}

/// A blank line at the note's end past an item's last line is no item's: the `\n` the oracle
/// appends to parse ends no block (D1).
#[test]
fn a_trailing_blank_line_is_held_by_no_item() {
    let text = "10. b c\n\n";
    let (items, _) = oracle(text);
    assert_eq!(caret_item(text, &items, 8), None);
}

/// A `>` the parse reads as lazy text is no quote marker: the line is no bare marker (D8).
#[test]
fn a_lazy_line_whose_gt_is_text_is_no_fallback_line() {
    let fallback = |text: &str| {
        is_fallback_line(
            text,
            &oracle(text).0,
            (&blocks(text), &text_starts(text)),
            4,
        )
    };
    assert!(fallback("> a\n> 9."));
    assert!(!fallback("> a\n    > 9."));
}

/// What D6 says of the numbers `hunks` write on `text`, the items `want` meant.
fn numbers(text: &str, hunks: &[(Range<usize>, &str)], want: &[Read]) -> Result<(), String> {
    let hunks: Vec<_> = hunks
        .iter()
        .map(|(range, text)| hunk(range.clone(), (*text).to_owned()))
        .collect();
    let new = apply(text, &hunks);
    let edit = ListEdit {
        hunks,
        caret: ByteOffset::new(0),
        parsed: parse(&new),
    };
    numbered(text, &edit, &new, want)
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

/// A renumbered sibling keeps its own digit count: `08. a|\n09. b` gives `09. \n10. b`, and `1. a|\n02.
/// b` gives `2. \n03. b`, padded to `02.`, not to the new `2.`.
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

/// A renumbered sibling written with no leading zero narrows: `10.` becomes `9.`, not `09.`; its
/// own digit count is the width its zeros pad it to.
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

/// An empty first child keeps its number under text, which reads it as text anyway: `↩` then `⌫`
/// on `- a|\n  9. ` gives it back (D5, D8).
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
