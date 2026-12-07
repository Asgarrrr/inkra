//! Where `numbered` finds each meant item in the result, whatever hunks wrote it.

use std::ops::Range;

use super::{added, numbered, numbers};
use crate::list_edit::oracle::oracle;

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
    assert_eq!(numbered(text, "1. b c\n2. b\n3. c", &want), Ok(()));
    assert!(numbered(text, "1. b c\n2. b\n2. c", &want).is_err());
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
    assert_eq!(numbered(text, "1. a\n   - \n   b\n2. ", &want), Ok(()));
    assert!(numbered(text, "1. a\n   - \n   b\n3. ", &want).is_err());
    let text = "1. a\n   2. \n   b\n   - ";
    let want = added(text, 0);
    assert_eq!(numbered(text, "1. a\n   2. \n   b\n2. ", &want), Ok(()));
    assert!(numbered(text, "1. a\n   2. \n   b\n3. ", &want).is_err());
    assert!(numbered(text, "1. a\n   2. \n   b\n7. ", &want).is_err());
}

/// The children an item `↩` adds takes from the old one keep their numbers (decision 6, D6).
#[test]
fn the_children_an_added_item_takes_keep_their_numbers() {
    let text = "1. ***\n   5. x";
    let want = added(text, 0);
    assert_eq!(numbered(text, "1. ***\n2. \n   5. x", &want), Ok(()));
    assert!(numbered(text, "1. ***\n2. \n   1. x", &want).is_err());
}

/// An item keeps the line its marker stays on when its text moves below it: `↩` before a code
/// block on a marker line writes no marker (rule 3).
#[test]
fn an_item_keeps_the_line_its_marker_stays_on() {
    for (text, new) in [
        ("1.     x", "1. \n       x"),
        ("1. ```\n   x\n   ```", "1. \n   ```\n   x\n   ```"),
    ] {
        assert_eq!(numbered(text, new, &oracle(text).0), Ok(()));
    }
}

/// A meant item's line takes an equal line that no item opens on: `⌫` on a setext underline
/// above an equal bullet line; an item the result loses still has no line.
#[test]
fn a_meant_items_line_outranks_an_equal_line_no_item_opens() {
    let text = "1. a\n   - \n   - \n   10. ";
    assert_eq!(
        numbered(text, "1. a\n   - \n   10. ", &oracle(text).0),
        Ok(())
    );
    let text = "1. a\n2. b\n3. c";
    assert!(numbered(text, "1. a\n2. b", &oracle(text).0).is_err());
}
