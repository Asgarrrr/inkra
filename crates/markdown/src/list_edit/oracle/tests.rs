use inkra_text::ByteOffset;

use super::{
    blocks, caret_item, indented, is_fallback_line, oracle, quotes_kept, read_in, relaxed,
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
