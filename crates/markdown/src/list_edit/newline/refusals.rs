//! Where `↩` takes the plain key: rules 4, 9 and 10, and the judge's refusals (list editing
//! spec, D2, D10, Known limits).

use super::tests::{check, enter};
use crate::structure::FALLBACKS;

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
fn a_code_block_outside_every_item_and_quote_takes_the_plain_key() {
    for case in ["```\nx|", "```\n|", "    x|", "```\n- |"] {
        assert_eq!(enter(case), None, "{case:?}");
    }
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

/// The Known limits that fallback notes reach, each a refusal P0b names (D8, Known limits).
#[test]
fn a_known_limit_around_a_fallback_line_takes_the_plain_key() {
    for case in [
        // `fallback_below`: the fallback marker would open as an item below a blank line or an
        // empty fallback item.
        "- a\n  b|\n  - ",
        "- a\n  * |\n  - ",
        // `fallback_child_holds_below`: the fallback child would list with `- c`, hold `x` or
        // the second `1.`, or leave `z` out of the list.
        "- a|\n  - \n  - c",
        "- a|\n  - \n\n  - c",
        "- a|\n  - \n    x",
        "1. a|\n   1. \n   1. ",
        "- a|\n  * \nz",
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

/// Prefixes the generator never writes, so P0b does not measure them: `>` with no space, a quote
/// opener indented by two, continuation text that looks like a marker. Each refuses (Known limits).
#[test]
fn a_prefix_the_generator_never_writes_takes_the_plain_key() {
    for case in [">- - a|", ">   10. a|\n  > a", "1. a|\n   10. a"] {
        assert_eq!(enter(case), None, "{case:?}");
    }
}
