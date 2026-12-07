//! `↩` on an empty item, a fallback item or an empty quote line: it leaves, outdents or exits
//! (list editing spec, D2 rule 8, D3, D8).

use super::tests::{check, enter};

#[test]
fn an_empty_top_level_item_leaves_the_list() {
    check(&[
        ("- a\n- |", "- a\n|"),
        ("- |", "|"),
        ("- [ ] |", "|"),
        ("1. a\n2. |", "1. a\n|"),
        ("-   |", "|"),
        ("- |  ", "|"),
        ("> - |", "> |"),
        ("> - a\n> - |", "> - a\n> |"),
        ("- a\n- |\n\npara", "- a\n|\n\npara"),
    ]);
}

/// The one item of a list between two lists of one kind goes, and they join, as a blank line
/// typed by hand joins them (Open question 13, owner decision of 2026-11-28).
#[test]
fn an_empty_item_between_two_lists_of_one_kind_joins_them() {
    check(&[
        ("1. a\n- |\n1. a", "1. a\n|\n1. a"),
        ("- a\n* |\n\n- b", "- a\n|\n\n- b"),
        (
            "> 1. a\n> - |\n> 1. b\n> 2. c",
            "> 1. a\n> |\n> 1. b\n> 2. c",
        ),
        ("- a\n  - b\n* |\n- c", "- a\n  - b\n|\n- c"),
        ("> 1. a\n>\n> - |\n>\n> 1. b", "> 1. a\n>\n> |\n>\n> 1. b"),
    ]);
    // Another kind, or a paragraph between, keeps two lists.
    check(&[
        ("1. a\n- |\n2) a", "1. a\n|\n2) a"),
        ("1. a\n\npara\n- |\n1. a", "1. a\n\npara\n|\n1. a"),
        ("1. a\n# h\n- |\n1. a", "1. a\n# h\n|\n1. a"),
    ]);
}

/// Lists in another quote than the item's stay apart once it goes, so it leaves as any empty item
/// does (D3).
#[test]
fn an_empty_item_between_lists_across_a_quote_boundary_leaves_alone() {
    check(&[
        ("> 1. a\n\n- |\n\n1. b", "> 1. a\n\n|\n\n1. b"),
        ("- a\n\n> - |\n\n- b", "- a\n\n> |\n\n- b"),
        ("> - a\n\n- |\n\n> - b", "> - a\n\n|\n\n> - b"),
    ]);
}

/// A nested empty item outdents one level, as `⇧⇥` does; a second `↩` leaves the list (D3).
#[test]
fn an_empty_nested_item_outdents_one_level() {
    check(&[
        ("- a\n  - b\n  - |", "- a\n  - b\n- |"),
        ("- a\n  - b\n  - |\n- c", "- a\n  - b\n- |\n- c"),
        ("- a\n  - b\n    - c\n    - |", "- a\n  - b\n    - c\n  - |"),
        ("> - a\n>   - b\n>   - |", "> - a\n>   - b\n> - |"),
        ("1. a\n   - b\n   - |", "1. a\n   - b\n2. |"),
        ("- a\n  - [ ] b\n  - [ ] |", "- a\n  - [ ] b\n- [ ] |"),
        ("- a\n  - |\n  - c", "- a\n- |\n  - c"),
        ("- a\n  - b\n  - |\n  - c", "- a\n  - b\n- |\n  - c"),
    ]);
    // On its parent's marker line, its own marker goes, which leaves the parent empty.
    check(&[("- - |", "- |"), ("> 1. - |", "> 1. |")]);
}

/// A marker the parse reads as a setext underline or as text is still an empty item: nested, it
/// outdents to its holder's level with its kind; else it leaves the list (D8).
#[test]
fn an_empty_marker_the_parse_reads_as_no_item_outdents_or_leaves() {
    check(&[
        ("- p\n  - |", "- p\n- |"),
        ("- p\n  * |", "- p\n- |"),
        ("- p\n  - |\n- q", "- p\n- |\n- q"),
        // A setext heading above reads as a heading still; only the fallback-ended one is a
        // paragraph.
        ("a\n===\n\n- p\n  - |", "a\n===\n\n- p\n- |"),
        ("1. a\n   1. |", "1. a\n2. |"),
        // The wider marker shifts the lines it takes (D7).
        ("9. a\n   - |\n   - c", "9. a\n10. |\n    - c"),
        ("para\n- |", "para\n|"),
        ("para\n-|", "para\n|"),
        // The innermost of nested markers is the fallback item (decision D8-N).
        ("para\n2. - |", "para\n|"),
        ("> para\n> - |", "> para\n> |"),
        // The indent counts past the quote part.
        (">   - p\n>     - |", ">   - p\n>   - |"),
    ]);
    assert_eq!(enter("- p\n  |- "), None, "before its text start");
    assert_eq!(enter("para\n2. b|"), None, "a lazy number holds text");
}

/// An empty nested item outdents as `⇧⇥` does, and its new siblings below count on (D3, D6).
#[test]
fn an_empty_nested_item_counts_its_new_siblings_on() {
    check(&[
        ("1. a\n   1. |\n2. c", "1. a\n2. |\n3. c"),
        ("1. a\n   1. x\n   2. |\n2. c", "1. a\n   1. x\n2. |\n3. c"),
    ]);
}

/// The box lies before the heading's text, so the leaf is the first that reaches the line's text
/// (J1 amendment 4).
#[test]
fn an_empty_marker_under_a_task_outdents() {
    check(&[("- [ ] p\n  - |", "- [ ] p\n- |")]);
}

#[test]
fn an_empty_quote_line_leaves_its_innermost_quote() {
    check(&[
        ("> |", "|"),
        (">|", "|"),
        ("> > |", "> |"),
        ("> a\n> |", "> a\n|"),
        ("> a\n>   |", "> a\n|"),
    ]);
}

/// The exit ends the quote and the list in it; the lines below open both again (J1 amendment 1).
#[test]
fn an_exit_from_a_quote_restarts_the_list_that_crosses_it() {
    check(&[
        ("> 1. \n>\n>|\n> 1. a", "> 1. \n>\n|\n> 1. a"),
        ("> - a\n> - \n>\n>|\n> - c", "> - a\n> - \n>\n|\n> - c"),
    ]);
}
