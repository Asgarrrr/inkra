//! `⇥` and `⇧⇥` per case, each written `text` with `|` for the caret, or two `|` around a
//! selection (list editing spec, D4, D7, D8).

use std::ops::Range;

use inkra_text::ByteOffset;

use super::{indent_items, outdent_items};
use crate::structure::FALLBACKS;
use crate::testing::edited;
use crate::{ItemEdit, Markdown, parse};

pub(in crate::list_edit) type Command = fn(&str, &Markdown, Range<ByteOffset>) -> Option<ItemEdit>;

/// `case`'s text after `command`, with `|` at a caret's landing; `None` when no item is touched.
pub(in crate::list_edit) fn run(command: Command, case: &str) -> Option<String> {
    let start = case.find('|').expect("a caret");
    let text = case.replacen('|', "", 1);
    let end = text.find('|').unwrap_or(start);
    let text = text.replacen('|', "", 1);
    let (mut out, caret) = match command(&text, &parse(&text), at(start)..at(end))? {
        ItemEdit::Edit(edit) => edited(&text, &edit),
        ItemEdit::Nothing => (text, start),
    };
    if start == end {
        out.insert(caret, '|');
    }
    Some(out)
}

pub(super) fn at(offset: usize) -> ByteOffset {
    ByteOffset::new(offset)
}

pub(super) fn tab(cases: &[(&str, &str)]) {
    for &(case, want) in cases {
        assert_eq!(run(indent_items, case).as_deref(), Some(want), "{case:?}");
    }
}

pub(super) fn shift_tab(cases: &[(&str, &str)]) {
    for &(case, want) in cases {
        assert_eq!(run(outdent_items, case).as_deref(), Some(want), "{case:?}");
    }
}

#[test]
fn tab_nests_an_item_under_its_previous_sibling() {
    tab(&[
        ("- a\n- |b", "- a\n  - |b"),
        ("- a\n|- b", "- a\n  |- b"),
        ("* a\n* b|", "* a\n  * b|"),
        ("-   a\n- b|", "-   a\n    - b|"),
        ("> - a\n> - b|", "> - a\n>   - b|"),
        ("- a\n  - b\n  - c|", "- a\n  - b\n    - c|"),
        ("- [ ] a\n- [x] b|", "- [ ] a\n  - [x] b|"),
    ]);
}

/// The new parent's content column, wherever the run's marker stood: a nested `10.` by four.
#[test]
fn tab_lands_the_marker_on_the_new_parents_content_column() {
    tab(&[
        ("10. a\n11. b|", "10. a\n    1. b|"),
        ("- a\n - b|", "- a\n  - b|"),
        ("1) a\n2) b|", "1) a\n   1) b|"),
    ]);
}

/// Its children, held lines, lazy lines and code move with it.
#[test]
fn tab_moves_the_whole_block() {
    tab(&[
        ("- a\n- b|\n  - c", "- a\n  - b|\n    - c"),
        ("- a\n- b|\n  c\n\n  d", "- a\n  - b|\n    c\n\n    d"),
        ("- a\n- b|\nlazy", "- a\n  - b|\n  lazy"),
        (
            "- a\n- b|\n  ```\n  x\n  ```",
            "- a\n  - b|\n    ```\n    x\n    ```",
        ),
        ("> - a\n> - b|\n>   c", "> - a\n>   - b|\n>     c"),
    ]);
}

#[test]
fn tab_writes_after_the_leading_tabs() {
    tab(&[("- a\n\t- b\n\t- c|", "- a\n\t- b\n\t  - c|")]);
}

/// A run moves as one; a line that gives no item of its own moves with its holder.
#[test]
fn tab_on_a_selection_moves_its_runs() {
    tab(&[
        ("- a\n- |b\n- c|", "- a\n  - b\n  - c"),
        ("- a\n- |b\n  held\n- c|", "- a\n  - b\n    held\n  - c"),
        ("1. a\n2. |b\n3. c|", "1. a\n   1. b\n   2. c"),
        ("- a\n- |b\n  - x\n- c|", "- a\n  - b\n    - x\n  - c"),
        ("- a\n- |b\n|- c", "- a\n  - b\n- c"),
    ]);
}

/// A first item cannot become a child: nothing is written.
#[test]
fn tab_on_a_first_item_writes_nothing() {
    for case in [
        "- a|",
        "- a\n  - b|",
        "> - a\n\n- b|",
        "para\n\n- b|",
        "- - a|",
    ] {
        assert_eq!(run(indent_items, case), Some(case.to_owned()), "{case:?}");
    }
}

/// An empty item above a blank line ends there and cannot hold a child: nothing is written, as on
/// a first item (owner decision, 2026-11-25). With no blank line between, it holds one.
#[test]
fn tab_under_an_empty_item_above_a_blank_line_writes_nothing() {
    for case in [
        "- a\n- \n\n- c|",
        "- a\n- [ ] \n\n- c|",
        "> - \n>\n> - c|",
        "1. \n\n2. c|",
    ] {
        assert_eq!(run(indent_items, case), Some(case.to_owned()), "{case:?}");
    }
    tab(&[
        ("- a\n- \n\n- |c\n- d|", "- a\n- \n\n- c\n- d"),
        ("- \n- c|", "- \n  - c|"),
        ("- \n- [ ] c|", "- \n  - [ ] c|"),
    ]);
}

/// The run joins the new parent's last child list, its kind and its numbers; else a bullet keeps
/// its byte and a number restarts at 1.
#[test]
fn tab_takes_the_kind_of_the_new_parents_last_child() {
    tab(&[
        ("- a\n  * x\n- b|", "- a\n  * x\n  * b|"),
        ("- a\n  1. x\n  2. y\n- b|", "- a\n  1. x\n  2. y\n  3. b|"),
        ("- a\n  01. x\n- b|", "- a\n  01. x\n  02. b|"),
        ("1. a\n   - x\n2. b|", "1. a\n   - x\n   - b|"),
        ("- a\n  - x\n\n- b|", "- a\n  - x\n\n  - b|"),
        ("3. a\n4. b|", "3. a\n   1. b|"),
    ]);
    // A paragraph after the last child list ends it: the run starts its own.
    tab(&[("- a\n  * x\n\n  p\n- b|", "- a\n  * x\n\n  p\n  - b|")]);
}

/// A marker whose width changes shifts its item's other lines (D7).
#[test]
fn tab_shifts_the_lines_of_a_marker_that_widens() {
    tab(&[
        (
            "- a\n\n  9. x\n- b|\n  c\n  - d",
            "- a\n\n  9. x\n  10. b|\n      c\n      - d",
        ),
        ("1. a\n   - x\n2. b|\n   c", "1. a\n   - x\n   - b|\n     c"),
        ("- a\n-  b|\n   c", "- a\n  -  b|\n     c"),
    ]);
}

/// A tab after the marker reads from where the moved marker lands, past the blank the moved line
/// writes after an open `>` (D7).
#[test]
fn tab_reads_a_tab_after_the_marker_past_a_quote_it_closes() {
    tab(&[(">-\ta\n>-\tb|\n>    c", ">-\ta\n>    -\tb|\n>       c")]);
}

/// An item whose text opens a quote moves with it: the quote opens inside the item, wherever the
/// marker lands (D4).
#[test]
fn tab_and_shift_tab_move_an_item_whose_text_opens_a_quote() {
    tab(&[
        ("- a\n- |> q", "- a\n  - |> q"),
        ("- a\n- > |q", "- a\n  - > |q"),
        ("1. a\n2. > q|", "1. a\n   1. > q|"),
        ("10. a\n1. > q|", "10. a\n    1. > q|"),
        ("- a\n- > q\n  > r|", "- a\n  - > q\n    > r|"),
        ("- a\n- > - x|", "- a\n  - > - x|"),
    ]);
    shift_tab(&[
        ("- a\n  - > q|", "- a\n- > q|"),
        ("1. a\n   1. > q|", "1. a\n2. > q|"),
        ("- a\n  - > q\n    > r|", "- a\n- > q\n  > r|"),
    ]);
}

#[test]
fn tab_off_a_list_touches_no_item() {
    for case in [
        "para|",
        "```\nx|\n```",
        "- a\n  ```\n  x|\n  ```",
        "- a\n\n|\n- b",
        "---\ntags:\n  - |\n---\nbody",
    ] {
        assert_eq!(run(indent_items, case), None, "{case:?}");
    }
}

#[test]
fn shift_tab_makes_an_item_its_parents_sibling() {
    shift_tab(&[
        ("- a\n  - |b", "- a\n- |b"),
        ("- a\n  |- b", "- a\n|- b"),
        ("- a\n  - b|", "- a\n- b|"),
        ("> - a\n>   - b|", "> - a\n> - b|"),
        ("- a\n  - b\n    - c|", "- a\n  - b\n  - c|"),
        ("- a\n  - b|\n    c\n    - d", "- a\n- b|\n  c\n  - d"),
        ("- a\n  - b|\nlazy", "- a\n- b|\nlazy"),
        ("- a\n  - b|\n   lazy", "- a\n- b|\n lazy"),
    ]);
}

/// The outdented marker takes its new list's kind: its parent's byte, or its number plus one.
#[test]
fn shift_tab_takes_the_parents_kind() {
    shift_tab(&[
        ("- a\n  * b|", "- a\n- b|"),
        ("1. a\n   - b|", "1. a\n2. b|"),
        ("1) a\n   - |b\n   - c|", "1) a\n2) b\n3) c"),
        ("09. a\n    - b|", "09. a\n10. b|"),
    ]);
}

/// The siblings below stay in place and become the outdented item's children; an ordered run of
/// them restarts at 1 while its numbers ran in sequence.
#[test]
fn shift_tab_adopts_the_siblings_below() {
    shift_tab(&[
        ("- a\n  - b|\n  - c", "- a\n- b|\n  - c"),
        ("- a\n  1. b|\n  2. c", "- a\n- b|\n  1. c"),
        ("- a\n  1. b|\n  2. c\n  3. d", "- a\n- b|\n  1. c\n  2. d"),
        ("- a\n  1. b|\n  2. c\n  7. d", "- a\n- b|\n  1. c\n  7. d"),
        ("- a\n  - b|\n\n  para", "- a\n- b|\n\n  para"),
    ]);
}

/// The rest of the parent's block moves to the new content column; a renumbered marker that
/// narrows shifts its own lines (D7).
#[test]
fn shift_tab_shifts_the_lines_the_new_marker_width_moves() {
    shift_tab(&[
        (
            "9. a\n   - b|\n     x\n   - c\n     y",
            "9. a\n10. b|\n    x\n    - c\n      y",
        ),
        (
            "- a\n\n  9. b|\n  10. c\n      y",
            "- a\n\n- b|\n  1. c\n     y",
        ),
        ("10. a\n    - b|\n      x", "10. a\n11. b|\n    x"),
        // `y` takes the rest's shift and its own narrowing, which cancel.
        (
            "9. a\n   1. b|\n   10. c\n       y",
            "9. a\n10. b|\n    1. c\n       y",
        ),
    ]);
}

#[test]
fn shift_tab_cuts_inside_a_tab_by_spaces() {
    shift_tab(&[
        ("- a\n\t- b|", "- a\n- b|"),
        ("- a\n  - b\n\t  - c|", "- a\n  - b\n  - c|"),
        (">\t- a\n>\t  - b|", ">\t- a\n>\t- b|"),
        ("> - a\n>\t- b|", "> - a\n> - b|"),
    ]);
    // A lazy line with fewer blanks than the cut loses all it has, its quote kept.
    shift_tab(&[("> - a\n>   - b|\n>  lazy", "> - a\n> - b|\n> lazy")]);
}

/// Guard: a cut into the tab after a `>` keeps the columns of that tab the quote left, so the
/// marker lands on its target, one column past the quote here.
#[test]
fn shift_tab_cutting_into_a_split_tab_keeps_the_columns_the_quote_left() {
    shift_tab(&[(">  - a\n>\t  - b|", ">  - a\n>  - b|")]);
}

#[test]
fn shift_tab_on_a_top_level_item_writes_nothing() {
    for case in ["- a|", "1. a\n2. b|", "> - a|", "- - a|"] {
        assert_eq!(run(outdent_items, case), Some(case.to_owned()), "{case:?}");
    }
}

/// A line in an item's code gives no item: the item does not move.
#[test]
fn shift_tab_inside_an_items_code_touches_no_item() {
    let case = "- a\n  - b\n    ```\n    x|\n    ```";
    assert_eq!(run(outdent_items, case), None);
}

/// A marker the parse reads as no item still moves under `⇧⇥`, and stays under `⇥` (D8).
#[test]
fn an_empty_marker_the_parse_reads_as_no_item() {
    shift_tab(&[
        ("- p\n  - |", "- p\n- |"),
        ("- p\n  * |", "- p\n- |"),
        ("1. a\n   1. |", "1. a\n2. |"),
    ]);
    for case in ["- p\n  - |", "- p\n  * |", "1. a\n   1. |", "para\n- |"] {
        assert_eq!(run(indent_items, case), Some(case.to_owned()), "{case:?}");
    }
    assert_eq!(
        run(outdent_items, "para\n- |"),
        Some("para\n- |".to_owned())
    );
}

/// An empty item holds no lazy line, so the one below a fallback item would leave its holder: the
/// judge refuses (Known limits).
#[test]
fn shift_tab_on_a_fallback_item_above_a_lazy_line_writes_nothing() {
    for case in [
        "9. a\n   1) |\nz",
        "- a\n  - p\n    * |\n  q",
        "> - a\n>   * |\nz",
    ] {
        assert_eq!(run(outdent_items, case), Some(case.to_owned()), "{case:?}");
    }
    shift_tab(&[("- a\n  - p\n    * |\n    q", "- a\n  - p\n  - |\n    q")]);
}

/// An empty item that a move leaves under a paragraph reads as its text, so the line below would go
/// on with that paragraph, or past a blank line join the new parent; and a quote the moved block
/// ends with would merge with one right below it: the judge refuses (Known limits).
#[test]
fn tab_and_shift_tab_refuse_what_the_moved_empty_item_or_quote_would_join() {
    for case in ["1. a\n2. |\nz", "1. a\n2. |\n   9. b", "- b\n- |\n\n  c"] {
        assert_eq!(run(indent_items, case), Some(case.to_owned()), "{case:?}");
    }
    for case in [
        "1. a\n   - b|\n   1) \n      123) c",
        "- a\n  - b|\n    > q\n  > r",
    ] {
        assert_eq!(run(outdent_items, case), Some(case.to_owned()), "{case:?}");
    }
}

/// `⇧⇥` leaves an adopted empty item under the outdented item's paragraph, which its plan marks.
#[test]
fn shift_tab_leaves_an_adopted_empty_item_in_the_transient_reading() {
    shift_tab(&[("- p\n  - a|\n  9. \n     a", "- p\n- a|\n  1. \n     a")]);
}

/// Today's answer to Open question 17: the adopted empty item reads as `a`'s heading underline
/// until it gets text.
#[test]
fn shift_tab_adopts_an_empty_sibling_that_reads_as_a_heading_until_it_gets_text() {
    shift_tab(&[("- p\n  - a|\n  - ", "- p\n- a|\n  - ")]);
}

/// Today's answer to Open question 17: the adopted empty item holds `b` by D8's reading, while
/// `CommonMark` reads `a` as a heading and `b` as its text until the item gets text.
#[test]
fn shift_tab_adopts_an_empty_sibling_holding_a_line_that_commonmark_reads_as_a_headings_text() {
    shift_tab(&[("- p\n  - a|\n  - \n    b", "- p\n- a|\n  - \n    b")]);
}

/// `⇥` on an empty item under a paragraph makes the transient heading, which its plan marks (D8).
#[test]
fn tab_on_an_empty_item_under_a_paragraph_enters_the_transient_reading() {
    tab(&[
        ("- a\n- |", "- a\n  - |"),
        ("1. a\n2. |", "1. a\n   1. |"),
        ("1. a\n1. |\n   - b", "1. a\n   1. |\n      - b"),
        ("1. a\n1. |\n   > q", "1. a\n   1. |\n      > q"),
    ]);
}

/// A marker inside an inner quote is no fallback item: the line takes the held-line rule, and its
/// top-level holder does not move (D8).
#[test]
fn shift_tab_on_a_marker_inside_an_inner_quote_writes_nothing_under_a_top_level_holder() {
    for case in ["- a\n  > q\n  >   - |", "- a\n  >   - |"] {
        assert_eq!(run(outdent_items, case), Some(case.to_owned()), "{case:?}");
    }
}

/// Its nested holder outdents with its block, the inner quote included (D4, D8).
#[test]
fn shift_tab_on_a_marker_inside_an_inner_quote_outdents_its_holder() {
    shift_tab(&[(
        "- p\n  - a\n    > q\n    >   - |",
        "- p\n- a\n  > q\n  >   - |",
    )]);
}

/// A list inside a quote that opens in the parent is not adopted: its markers stand past an inner
/// `>`, so it moves with the rest of the block (D4).
#[test]
fn shift_tab_leaves_a_list_inside_an_inner_quote_in_the_block() {
    shift_tab(&[("- a\n  - |b\n  > 1. c", "- a\n- |b\n  > 1. c")]);
}

/// No command parses the note, and the fallback reads each touched line once at most; the judge
/// reads each line of a leaf where a kept line changes kind once more, here the two lines of
/// `p`'s heading (J1 amendment 5).
#[test]
fn tab_and_shift_tab_bound_the_fallback_by_touched_lines_and_changed_leaf_lines() {
    for (case, tab, shift_tab) in [("- p\n  - |", 1, 3), ("- a\n- b|", 1, 1), ("para|", 1, 1)] {
        for (command, passes) in [(indent_items as Command, tab), (outdent_items, shift_tab)] {
            FALLBACKS.set(0);
            run(command, case);
            assert!(FALLBACKS.get() <= passes, "{case:?}");
        }
    }
}

/// A child list of the parent right below the run can no longer interrupt a paragraph past 1.
#[test]
fn shift_tab_restarts_a_child_list_right_below_at_one() {
    shift_tab(&[
        ("- a\n  - b|\n  9. c", "- a\n- b|\n  1. c"),
        ("- a\n  - b|\n\n  9. c", "- a\n- b|\n\n  9. c"),
    ]);
}

/// The adopted siblings keep their own kind under the outdented item's children; an ordered run
/// restarts at 1 (owner decision, 2026-11-25).
#[test]
fn shift_tab_keeps_the_adopted_siblings_kind() {
    shift_tab(&[
        ("- a\n  - b|\n    * x\n  - c", "- a\n- b|\n  * x\n  - c"),
        (
            "- a\n  - b|\n    1. x\n  - c\n  - d",
            "- a\n- b|\n  1. x\n  - c\n  - d",
        ),
        (
            "- a\n  - b|\n    - x\n  3) c\n  4) d",
            "- a\n- b|\n  - x\n  1) c\n  2) d",
        ),
        (
            "- a\n  - b|\n    1. x\n\n  p\n  1. c",
            "- a\n- b|\n  1. x\n\n  p\n  1. c",
        ),
    ]);
}

/// An adopted ordered run of the kind the outdented item's block ends with goes on that list and
/// its numbers, and the plan names that list's last item as its previous sibling (R1).
#[test]
fn shift_tab_joins_the_adopted_run_to_the_list_its_block_ends_with() {
    shift_tab(&[
        ("- a\n  - b|\n    1. x\n  9. c", "- a\n- b|\n  1. x\n  2. c"),
        ("- a\n  - b|\n    1) x\n  9) c", "- a\n- b|\n  1) x\n  2) c"),
        (
            "- a\n  - b|\n\n    5. x\n  6. c\n  7. d",
            "- a\n- b|\n\n  5. x\n  6. c\n  7. d",
        ),
        (
            "- a\n  - b|\n\n    9. x\n  1. c\n  2. d",
            "- a\n- b|\n\n  9. x\n  10. c\n  11. d",
        ),
        (
            "- a\n  - b|\n    1. x\n\n  ```\n  y\n  ```\n  9. c",
            "- a\n- b|\n  1. x\n\n  ```\n  y\n  ```\n  1. c",
        ),
    ]);
}

/// A line already at the column it would move to takes no hunk, a quoted lazy line included.
#[test]
fn shift_tab_writes_no_hunk_that_changes_nothing() {
    for (text, caret) in [("- a\n  - b\nlazy", 9), ("> - a\n>   - b\n> lazy", 13)] {
        let Some(ItemEdit::Edit(edit)) = outdent_items(text, &parse(text), at(caret)..at(caret))
        else {
            panic!("{text:?} committed nothing");
        };
        assert!(
            edit.hunks
                .iter()
                .all(|hunk| text[hunk.range.start.get()..hunk.range.end.get()] != hunk.text),
            "{text:?} gave {:?}",
            edit.hunks
        );
    }
}

/// Runs under one parent each move once, and the later one counts on from the earlier one.
#[test]
fn shift_tab_on_a_selection_over_two_runs_moves_each_once() {
    shift_tab(&[
        (
            "- a\n  - b\n    - |c\n      - k\n    1. x|",
            "- a\n  - b\n  - c\n    - k\n  - x",
        ),
        (
            "- a\n\n  9. b\n     - |c\n     * x|",
            "- a\n\n  9. b\n  10. c\n  11. x",
        ),
    ]);
    tab(&[(
        "- a\n  - x\n  - |y\n- b\n- c|",
        "- a\n  - x\n    - y\n  - b\n  - c",
    )]);
}

/// Over several lines, a blank line gives no item, as `⌘L` reads it: its holder does not move.
#[test]
fn a_selection_over_several_lines_skips_its_blank_lines() {
    shift_tab(&[("- a\n  - |b\n\n  - c|", "- a\n- b\n\n- c")]);
    tab(&[(
        "- a\n  - x\n  - |b\n\n  - c|",
        "- a\n  - x\n    - b\n\n    - c",
    )]);
}

/// Columns count past each line's quote part, as the parse reads them: two lines whose quote
/// prefixes differ in spacing, a tab before the `>`, or `>>` against `> >`, still nest by their
/// item parts. A `>` with no blank after it takes the first column a shift adds.
#[test]
fn tab_and_shift_tab_count_columns_past_the_quote_part() {
    tab(&[
        ("> * a\n > * b|", "> * a\n >   * b|"),
        (">>- a\n> > - b|", ">>- a\n> >   - b|"),
        ("> > - a\n>>- b|", "> > - a\n>>   - b|"),
        ("> - a\n\t> - b|", "> - a\n\t>  - b|"),
        ("> 1. a\n\t>1. b|", "> 1. a\n\t>   1. b|"),
    ]);
    shift_tab(&[
        ("> * a\n >   * b|", "> * a\n > * b|"),
        (">>- a\n> >   - b|", ">>- a\n> > - b|"),
        ("> > - a\n>>   - b|", "> > - a\n>> - b|"),
        ("  > - a\n>   - b|\n>\n>   c", "  > - a\n> - b|\n>\n>   c"),
    ]);
}

/// The new parent's block ends with a list inside a quote, which the run is not in: it starts a
/// list of its own.
#[test]
fn tab_joins_no_list_inside_a_quote_in_the_new_parent() {
    tab(&[(
        "1. a\n   > - b\n   > - d\n1. a|",
        "1. a\n   > - b\n   > - d\n   1. a|",
    )]);
}

/// The known hole (Known limits): `⇧⇥` commits a break. The lazy text `> r` reads as quoted `r`
/// once its `>` lands at the outer quote's marker, and conditions 2 and 3 count by range. Pinned as
/// it is today, for the lane that closes it (Open questions).
#[test]
fn known_hole_shift_tab_turns_a_lazy_gt_into_a_quote_marker() {
    shift_tab(&[("> - a\n>   - > |q\n    > r", "> - a\n> - > |q\n  > r")]);
}

/// The known hole (Known limits; Open question 27): a transient item is read by its marker line,
/// so `⇥` moves an item with a blank marker line that holds text below under a paragraph, where it
/// reads as an underline or as text. Pinned as it is on the lane's base.
#[test]
fn known_hole_tab_lets_an_item_holding_text_below_a_blank_marker_line_go() {
    tab(&[
        ("- a\n- |\n  c", "- a\n  - |\n    c"),
        ("+ a\n+ |\n  c", "+ a\n  + |\n    c"),
        ("1. a\n2. |\n   c", "1. a\n   1. |\n      c"),
    ]);
}
