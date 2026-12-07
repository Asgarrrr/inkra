//! The window each key's judge reads: the lines its hunks reach, and no more (list editing spec,
//! D10, the narrowing).

use std::ops::Range;

use inkra_text::{ByteOffset, Hunk};

use super::Window;
use crate::list_edit::check::differential::{agreed, edit};
use crate::list_edit::check::{Added, Changed, Place, Plan, Removed, WINDOWS, Who, copy_for_parse};
use crate::list_edit::{Doc, continue_list};
use crate::parse;

/// The old span of the one window `↩` at `caret` judges, as lines of `text`, from 0.
fn window(text: &str, caret: usize) -> Range<usize> {
    WINDOWS.with_borrow_mut(Vec::clear);
    let _ = continue_list(text, &parse(text), ByteOffset::new(caret));
    let line = |at: usize| {
        let before = text[..at.min(text.len())].matches('\n').count();
        before + usize::from(at >= text.len())
    };
    WINDOWS.with_borrow(|windows| {
        let [window] = windows.as_slice() else {
            panic!("one candidate judged, not {windows:?}");
        };
        line(window.start)..line(window.end)
    })
}

/// The old span of the window `hunks` and `plan` make on `text`.
fn narrowed(text: &str, hunks: &[Hunk], plan: &Plan) -> Range<usize> {
    let (markdown, (copy, len)) = (parse(text), copy_for_parse(text, hunks));
    let parsed = parse(&copy);
    let old = Doc {
        text,
        markdown: &markdown,
    };
    let new = Doc {
        text: &copy[..len],
        markdown: &parsed,
    };
    Window::narrowed(old, new, hunks, plan).old
}

/// The caret at the end of the line that starts with `line`.
fn end_of(text: &str, line: &str) -> usize {
    let start = text.find(line).unwrap_or(0);
    start + text[start..].find('\n').unwrap_or(text.len() - start)
}

/// The list `- 0` to `- 9`, one item per line.
fn list(prefix: &str, indent: &str) -> String {
    let items: Vec<String> = (0..10)
        .map(|at| format!("{prefix}{indent}- {at}"))
        .collect();
    items.join("\n")
}

/// From the leaf above the caret's line to the next sibling's, where both parses hold the same
/// containers again: the plan does not name a sibling whose marker no hunk writes (R1).
#[test]
fn a_continued_item_reads_from_the_line_above_to_its_next_siblings_line() {
    let text = list("", "");
    assert_eq!(window(&text, end_of(&text, "- 4")), 3..6);
    let quoted = list("> ", "");
    assert_eq!(window(&quoted, end_of(&quoted, "> - 4")), 3..6);
    let nested = format!("- a\n{}\n- b", list("", "  "));
    assert_eq!(window(&nested, end_of(&nested, "  - 4")), 4..7);
    // A quote above the outer item holds no line of it.
    let below_quote = format!("> q\n\n{nested}");
    assert_eq!(window(&below_quote, end_of(&below_quote, "  - 4")), 6..9);
}

/// The new item takes the caret item's children: the window reads them all.
#[test]
fn a_continued_item_reads_the_children_it_takes() {
    let text = "- a\n- b\n  - c\n  - d\n  - e\n- f\n- g\n- h";
    assert_eq!(window(text, 7), 0..6);
}

/// A definition in the window can make or unmake a label any line below repeats.
#[test]
fn a_definition_in_the_window_reads_to_the_end() {
    let text = format!("p\n\n[a]: /u\n{}", list("", ""));
    assert_eq!(window(&text, end_of(&text, "- 0")), 2..13);
}

/// The line past the window starts a definition, which the window does not hold.
#[test]
fn a_definition_right_below_the_window_leaves_it_narrow() {
    let text = "- 0\n- 1\n# h\n[a]: /u";
    assert_eq!(window(text, 3), 0..2);
}

/// `b` starts a paragraph in both parses, but in a quote only in the old one: the refdef above it
/// is lazy (a repeat, so no leaf), and `> c` below opens a quote only in the result.
#[test]
fn a_line_in_another_quote_depth_does_not_end_it() {
    let text = "[a]: /x\n\np\n\n> [a]: /u\nb\n> c";
    assert_eq!(
        agreed(text, vec![edit(12..13, " ")], Plan::default()),
        [2, 3, 4]
    );
    // `b` is in one quote in the old parse, two in the result, and `> > # h` opens a quote only in
    // the old one.
    let text = "[a]: /x\n\np\n\n> [a]: /u\nb\n> > # h";
    let plan = Plan {
        opened: vec![ByteOffset::new(14)],
        ..Plan::default()
    };
    assert_eq!(agreed(text, vec![edit(14..14, "> ")], plan), [2, 3, 4]);
}

/// `b` leaves the removed item, so the quote below it opens at the top level, as the plan means;
/// `c` stays in one quote, so the result holds.
#[test]
fn a_line_another_item_holds_does_not_end_it() {
    let removed = Removed {
        item: 0,
        heir: None,
    };
    let plan = Plan {
        removed: [removed].into(),
        ..Plan::default()
    };
    assert_eq!(
        agreed("- a\n\n  b\n\n  > c", vec![edit(0..2, "")], plan),
        Vec::<u8>::new()
    );
}

/// The quote the item holds above `bar` holds it, lazily, only in the old parse: `bar` leaves it.
#[test]
fn a_line_a_quote_in_its_item_holds_does_not_end_it() {
    let text = "[a]: /x\n\np\n\n- > [a]: /u\n  bar\n  > c";
    assert_eq!(
        agreed(text, vec![edit(14..16, "")], Plan::default()),
        [2, 3, 4]
    );
}

/// The added `p` holds `x`, so the quote below lands in `p`, not at the top level: its line's
/// holder changes.
#[test]
fn a_line_under_more_items_does_not_end_it() {
    let added = Added {
        marker: ByteOffset::new(0),
        place: Place {
            parent: None,
            previous: None,
        },
        takes: None,
    };
    let placed = Place {
        parent: Some(Who::New(0)),
        previous: None,
    };
    let plan = Plan {
        changed: [Changed::placed(0, placed)].into(),
        added: vec![added],
        ..Plan::default()
    };
    let text = "  - x\n\n    e\n\n  > q";
    assert_eq!(agreed(text, vec![edit(0..0, "- p\n")], plan), [3]);
}

/// The added `p` takes `e` and `z` from `x`, which the plan does not say.
#[test]
fn a_line_another_item_of_one_width_holds_does_not_end_it() {
    let added = Added {
        marker: ByteOffset::new(5),
        place: Place {
            parent: None,
            previous: Some(Who::Old(0)),
        },
        takes: None,
    };
    let plan = Plan {
        added: vec![added],
        ..Plan::default()
    };
    let text = "- x\n\n  p\n\n  e\n\n  - z";
    assert_eq!(agreed(text, vec![edit(5..7, "- ")], plan), [1]);
}

/// The wider marker leaves `> c` out of the item, so it opens at the top level: its line's holder
/// changes.
#[test]
fn a_line_in_an_item_of_another_width_does_not_end_it() {
    let text = "- a\n\n    b\n\n  > c";
    assert_eq!(agreed(text, vec![edit(1..1, " ")], Plan::default()), [3]);
}

/// The item's content starts at column 5 in both, but 3 columns past its quote part's end in the
/// old note and 2 in the result, so `c` leaves the item.
#[test]
fn a_line_in_an_item_as_wide_past_another_quote_part_does_not_end_it() {
    let text = ">  - a\n >\n >    b\n >\n >   c";
    let hunks = vec![edit(0..0, " "), edit(1..3, " ")];
    assert_eq!(agreed(text, hunks, Plan::default()), [3]);
}

/// Past a marker and blanks alone, an item's content starts one column past the marker: `c` is in
/// the old item, and leaves the new one, whose content starts past the blanks.
#[test]
fn a_line_in_an_item_whose_marker_line_was_blank_does_not_end_it() {
    let text = "-   \n    # h\n   c";
    assert_eq!(agreed(text, vec![edit(4..4, "x")], Plan::default()), [3]);
}

/// An opener the plan names lies in the window, though both parses read `b` alike above it.
#[test]
fn the_window_reaches_an_opener_the_plan_names_below_where_the_parses_agree() {
    let plan = Plan {
        opened: vec![ByteOffset::new(6)],
        ..Plan::default()
    };
    let text = "a\n\nb\n\n> c";
    assert_eq!(narrowed(text, &[edit(0..1, "z")], &plan), 0..text.len());
}

/// A marker line given text holds the lines below as it did blank, one column past its marker: the
/// heading below it ends the window.
#[test]
fn a_marker_line_given_text_holds_its_lines_as_it_did_blank() {
    let hunks = [edit(1..1, " x")];
    assert_eq!(
        narrowed("-\n  # a\n  b\n- c", &hunks, &Plan::default()),
        0..8
    );
}

/// The blank past a `>` is its quote part's: in each, the content lies one column nearer the quote
/// part's end in the result than in the old note, so `c` leaves the item.
#[test]
fn a_line_in_an_item_past_a_quote_part_with_another_blank_does_not_end_it() {
    for (text, hunks) in [
        (
            ">-  a\n >\n >    b\n >\n >   c",
            [edit(0..1, "> "), edit(2..4, " ")],
        ),
        (
            ">-  a\n >\n >    b\n >\n >   c",
            [edit(0..1, " >"), edit(2..4, " ")],
        ),
        (
            ">-   a\n >\n >     b\n >\n >   c",
            [edit(0..1, "> "), edit(2..5, " ")],
        ),
    ] {
        let failed = agreed(text, hunks.to_vec(), Plan::default());
        assert_eq!(failed, [2, 3], "{text:?} with {hunks:?}");
    }
}

/// Front matter both parses open above the hunk keeps the window narrow, though the hunk writes a
/// closing line.
#[test]
fn front_matter_both_parses_open_leaves_the_window_at_the_leaf_above() {
    let hunks = [edit(16..17, "---")];
    let text = "---\na: b\n---\n\np\nq";
    assert_eq!(narrowed(text, &hunks, &Plan::default()), 14..text.len());
}

/// A continued quote's three columns end inside a tab before its `>`: the tab's rest stands for the
/// blank past the `>`, so the blank there is the item's indent and `c` leaves the wider item.
#[test]
fn a_line_in_an_item_past_a_tab_before_its_quote_marker_does_not_end_it() {
    for (before, at) in [("\t", 6), (" \t", 7), ("  \t", 8)] {
        let text = format!("> q\n{before}>- a\n{before}>\n{before}>    b\n{before}>\n{before}>  c");
        let failed = agreed(&text, vec![edit(at..at, " ")], Plan::default());
        assert_eq!(failed, [3], "{text:?}");
    }
    let text = ">  - a\n> - \n\t>   1. a\n\t>  - ";
    assert_eq!(agreed(text, vec![edit(7..7, "\t")], Plan::default()), [1]);
    // The tab's rest is the column the `>` takes, so `\t>  - a` indents its item 4, not 3.
    let text = "> q\n>- a\n>\n>      b\n>\n>   c";
    assert_eq!(
        agreed(text, vec![edit(4..5, "\t>  ")], Plan::default()),
        [3]
    );
}

/// `c` leaves `b`, an item inside an inner quote, once `b` widens: the chain that holds `c` holds
/// `b`, whose indent no command compares, and the quote inside `a` still ends no window.
#[test]
fn a_line_an_item_inside_an_inner_quote_holds_does_not_end_it() {
    let text = "- a\n  > - b\n  >\n  >   c";
    assert_eq!(agreed(text, vec![edit(9..9, " ")], Plan::default()), [3]);
}

/// Each `>`'s three columns count from the scan's end past the one before: `>>\t- a` indents its
/// item 3 past the quote part, `> > - a` 2, so `c` leaves the item.
#[test]
fn a_line_in_an_item_past_two_quotes_of_another_spacing_does_not_end_it() {
    let text = "> q\n>>\t- a\n>>\n>>      b\n>>\n>>   c";
    assert_eq!(
        agreed(text, vec![edit(4..7, "> > ")], Plan::default()),
        [2, 3]
    );
}
