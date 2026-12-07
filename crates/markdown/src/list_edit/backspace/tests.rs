//! `⌫` per rule, each case written `text` with `|` for the caret (list editing spec, D5, D7,
//! D8).

use inkra_text::ByteOffset;

use super::properties::round_trip;
use super::remove_markup;
use crate::list_edit::check::COPIES;
use crate::parse;
use crate::structure::FALLBACKS;
use crate::testing::edited;

/// `case`'s text after `⌫` at its `|`, with `|` at the caret; `None` for the plain key.
pub(in crate::list_edit) fn backspace(case: &str) -> Option<String> {
    let caret = case.find('|').expect("a caret");
    let text = case.replacen('|', "", 1);
    let edit = remove_markup(&text, &parse(&text), ByteOffset::new(caret))?;
    let (mut out, caret) = edited(&text, &edit);
    out.insert(caret, '|');
    Some(out)
}

pub(super) fn check(cases: &[(&str, &str)]) {
    for &(case, want) in cases {
        assert_eq!(backspace(case).as_deref(), Some(want), "{case:?}");
    }
}

/// Rule 1's first candidate: the line goes with the `\n` before it (D5).
#[test]
fn an_empty_marker_line_goes_with_the_newline_before_it() {
    check(&[
        ("- a\n- |", "- a|"),
        ("1. a\n2. |", "1. a|"),
        ("- a\n- [ ] |", "- a|"),
        ("- a\n  - b\n  - |", "- a\n  - b|"),
        ("- a\n- |  ", "- a|"),
        ("- a\n\n- |", "- a\n|"),
        ("> - a\n> - |", "> - a|"),
        ("> > - a\n> > - |", "> > - a|"),
    ]);
}

/// On a note's first line only the item part goes, and its held lines take no shift (D5).
#[test]
fn on_a_notes_first_line_only_the_item_part_goes() {
    check(&[
        ("- |", "|"),
        ("- [ ] |", "|"),
        ("1. |", "|"),
        ("> - |", "> |"),
        ("- |\n  - c", "|\n  - c"),
    ]);
}

/// Its held lines go to the item above, its previous sibling else its parent, at that item's
/// content column (D5, D7).
#[test]
fn an_empty_marker_lines_held_lines_go_to_the_item_above() {
    check(&[
        ("- a\n- |\n  - c", "- a|\n  - c"),
        ("- a\n- |\n  c\n\n  d", "- a|\n  c\n\n  d"),
        ("- x\n\n  - |\n    - c", "- x\n|\n  - c"),
        ("1. a\n\n   - |\n     - c", "1. a\n|\n   - c"),
        ("9. a\n10. |\n    - c", "9. a|\n   - c"),
        ("10. a\n11. |\n    - c", "10. a|\n    - c"),
        ("1.   a\n2. |\n   - c", "1.   a|\n     - c"),
        ("> - a\n> - |\n>   - c", "> - a|\n>   - c"),
        ("- a\n- |\n  ```\n  x\n  ```", "- a|\n  ```\n  x\n  ```"),
        ("- a\n- |\n  - \na", "- a|\n  - \na"),
    ]);
}

/// Under the paragraph above, a list past `1` would read as text, so it restarts at `1`; a blank
/// line above leaves the numbers (D5).
#[test]
fn an_ordered_child_list_under_text_renumbers_from_one() {
    check(&[
        ("- a\n- |\n  3. c", "- a|\n  1. c"),
        ("- a\n- |\n  3. c\n  4. d", "- a|\n  1. c\n  2. d"),
        ("- a\n- |\n  3) c\n  7) d", "- a|\n  1) c\n  7) d"),
        ("- a\n- |\n  9. c\n  10. d", "- a|\n  1. c\n  2. d"),
        ("- a\n- |\n  10. c\n      x", "- a|\n  1. c\n     x"),
        ("- a\n\n- |\n  3. c", "- a\n|\n  3. c"),
        ("- a\n- |\n  9. ", "- a|\n  9. "),
    ]);
}

/// A child list that goes on the heir's last list of its kind keeps its numbers: it follows that
/// list, not text (D5, R1).
#[test]
fn a_child_list_that_joins_the_heirs_list_keeps_its_numbers() {
    check(&[("- a\n  1. x\n- |\n  3. c", "- a\n  1. x|\n  3. c")]);
}

/// Rule 1's second candidate: the first made `z` a lazy line of `a`, so the line stays blank (D5).
#[test]
fn an_empty_marker_line_above_a_lazy_line_stays_blank() {
    check(&[
        ("- a\n- |\nz", "- a\n|\nz"),
        ("> - a\n> - |\nz", "> - a\n> |\nz"),
    ]);
}

/// An item on its parent's marker line has no line of its own: its marker alone goes, and its
/// lines go to the parent (D5, rule 1).
#[test]
fn an_empty_item_on_its_parents_marker_line_loses_its_marker_alone() {
    check(&[
        ("- - |", "- |"),
        ("> 1. - |", "> 1. |"),
        ("- a\n- - |", "- a\n- |"),
        ("- - |\n    - c", "- |\n  - c"),
    ]);
}

#[test]
fn a_tasks_box_goes_with_the_blank_after_it() {
    check(&[
        ("- [ ] |abc", "- |abc"),
        ("- [x] |a", "- |a"),
        ("1. [x] |a", "1. |a"),
        ("* [X] |a", "* |a"),
        ("> - [ ] |a", "> - |a"),
        ("- a\n  - [x] |b", "- a\n  - |b"),
        ("- [ ] |a\n  - c", "- |a\n  - c"),
    ]);
}

/// Rule 3 with a previous sibling, in a tight list: the marker and its blanks turn to spaces up
/// to that sibling's content column, so the text joins it (decision 3 of 2026-11-27).
#[test]
fn in_a_tight_list_the_marker_turns_to_spaces_to_the_siblings_column() {
    check(&[
        ("- a\n- |b", "- a\n  |b"),
        ("-   a\n- |b", "-   a\n    |b"),
        ("9. a\n10. |b", "9. a\n   |b"),
        ("> - a\n> - |b", "> - a\n>   |b"),
        ("- x\n  - a\n  - |b", "- x\n  - a\n    |b"),
        ("- a\n- |b\n  - c", "- a\n  |b\n  - c"),
        ("10. a\n11. |# h\n    - c", "10. a\n    |# h\n    - c"),
    ]);
}

/// Rule 3 in a loose list: the text becomes a paragraph of the sibling, and the list stays whole.
#[test]
fn in_a_loose_list_the_marker_turns_to_spaces_to_the_siblings_column() {
    check(&[
        ("1. a\n\n2. |b\n\n3. c", "1. a\n\n   |b\n\n3. c"),
        ("- a\n\n- |b", "- a\n\n  |b"),
        ("1. a\n\n2.\t|b", "1. a\n\n   |b"),
        ("> 1. a\n>\n> 2. |b", "> 1. a\n>\n>    |b"),
        ("-   a\n\n- |b\n  - c", "-   a\n\n    |b\n    - c"),
    ]);
}

/// Rule 3 on a first item: its marker and blanks go, the text lands at the marker's column, and
/// its lines go there too (D5; Open question 12).
#[test]
fn a_first_items_marker_and_blanks_go() {
    check(&[
        ("- |a", "|a"),
        ("10) |a", "|a"),
        ("- a\n  - |b", "- a\n  |b"),
        ("> - |a", "> |a"),
        ("- - |a", "- |a"),
        ("10. |b\n    - c", "|b\n- c"),
        ("- |b\n  - c", "|b\n- c"),
        ("- x\n  - |b\n    - c", "- x\n  |b\n  - c"),
        ("- |# h", "|# h"),
    ]);
}

/// A marker the parse reads as a setext underline or as text is an empty item: its line goes (D8).
#[test]
fn an_empty_marker_the_parse_reads_as_no_item_loses_its_line() {
    check(&[
        ("- p\n  - |", "- p|"),
        ("- p\n  * |", "- p|"),
        ("1. a\n   1. |", "1. a|"),
        ("para\n- |", "para|"),
        ("> para\n> - |", "> para|"),
    ]);
    for case in ["- p\n  |- ", "para\n2. |b"] {
        assert_eq!(backspace(case), None, "{case:?}");
    }
}

/// Once a fallback line goes, an empty item below it can underline the text above, as an empty
/// item's line going can: it is transient for both (D8).
#[test]
fn an_empty_item_a_gone_fallback_line_leaves_under_text_may_read_as_no_item() {
    check(&[
        ("- a\n  - |\n  - ", "- a|\n  - "),
        ("z\n- |\n- ", "z|\n- "),
        ("\nz\n- |\n- \n- a", "\nz|\n- \n- a"),
        ("- a\n- a\n  - |\n  - \n- a", "- a\n- a|\n  - \n- a"),
        (
            "- a\n  a\n  a\n  - |\n  - \n  ```\n  x\n  ```",
            "- a\n  a\n  a|\n  - \n  ```\n  x\n  ```",
        ),
    ]);
}

#[test]
fn off_a_marker_lines_text_start_the_plain_key_goes_in() {
    for case in [
        "- a|",
        "- a|b",
        "-| a",
        "|- a",
        "> |- a",
        "- |[ ] a",
        "- a\n  |b",
        "- a\n|b",
        "> - a\n>   |b",
        "|a",
        "a\n|b",
        "> |a",
        "|",
        "- a\n|\n- b",
    ] {
        assert_eq!(backspace(case), None, "{case:?}");
    }
}

#[test]
fn a_code_line_takes_the_plain_key() {
    for case in [
        "- a\n  ```\n  |x\n  ```",
        "```\n|- \n```",
        "- a\n\n      |- x",
    ] {
        assert_eq!(backspace(case), None, "{case:?}");
    }
}

/// A marker in front matter or an HTML block is no markdown marker (D8).
#[test]
fn a_marker_in_a_skipped_range_takes_the_plain_key() {
    for case in ["---\ntags:\n  - |\n---\nbody", "<div>\n- |\n</div>"] {
        assert_eq!(backspace(case), None, "{case:?}");
    }
}

/// One parse when the first candidate holds. A fallback line reads its fallback once in the rule
/// and once in the judge's exemption.
#[test]
fn backspace_parses_once_when_its_first_candidate_holds() {
    let cases = [
        ("para\n- |", 2),
        ("- |a", 0),
        ("- a\n- |\n  - c", 0),
        ("- [ ] |a", 0),
        ("- a\n- |b", 0),
    ];
    for (case, passes) in cases {
        COPIES.set(0);
        FALLBACKS.set(0);
        assert!(backspace(case).is_some(), "{case:?}");
        assert_eq!(COPIES.get(), 1, "{case:?}");
        assert!(FALLBACKS.get() <= passes, "{case:?}");
    }
    for case in ["a\n|b", "- a\n  |b"] {
        COPIES.set(0);
        assert_eq!(backspace(case), None, "{case:?}");
        assert_eq!(COPIES.get(), 0, "{case:?}");
    }
}

/// An edit that moves no line is one hunk, so `⌘Z` puts the caret back where it was (D9).
#[test]
fn an_edit_that_moves_no_line_is_one_hunk() {
    for case in [
        "- a\n- |",
        "- [ ] |a",
        "- a\n- |b",
        "- a\n- |\n  - c",
        "- |a",
    ] {
        let caret = case.find('|').expect("a caret");
        let text = case.replacen('|', "", 1);
        let edit = remove_markup(&text, &parse(&text), ByteOffset::new(caret));
        assert_eq!(edit.map(|edit| edit.hunks.len()), Some(1), "{case:?}");
    }
}

/// `↩` past a blank line, then `⌫`, gives the text back with the caret at the end of the line
/// above the removed item: the blank one, past `↩`'s caret (D5, P1; Open question 22).
#[test]
fn enter_past_a_blank_line_then_backspace_leaves_the_caret_on_the_blank_line() {
    let text = "- a\n\n  - > q\n    >\n    > r";
    let pressed = 3;
    let enter = crate::list_edit::continue_list(text, &parse(text), ByteOffset::new(pressed))
        .expect("rule 6 commits");
    let (entered, landed) = edited(text, &enter);
    assert_eq!(entered, "- a\n\n- \n  - > q\n    >\n    > r");
    let back =
        remove_markup(&entered, &parse(&entered), ByteOffset::new(landed)).expect("rule 1 commits");
    assert_eq!(edited(&entered, &back), (text.to_owned(), pressed + 1));
}

/// The known hole (Open question 25): condition 3 and P0a count gutter items alone, so a line that
/// leaves an item inside a nested quote goes unseen. `2.` hands its lines to its sibling `1.`, and
/// as the tabs before their `>`s shift, `q` leaves `c`; P0a accepts the edit. Pinned as it is
/// today.
#[test]
fn known_hole_backspace_takes_a_line_out_of_an_item_in_a_nested_quote() {
    check(&[(
        "> \t1. \n \t> 2. |a\n>   \t> - c\n>\t\t> \t> q",
        "> \t1. \n \t>     |a\n>   \t > - c\n>\t\t > \t> q",
    )]);
}

/// The same hole with no heir and with a parent heir (Open question 25): the cut columns change how
/// far the tab after the inner `>` reaches, so `x` leaves `c` for `d`, or `d` for `c`. Pinned as it
/// is today.
#[test]
fn known_hole_backspace_with_no_sibling_heir_takes_a_line_out_of_an_item_in_a_nested_quote() {
    check(&[
        (
            "- |a\n  > - b\n  >   > - c\n  >   >   - d\n  >   >\n  >   >\t  x",
            "|a\n> - b\n>   > - c\n>   >   - d\n>   >\n>   >\t  x",
        ),
        (
            "- p\n  - |a\n    > - b\n    >   > - c\n    >   >   - d\n    >   >\n    >   >\t  x",
            "- p\n  |a\n  > - b\n  >   > - c\n  >   >   - d\n  >   >\n  >   >\t  x",
        ),
    ]);
}

/// The known hole (Known limits; Open question 27): a transient item is read by its marker line,
/// so an item with a blank marker line that holds text below goes, and its text joins the text
/// above or leaves the item. Pinned as it is today.
#[test]
fn known_hole_backspace_lets_an_item_holding_text_below_a_blank_marker_line_go() {
    check(&[
        ("z\n- |\n* \n  a", "z|\n* \n  a"),
        ("- a\n- |\n  * \n    b", "- a|\n  * \n    b"),
        ("z\n- |\n- \n      x", "z|\n- \n      x"),
    ]);
}

/// The text `↩` at `end`, then `⌫` on the new item, give.
fn entered_then_removed(text: &str, end: usize) -> String {
    let enter = crate::list_edit::continue_list(text, &parse(text), ByteOffset::new(end))
        .expect("rule 6 commits");
    let (entered, landed) = edited(text, &enter);
    let back =
        remove_markup(&entered, &parse(&entered), ByteOffset::new(landed)).expect("a commit");
    edited(&entered, &back).0
}

/// `↩` then `⌫` at the end of a marker line whose marker a tab follows: the lines it holds come
/// back one column right, so a second round trip is no fixed point (L4 batch A, older hole 2).
#[test]
fn known_hole_enter_then_backspace_moves_the_lines_past_a_tab_after_the_marker() {
    assert_eq!(entered_then_removed("1.\ta\n    a", 4), "1.\ta\n     a");
    assert!(round_trip("1.\ta\n    a", 4).is_err());
}

/// `↩` then `⌫` at the end of a marker line over a zero-padded child list: the child's `01.` keeps
/// its value, so it keeps its bytes and the text comes back (S3; L4 batch A, older hole 3).
#[test]
fn enter_then_backspace_keeps_a_child_lists_padding() {
    assert_eq!(entered_then_removed("- a\n  01. a", 3), "- a\n  01. a");
    assert!(round_trip("- a\n  01. a", 3).is_ok());
}
