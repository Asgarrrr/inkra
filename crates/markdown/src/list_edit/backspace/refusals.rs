//! `⌫`'s Known limits: where the judge refuses every candidate, so the plain key goes in, and the
//! `Limit` the oracle names where P0a accepts a refused candidate (list editing spec, D5, Known
//! limits).

use super::tests::backspace;
use crate::list_edit::check::COPIES;
use crate::list_edit::oracle::{Key, Limit, known_limit};

/// The limit `⌫` meets at `case`'s `|`.
fn limit(case: &str) -> Option<Limit> {
    let at = case.find('|').expect("a caret");
    known_limit(&case.replacen('|', "", 1), at, Key::Backspace)
}

/// `c` would stay a paragraph no item holds (`empty_sibling_above_blank`).
#[test]
fn an_empty_sibling_above_a_blank_line_refuses() {
    assert_eq!(backspace("- \n\n- |\n  c"), None);
}

/// Until L4 renumbers, `2. b` would read as text under `a` (`starts_past_one`). L4 flips it to
/// `a\n1. b`.
#[test]
fn a_next_sibling_left_past_one_under_text_refuses() {
    assert_eq!(backspace("1. |a\n2. b"), None);
}

/// An HTML block runs to a blank line, so `- b` would turn into its text. P0a rejects the
/// candidate too.
#[test]
fn text_left_as_an_html_block_above_an_item_refuses() {
    assert_eq!(backspace("- |<div>\n- b"), None);
}

/// Each `Limit` on its Known limits example: the key judges a candidate and writes nothing, and
/// the oracle names the limit's cause.
#[test]
fn each_known_limit_refuses_with_its_cause_named() {
    for (case, cause) in [
        ("- |b\n- ", Limit::EmptyUnderParagraph),
        ("> 9. |a\n> 1. ", Limit::EmptyUnderParagraph),
        ("- |~~~\n```\nx\n```", Limit::OpenBlockAbove),
        ("- |a\n  <div>\n<div>", Limit::OpenBlockAbove),
        ("- p\n  - |\n    c", Limit::TextAroundFallback),
        (">\t- a\n>\t  - |\n>\t    c", Limit::TextAroundFallback),
        ("z\n- |\n  a\n- ", Limit::TextAroundFallback),
        // An empty item past the line below cannot become the underline, so it frees nothing.
        ("z\n- |\na\n\n- ", Limit::TextAroundFallback),
        ("- p\n  - |\n    c\n\n  - ", Limit::TextAroundFallback),
        ("z\n- |\na\n\nb\n\nc\n\n- ", Limit::TextAroundFallback),
        ("> - |a\n>   >\t  >", Limit::UnjudgedLine),
        (">123) |b c\n>      > r\n  >     - ", Limit::UnjudgedLine),
        (
            "123) |a\n     ```\n     x\n     ```\n     - \n  \t>\t  \t>",
            Limit::UnjudgedLine,
        ),
        ("123) |    x\n    x", Limit::IndentedCodeJoins),
        (
            "- \n  123) |a\n\n           x\n      y",
            Limit::IndentedCodeJoins,
        ),
    ] {
        COPIES.set(0);
        assert_eq!(backspace(case), None, "{case:?}");
        assert!(COPIES.get() > 0, "{case:?}: judged no candidate");
        assert_eq!(limit(case), Some(cause), "{case:?}");
    }
}

/// Each limit reads its cause, not the old text's shape alone: beside each example, a note where
/// the cause is gone commits, and no limit holds.
#[test]
fn a_known_limit_holds_only_where_its_cause_does() {
    for case in [
        // `b` goes to its previous sibling, which the empty item ends.
        "- a\n- |b\n- ",
        // An item with text interrupts the paragraph.
        "- |b\n- c",
        // A closing fence ends the code in the item.
        "- |a\n  ~~~\n  ~~~\n```\ny\n```",
        // A blank line ends the HTML block.
        "- |a\n  <div>\n\n<div>",
        // The previous sibling takes the HTML block, and ends where the item did.
        "- a\n- |b\n  <div>\n<div>",
        // No paragraph lies below the fallback line; an item opens there, or a quote.
        "- p\n  - |",
        "p\n- |\n- q",
        "- p\n  - |\n  > q",
        // The quote line holds no tab, and the lazy line no marker.
        "> - |a\n>   >  >",
        ">123) |b c\n>      > r",
        // The line with a tab lies past the item, or the shift moves no line.
        "- P\n  - |b\n\n>\tx\n>\t\n> y",
        "- a\n- |b\n  > q\n  >\t\n  > r",
        // A fence opens the code below, or closes the code the item ends with.
        "123) |    x\n\n```\ny\n```",
        "123) |```\n     x\n     ```\n    y",
    ] {
        assert!(backspace(case).is_some(), "{case:?}");
        assert_eq!(limit(case), None, "{case:?}");
    }
}
