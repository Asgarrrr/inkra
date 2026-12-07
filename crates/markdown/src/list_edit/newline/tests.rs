//! `↩` per rule, each case written `text` with `|` for the caret: the continuation, rules 6 and 7
//! (list editing spec, D2).

use inkra_text::ByteOffset;

use super::continue_list;
use super::properties::{commits, committed};
use crate::list_edit::check::judging;
use crate::parse;
use crate::testing::edited;

/// `case`'s text after `↩` at its `|`, with `|` at the caret; `None` for the plain key.
pub(super) fn enter(case: &str) -> Option<String> {
    let caret = case.find('|').expect("a caret");
    let text = case.replacen('|', "", 1);
    let edit = continue_list(&text, &parse(&text), ByteOffset::new(caret))?;
    let (mut out, caret) = edited(&text, &edit);
    out.insert(caret, '|');
    Some(out)
}

pub(super) fn check(cases: &[(&str, &str)]) {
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

/// A marker line blank past its marker has its content one column past the marker, whatever its
/// blanks (`CommonMark` 5.2): the line below at that column is held, not lazy.
#[test]
fn an_empty_marker_lines_content_starts_one_past_its_marker() {
    check(&[
        ("- a\n-   |\n  b", "- a\n- \n- |\n  b"),
        ("> - a\n> -   |\n>   b", "> - a\n> - \n> - |\n>   b"),
    ]);
}

/// A quote inside an item continues on the new line, its `>` past the item's content column; the
/// line it opens on takes the plain key (D2, rules 2 and 10).
#[test]
fn a_quote_inside_an_item_continues_past_its_content_column() {
    check(&[
        ("- a\n\n  > q\n  >|", "- a\n\n  > q\n  >\n  > |"),
        ("- a\n\n  > q\n  > r|", "- a\n\n  > q\n  > r\n  > |"),
        ("- a\n\n  > q\n  > r|s", "- a\n\n  > q\n  > r\n  > |s"),
        (
            "> - a\n>\n>   > q\n>   > r|",
            "> - a\n>\n>   > q\n>   > r\n>   > |",
        ),
        (
            "- a\n\n  > > q\n  > > r|",
            "- a\n\n  > > q\n  > > r\n  > > |",
        ),
    ]);
    assert_eq!(enter("- a\n\n  > q|"), None);
}

/// A line that shows fewer of its inner quotes' `>`s than hold it is lazy: below a new blank line
/// it takes them all, in place of the ones it shows (D2).
#[test]
fn a_partly_lazy_line_in_a_quote_inside_an_item_takes_every_inner_quote() {
    check(&[
        (
            "- a\n\n  > > q\n  > > r|\n  > z",
            "- a\n\n  > > q\n  > > r\n  > > |\n  > > z",
        ),
        (
            "- a\n\n  > > q\n  > > r\n  > |z",
            "- a\n\n  > > q\n  > > r\n  > >\n  > > |z",
        ),
        (
            "- a\n\n  > q\n  > r|\n  z",
            "- a\n\n  > q\n  > r\n  > |\n  > z",
        ),
        (
            "- a\n\n  > > q\n  > > r|\n  >   z",
            "- a\n\n  > > q\n  > > r\n  > > |\n  > > z",
        ),
    ]);
}

/// The new line's quote part is the source's bytes through its last `>`, each `>` with the columns
/// it took there, a split tab's included; an open last `>` takes a space (D2).
#[test]
fn the_quote_part_is_written_as_the_source_wrote_it() {
    check(&[
        (">\n \t> > |q", ">\n \t> >\n \t> > |q"),
        ("> > a\n\t> > b|", "> > a\n\t> > b\n\t> > |"),
        ("> > a\n>\t\t> b|", "> > a\n>\t\t> b\n>\t\t>|"),
        (">>a|", ">>a\n>> |"),
    ]);
}

/// An inner quote's `>`s are the ones pulldown-cmark reads, written at the columns past the content
/// they stood at, in spaces: a code line's blanks before its `>` count toward them (D2).
#[test]
fn the_inner_quote_part_is_read_and_written_by_columns() {
    check(&[
        (
            "- a\n\n \t> q\n \t  > r|",
            "- a\n\n \t> q\n \t  > r\n    > |",
        ),
        ("- a\n\n  > q\n      > r|", "- a\n\n  > q\n      > r\n  > |"),
        ("- a\n\n \t> q\n \t> r|", "- a\n\n \t> q\n \t> r\n    > |"),
        ("- > q\n   > |   ```", "- > q\n   >\n   > |   ```"),
        ("- a\n\n  >> q\n  >> r|", "- a\n\n  >> q\n  >> r\n  >> |"),
    ]);
}

/// A marker inside an inner quote is no fallback item: the line is a held line, so it splits in its
/// holder and inner quote (D2 rule 2, D8).
#[test]
fn a_marker_inside_an_inner_quote_splits_as_a_held_line() {
    check(&[("- a\n  > q\n  >   - |", "- a\n  > q\n  >   -\n  > |")]);
}

/// A quote that opens at the holder's text start is inside it, as one on a line below.
#[test]
fn a_quote_at_the_holders_text_start_continues_past_its_content_column() {
    check(&[("- > q\n  > r|", "- > q\n  > r\n  > |")]);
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

/// An empty marker right below the text reads as no item (D8). Under the new empty item it
/// continues no paragraph, so it opens under the line's holder, the new item (D10, R2).
#[test]
fn a_fallback_child_below_the_text_opens_under_the_new_item() {
    check(&[
        ("- a|\n  - ", "- a\n- |\n  - "),
        ("1. a|\n   1. ", "1. a\n2. |\n   1. "),
        ("- a\n  - b|\n    - ", "- a\n  - b\n  - |\n    - "),
        ("9. a|\n   - ", "9. a\n10. |\n    - "),
        ("> - a|\n>   - ", "> - a\n> - |\n>   - "),
    ]);
    // An empty item that opens already is no fallback: past a blank line, or in a quote.
    check(&[
        ("- a|\n\n  - ", "- a\n\n- |\n  - "),
        ("- a|\n  > - ", "- a\n- |\n  > - "),
    ]);
}

/// A fallback line that a blank line or an empty item now leaves below no paragraph opens an item
/// under the holder the line was meant to have; the items below join its list (D10, R1 and R2).
#[test]
fn a_fallback_line_below_no_paragraph_opens_under_its_holder() {
    check(&[
        ("- a\n  b|\n  - ", "- a\n  b\n  |\n  - "),
        ("- a\n  * |\n  - ", "- a\n- |\n  - "),
        ("- a|\n  - \n  - c", "- a\n- |\n  - \n  - c"),
        ("- a|\n  - \n\n  - c", "- a\n- |\n  - \n\n  - c"),
        ("1. a|\n   1. \n   1. ", "1. a\n2. |\n   1. \n   1. "),
    ]);
    // A held line the paragraph went on with stays a paragraph in its holder.
    check(&[
        ("- a\n  b|\n  - \n  c", "- a\n  b\n  |\n  - \n  c"),
        ("- a\n  b|\n  * \n  c", "- a\n  b\n  |\n  * \n  c"),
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

/// Lines compare by their indents past their own quote parts: a marker line's wider quote part
/// moves no line, and a written line's own quote part sets its sibling's content (D2, D7).
#[test]
fn indents_count_past_each_lines_own_quote_part() {
    check(&[
        ("   > - a\n>   b|", "   > - a\n>   b\n>   |"),
        ("   > - a|\n>   b", "   > - a\n   > - |\n>   b"),
        (">- a|\n>   b", ">- a\n> - |\n>   b"),
        (">-\ta|\n>    b", ">-\ta\n> -\t|\n>   b"),
        (">- - a|", ">- - a\n>   - |"),
        (">   10. a|\n  > a", ">   10. a\n>   11. |\n  >       a"),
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

/// The known hole (Known limits): `↩` commits a break, as on the lane base, where a lazy `>`
/// turns between text and marker and conditions 2 and 3 count by range. Pinned as it is today, for
/// the lane that closes it (Open questions).
#[test]
fn known_hole_enter_turns_a_lazy_gt_between_text_and_marker() {
    check(&[(
        "2. > q\n   >    - > - x\n         - |> q",
        "2. > q\n   >    - > - x\n         -\n   |> q",
    )]);
}

/// The known hole in quoted code (Known limits): a `>` the parse reads as code text, in a quote no
/// item holds, is taken for a quote marker, so `↩` takes the tail out of the code. Pinned as it is
/// today, for the `↩` lane that closes it (Open questions).
#[test]
fn known_hole_enter_takes_a_tail_out_of_quoted_code() {
    check(&[
        (
            "> 10. \n>\n>     > q\n>     >\n>     >| r",
            "> 10. \n>\n>     > q\n>     >\n>     >\n> | r",
        ),
        (
            "> 10. \n>\n>     > q\n>     >\n>     >| r\n>",
            "> 10. \n>\n>     > q\n>     >\n>     >\n> | r\n>",
        ),
        (
            "> 10. \nz\n>     > > q\n>     > >\n>     > >| r",
            "> 10. \nz\n>     > > q\n>     > >\n>     > >\n> | r",
        ),
        (
            "> 10. \nz\n>     > q\n>     >\n>     >| r",
            "> 10. \nz\n>     > q\n>     >\n>     >\n> | r",
        ),
        (
            "> 10. a\n>\nz\n>     > q\n>     >\n>     >| r",
            "> 10. a\n>\nz\n>     > q\n>     >\n>     >\n> | r",
        ),
        (
            "> 123) \n>\n>      > q\n>      >\n>      >| r",
            "> 123) \n>\n>      > q\n>      >\n>      >\n> | r",
        ),
        (
            ">\n> 10. \nz\n>     >q\n>     >|r",
            ">\n> 10. \nz\n>     >q\n>     >\n> |r",
        ),
    ]);
}

/// `↩` on an empty item nested under `999999999.` would outdent it as `1000000000.`, which reads as
/// text, so the judge refuses; P0a accepts the candidate, since `↩` on an empty item may remove it.
/// No `↩` predicate names the refusal (L4 batch A, older hole 1).
#[test]
fn known_hole_enter_outdents_an_empty_item_past_nine_digits() {
    let (text, caret) = ("999999999. a\n\n           - ", 27);
    let markdown = parse(text);
    let (edit, judged) = judging(|| continue_list(text, &markdown, ByteOffset::new(caret)));
    assert!(edit.is_none());
    assert!(
        judged
            .iter()
            .any(|edit| committed(text, &markdown, caret, edit).is_ok())
    );
    assert!(commits(text, caret).is_err());
}
