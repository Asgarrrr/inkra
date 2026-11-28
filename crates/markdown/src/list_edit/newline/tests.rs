//! `↩` per rule, each case written `text` with `|` for the caret (list editing spec, D2, D3, D8).

use inkra_text::ByteOffset;

use super::continue_list;
use crate::parse;
use crate::structure::FALLBACKS;
use crate::testing::edited;

/// `case`'s text after `↩` at its `|`, with `|` at the caret; `None` for the plain key.
fn enter(case: &str) -> Option<String> {
    let caret = case.find('|').expect("a caret");
    let text = case.replacen('|', "", 1);
    let edit = continue_list(&text, &parse(&text), ByteOffset::new(caret))?;
    let (mut out, caret) = edited(&text, &edit);
    out.insert(caret, '|');
    Some(out)
}

fn check(cases: &[(&str, &str)]) {
    for &(case, want) in cases {
        assert_eq!(enter(case).as_deref(), Some(want), "{case:?}");
    }
}

#[test]
fn past_an_items_text_the_next_sibling_continues_it() {
    check(&[
        ("- a|", "- a\n- |"),
        ("* a|", "* a\n* |"),
        ("+ a|", "+ a\n+ |"),
        ("1. a|", "1. a\n2. |"),
        ("1) a|", "1) a\n2) |"),
        ("09. a|", "09. a\n10. |"),
        ("01. a|", "01. a\n02. |"),
        ("- - a|", "- - a\n  - |"),
        ("-   a|", "-   a\n-   |"),
        ("-\ta|", "-\ta\n-\t|"),
        ("- a\n  - b|", "- a\n  - b\n  - |"),
        ("- a\n\t- b|", "- a\n\t- b\n    - |"),
        ("  - a|", "  - a\n  - |"),
    ]);
}

#[test]
fn a_task_continues_as_an_unchecked_task() {
    check(&[
        ("- [ ] a|", "- [ ] a\n- [ ] |"),
        ("- [x] a|", "- [x] a\n- [ ] |"),
        ("* [X] a|", "* [X] a\n* [ ] |"),
        ("1. [x] a|", "1. [x] a\n2. [ ] |"),
        ("- [ ]  a|", "- [ ]  a\n- [ ] |"),
    ]);
}

/// The text after the caret goes to the new item; the blanks before it go.
#[test]
fn inside_an_items_text_the_item_splits() {
    check(&[
        ("- it|em", "- it\n- |em"),
        ("- a |b", "- a\n- |b"),
        ("- a|b\nc", "- a\n- |b\nc"),
        ("- it|em\n  - c", "- it\n- |em\n  - c"),
        ("1. [x] a|b", "1. [x] a\n2. [ ] |b"),
    ]);
}

#[test]
fn a_quoted_item_continues_in_its_quote() {
    check(&[
        ("> - a|", "> - a\n> - |"),
        ("> 1. [x] a|", "> 1. [x] a\n> 2. [ ] |"),
        ("> > - a|", "> > - a\n> > - |"),
        (">- a|", ">- a\n> - |"),
        ("  > - a|", "  > - a\n  > - |"),
        (">\t- a|", ">\t- a\n>   - |"),
    ]);
}

/// The lines the item holds below move with the new item, which takes its children (decision 6).
#[test]
fn the_new_item_takes_the_lines_below() {
    // The blanks after the caret go as the blanks before it do, so no child moves.
    check(&[
        ("- a|    b", "- a\n- |b"),
        ("- b| c\n  - a", "- b\n- |c\n  - a"),
        ("- b|\tc\n  - a", "- b\n- |c\n  - a"),
        ("- b|      c\n  - a", "- b\n- |c\n  - a"),
    ]);
    check(&[
        ("- a|\n  - c", "- a\n- |\n  - c"),
        ("- a|\n  b", "- a\n- |\n  b"),
        ("- a\n- |\n  - c", "- a\n- \n- |\n  - c"),
        ("- a\n-|\n  - c", "- a\n-\n- |\n  - c"),
        ("- a\n-      |\n  - c", "- a\n- \n- |\n  - c"),
        ("- a|\n  ```\n  x\n  ```", "- a\n- |\n  ```\n  x\n  ```"),
    ]);
}

/// A lazy line right below an empty new marker line would leave the list, so it takes the new
/// item's container prefix.
#[test]
fn a_lazy_line_below_an_empty_marker_line_takes_the_container_prefix() {
    check(&[
        ("- a|\nb", "- a\n- |\n  b"),
        ("> - a|\nb", "> - a\n> - |\n>   b"),
        ("-   a|\n  b", "-   a\n-   |\n    b"),
        ("- a|\nb\nc", "- a\n- |\n  b\nc"),
        ("> - a|\n  b", "> - a\n> - |\n>   b"),
    ]);
}

#[test]
fn past_blank_lines_the_new_item_keeps_the_lines_below_in_the_list() {
    check(&[
        ("- a|\n\n  b", "- a\n\n- |\n  b"),
        ("- a|\n\n\n  b", "- a\n\n\n- |\n  b"),
        ("> - a|\n>\n>   b", "> - a\n>\n> - |\n>   b"),
        ("- a |\n\n  b", "- a\n\n- |\n  b"),
    ]);
    // Nothing the item holds follows the blank lines: the new item goes right below.
    check(&[
        ("- a|\n\n- b", "- a\n- |\n\n- b"),
        ("- a|\n\npara", "- a\n- |\n\npara"),
    ]);
}

/// A wider marker moves its content column, so the moved lines shift with it (D7).
#[test]
fn a_wider_marker_shifts_the_lines_it_takes() {
    check(&[
        ("9. a|\n   - c", "9. a\n10. |\n    - c"),
        ("9. a|\n   b\n\n   c", "9. a\n10. |\n    b\n\n    c"),
        ("9. a|\nb", "9. a\n10. |\n    b"),
        ("9. a|b\n   c", "9. a\n10. |b\n    c"),
        ("9. a|\n\n   b", "9. a\n\n10. |\n    b"),
        ("9. a|\n\t- c", "9. a\n10. |\n\t - c"),
        ("> 9. a|\n>    - c", "> 9. a\n> 10. |\n>     - c"),
        (
            "9. a|\n   ```\n   x\n   ```",
            "9. a\n10. |\n    ```\n    x\n    ```",
        ),
    ]);
}

/// Each `↩` is one hunk unless it moves lines that change, so `⌘Z` puts the caret back (D9).
#[test]
fn a_continuation_with_nothing_to_shift_is_one_hunk() {
    for case in ["- a|\n  - c", "- a|\n\n  b", "1. a|\n   b"] {
        let caret = case.find('|').expect("a caret");
        let text = case.replacen('|', "", 1);
        let edit = continue_list(&text, &parse(&text), ByteOffset::new(caret));
        assert_eq!(edit.map(|edit| edit.hunks.len()), Some(1), "{case:?}");
    }
}

/// An empty item above the text could not interrupt a paragraph, so a first item gets a blank
/// line above instead.
#[test]
fn at_an_items_text_start_a_sibling_or_a_blank_line_goes_above() {
    check(&[
        ("- a\n- |b", "- a\n- \n- |b"),
        ("1. a\n2. |b", "1. a\n2. \n2. |b"),
        ("- [x] a\n- [x] |b", "- [x] a\n- [ ] \n- [x] |b"),
        ("> - a\n> - |b", "> - a\n> - \n> - |b"),
        ("- a\n  - b\n  - |c", "- a\n  - b\n  - \n  - |c"),
        ("- a\n  - b\n- |c", "- a\n  - b\n- \n- |c"),
        ("para\n- |abc", "para\n\n- |abc"),
        ("- p\n  - |abc", "- p\n\n  - |abc"),
        ("> para\n> - |abc", "> para\n>\n> - |abc"),
        ("- |a", "- \n- |a"),
        ("> - |a", "> - \n> - |a"),
        ("-   |a", "-   \n-   |a"),
        ("1. a\n\npara\n\n2. |x", "1. a\n\npara\n\n2. \n2. |x"),
    ]);
}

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
    ]);
    // Another kind, or a paragraph between, keeps two lists.
    check(&[
        ("1. a\n- |\n2) a", "1. a\n|\n2) a"),
        ("1. a\n\npara\n- |\n1. a", "1. a\n\npara\n|\n1. a"),
        ("1. a\n# h\n- |\n1. a", "1. a\n# h\n|\n1. a"),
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
        ("> para\n> - |", "> para\n> |"),
    ]);
    assert_eq!(enter("- p\n  |- "), None, "before its text start");
    assert_eq!(enter("para\n2. b|"), None, "a lazy number holds text");
}

/// The box lies before the heading's text, so the leaf is the first that reaches the line's text
/// (J1 amendment 4).
#[test]
fn an_empty_marker_under_a_task_outdents() {
    check(&[("- [ ] p\n  - |", "- [ ] p\n- |")]);
}

/// The exemption covers the kind of the leaf the fallback line ends, never a line below it, nor a
/// quote depth or a holder: each of these edits would break one (D10, the exemption).
#[test]
fn a_fallback_item_whose_exit_breaks_a_line_takes_the_plain_key() {
    for case in [
        // `x` would turn into indented code.
        "para\n* |\n    x",
        "para\n* |\n    x\n    y\n\nnext",
        // `lazy` would leave `a`.
        "- a\n  * |\nlazy",
        "- a\n  para\n  * |\nlazy",
        // `lazy` would leave the quote.
        "> para\n> * |\nlazy",
        // `9. a` would turn from HTML into the paragraph the fallback `9. -` ends.
        "- a\n  - <!--| c\n    9. a\n    9. - ",
        // `z` would turn into a heading whose underline is no fallback line.
        "> - [a]: /u\nz\n>   9. -|--\n> - a",
        // The fallback `-` would turn into indented code in the new item.
        "- a|\n      - ",
        // The fence would open below the fallback `10. -`, where the paragraph ends.
        "- a\n10. \nz\n10. a\n10. - |\n    ```\n    x\n    ```",
    ] {
        assert_eq!(enter(case), None, "{case:?}");
    }
}

#[test]
fn a_held_line_goes_on_in_its_item() {
    check(&[
        ("- a\n  b|", "- a\n  b\n  |"),
        ("- a\n  b |c", "- a\n  b\n  |c"),
        ("- a\n  b|\n  c", "- a\n  b\n  |\n  c"),
        ("- a\n  - b\n    c|", "- a\n  - b\n    c\n    |"),
        ("- a\n  - b\n\n  c|", "- a\n  - b\n\n  c\n  |"),
        ("-   a\n    b|", "-   a\n    b\n    |"),
        ("- a\nb|", "- a\nb\n  |"),
        ("> - a\nb|", "> - a\nb\n>   |"),
        ("- [ ] a\n  b|", "- [ ] a\n  b\n  |"),
    ]);
    // A lazy line below a blank new line takes the container prefix, so it stays in the item.
    check(&[
        ("- a\n  b|\nz", "- a\n  b\n  |\n  z"),
        ("- a\nb|\nz", "- a\nb\n  |\n  z"),
        ("1. a\n   9. a|\nz", "1. a\n   9. a\n   |\n   z"),
        ("> - a\n>   b|\nz", "> - a\n>   b\n>   |\n>   z"),
        ("- a\n  b|c\nz", "- a\n  b\n  |c\nz"),
        ("- a\n  b|\n- c", "- a\n  b\n  |\n- c"),
    ]);
}

/// The line the caret leaves turns blank, so it keeps its quote part alone, trimmed.
#[test]
fn at_a_held_lines_text_start_the_line_left_keeps_its_quote_part() {
    check(&[
        ("- a\n  |b", "- a\n\n  |b"),
        ("> - a\n>   |b", "> - a\n>\n>   |b"),
        ("> > - a\n> >   |b", "> > - a\n> >\n> >   |b"),
        ("> - a\n|b", "> - a\n>\n>   |b"),
        ("- a\n|b", "- a\n\n  |b"),
    ]);
}

#[test]
fn a_code_line_goes_on_in_its_block() {
    check(&[
        ("- [ ] a\n  ```\n  x|", "- [ ] a\n  ```\n  x\n  |"),
        ("- a\n\n      x|", "- a\n\n      x\n      |"),
        ("- a\n  ```\n|\n  x", "- a\n  ```\n\n  |\n  x"),
        ("> ```\n> x|", "> ```\n> x\n> |"),
        ("> ```\n> x\n> |", "> ```\n> x\n>\n> |"),
        ("> - a\n>   ```\n>   x|", "> - a\n>   ```\n>   x\n>   |"),
    ]);
}

#[test]
fn a_fence_on_a_marker_line_opens_a_code_line_in_its_item() {
    check(&[
        ("- ```rust|", "- ```rust\n  |"),
        ("> - ```|", "> - ```\n>   |"),
        ("10. ```|", "10. ```\n    |"),
    ]);
}

#[test]
fn a_code_block_outside_every_item_and_quote_takes_the_plain_key() {
    for case in ["```\nx|", "```\n|", "    x|", "```\n- |"] {
        assert_eq!(enter(case), None, "{case:?}");
    }
}

#[test]
fn a_quote_line_continues_its_quote() {
    check(&[
        ("> a|", "> a\n> |"),
        ("> > a|", "> > a\n> > |"),
        ("> a |b", "> a\n> |b"),
        ("> |a", ">\n> |a"),
        (">a|", ">a\n> |"),
        ("  > a|", "  > a\n  > |"),
        ("> a\nb|", "> a\nb\n> |"),
        ("> > a\nb|", "> > a\nb\n> > |"),
        // A lazy line shows no `>`; the line left takes the quote's.
        ("> a\n|b", "> a\n>\n> |b"),
        ("> > a\n|b", "> > a\n> >\n> > |b"),
    ]);
    // A lazy line below a blank new line takes the quote's `>`, so it stays in the quote.
    check(&[
        ("> a|\nz", "> a\n> |\n> z"),
        ("> a\nb|\nz", "> a\nb\n> |\n> z"),
    ]);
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

#[test]
fn before_a_text_start_the_plain_key_goes_in() {
    for case in ["|- a", "> |- a", "|> a", "- a\n|  b", "|"] {
        assert_eq!(enter(case), None, "{case:?}");
    }
}

/// An item that is no gutter item lies past the outer item's text start.
#[test]
fn a_line_holding_an_opener_past_its_text_start_takes_the_plain_key() {
    for case in ["- > - a|", "- > a|", "- a\n\n  > b|", "> - > - a|"] {
        assert_eq!(enter(case), None, "{case:?}");
    }
}

#[test]
fn a_plain_line_takes_the_plain_key() {
    for case in ["a|", "a\nb|", "# a|", "a\n\n|"] {
        assert_eq!(enter(case), None, "{case:?}");
    }
}

/// A marker in front matter or an HTML block is no markdown marker (D8).
#[test]
fn a_marker_in_a_skipped_range_takes_the_plain_key() {
    for case in ["---\ntags:\n  - |\n---\nbody", "<div>\n- |\n</div>"] {
        assert_eq!(enter(case), None, "{case:?}");
    }
}

/// Rule 3 reads an indented code block on a marker line as it reads a fence: accepted, rare.
#[test]
fn indented_code_on_a_marker_line_opens_a_line_at_the_item_text() {
    check(&[("-     code|", "-     code\n  |")]);
}

/// `↩` reads the caret's line once at most; the judge reads each line of a leaf where a kept line
/// changes kind once more, here the two lines of `para`'s heading (J1 amendment 5).
#[test]
fn enter_runs_one_fallback_pass_at_most() {
    let cases = [
        ("para\n- |", 3),
        ("- a|", 1),
        ("> a|", 1),
        ("a|", 1),
        ("- a\n  b|", 1),
    ];
    for (case, passes) in cases.into_iter().chain([("```\nx|", 1)]) {
        FALLBACKS.set(0);
        enter(case);
        assert!(FALLBACKS.get() <= passes, "{case:?}");
    }
}

/// Trailing blanks above the lines an item holds go with the cut.
#[test]
fn trailing_blanks_above_held_lines_go_with_the_cut() {
    check(&[("- a |\n  b", "- a\n- |\n  b")]);
}

/// Rule 7's blank line keeps the quote part without the blank after its last `>`.
#[test]
fn a_blank_line_above_a_quoted_first_item_drops_the_blank_after_its_quote() {
    check(&[("> para\n> 1. |abc", "> para\n>\n> 1. |abc")]);
}

/// A blank line between two items lies in neither.
#[test]
fn a_blank_line_between_items_takes_the_plain_key() {
    for case in ["- a\n|\n- b", "1. a\n|\n2. b"] {
        assert_eq!(enter(case), None, "{case:?}");
    }
}

/// An underline's `-` is an empty marker whose text start lies past it (D8, rule 9).
#[test]
fn before_an_underlines_marker_the_plain_key_goes_in() {
    assert_eq!(enter("para\n|-"), None);
}

/// The split would leave `9. a` under a paragraph it cannot interrupt, so `↩` refuses (D10, the
/// held-heading regression).
#[test]
fn a_split_that_would_turn_an_item_into_text_takes_the_plain_key() {
    assert_eq!(enter("10. a\n\t#| h\n\t9. a"), None);
}

/// The line's head changes its block: `<` is no HTML and continues `a`; the heading `a\nz\n---`
/// loses `a` to a paragraph (J1 amendment 4).
#[test]
fn a_split_that_changes_the_head_of_its_line_takes_the_plain_key() {
    for case in ["> - a\n> <|div>", "- [ ] a\n|z\n  ---"] {
        assert_eq!(enter(case), None, "{case:?}");
    }
}

/// The exit ends the quote and the list in it; the lines below open both again (J1 amendment 1).
#[test]
fn an_exit_from_a_quote_restarts_the_list_that_crosses_it() {
    check(&[
        ("> 1. \n>\n>|\n> 1. a", "> 1. \n>\n|\n> 1. a"),
        ("> - a\n> - \n>\n>|\n> - c", "> - a\n> - \n>\n|\n> - c"),
    ]);
}

/// The Known limits that fallback notes reach, each a refusal P0b names (D8, Known limits).
#[test]
fn a_known_limit_around_a_fallback_line_takes_the_plain_key() {
    for case in [
        // `fallback_below`: the fallback marker would open as an item.
        "- a|\n  - ",
        "- a\n  b|\n  - ",
        "- a\n  * |\n  - ",
        // `paragraph_below_fallback`: `a` would turn into indented code.
        "- a\n  10. |\n      a",
        // `code_below`: `c` would turn into indented code.
        "- a\n  b|\n      c",
        // A fallback item above a blank line is an empty item above one (`empty_above_blank`).
        "- a\n  - |\n\n  - a",
        // `splits_unread_box`: the box before a heading's text is no box.
        "- [| ] b c\n  - ",
    ] {
        assert_eq!(enter(case), None, "{case:?}");
    }
}

/// Each named refusal of the Known limits, and the opener a split commits (Known limits).
#[test]
fn a_known_limit_that_refuses_takes_the_plain_key() {
    for case in [
        // `1000000000.` is no marker.
        "999999999. a|",
        // `empty_above_blank`: `c` would stay past the blank line, outside the item.
        "- a\n  - |\n\n  - c",
        // `unheld_quoted_code`: the split would move `x` out of the code.
        ">     |x",
        // `splits_opener`: `- x` would open an item.
        "- a\n  b|- x",
        // `splits_fence`: the fence would take `x` in, or let it go.
        "- a|```\n  x",
        "- a\n  `|``\n  x\n  ```",
    ] {
        assert_eq!(enter(case), None, "{case:?}");
    }
    check(&[("- a|# h", "- a\n- |# h")]);
}
