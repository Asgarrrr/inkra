//! `⌫`'s Known limits from L3, one refusing input each: the judge refuses every candidate, so the
//! plain key goes in (list editing spec, D5, Known limits).

use super::tests::backspace;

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
