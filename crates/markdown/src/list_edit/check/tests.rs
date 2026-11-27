//! The judge on hand-built candidates: each condition, the map, the exemption and the parse bound
//! (list editing spec, D10, Tests).

use std::ops::Range;

use inkra_text::{ByteOffset, Hunk};

use super::{
    Added, COPIES, Candidate, Changed, PARSES, Place, Plan, Removed, Who, failed, first_holding,
};
use crate::list_edit::{Doc, continue_list, hunk, plans};
use crate::{Markdown, parse};

fn candidate(hunks: Vec<Hunk>, plan: Plan) -> Candidate {
    Candidate {
        hunks,
        caret: ByteOffset::new(0),
        plan,
    }
}

fn edit(range: Range<usize>, text: &str) -> Hunk {
    hunk(range, text.to_owned())
}

fn doc<'a>(text: &'a str, markdown: &'a Markdown) -> Doc<'a> {
    Doc { text, markdown }
}

/// The conditions `candidate` fails on `text`.
fn fails(text: &str, candidate: &Candidate) -> Vec<u8> {
    let markdown = parse(text);
    failed(doc(text, &markdown), candidate)
}

/// Item `item`, moved to `place` with its marker rewritten to `marker`.
fn rewritten(item: usize, marker: usize, place: Place) -> Changed {
    Changed {
        marker: Some(ByteOffset::new(marker)),
        ..Changed::placed(item, place)
    }
}

#[test]
fn an_item_the_plan_does_not_add_fails_the_items_alone() {
    let unplanned = candidate(vec![edit(3..3, "\n- ")], Plan::default());
    assert_eq!(fails("- a", &unplanned), [1]);
}

/// L1's regression: the split leaves `9. a` under a paragraph it cannot interrupt.
#[test]
fn a_split_that_turns_an_item_into_text_fails_the_items() {
    let split = candidate(vec![edit(8..8, "\n    ")], Plan::default());
    assert!(fails("10. a\n\t# h\n\t9. a", &split).contains(&1));
}

/// The two quotes join: the second's opener no longer opens one.
#[test]
fn a_lost_quote_fails_the_quotes_alone() {
    let joined = candidate(vec![edit(3..4, ""), edit(10..10, " ")], Plan::default());
    assert_eq!(fails("> a\n\n> b\n\nc", &joined), [2]);
}

/// `⌫` on the marker: a definition cannot interrupt a paragraph, so it turns into its text.
#[test]
fn a_line_that_changes_its_leaf_kind_fails_the_lines_alone() {
    let removed = Plan {
        removed: vec![Removed {
            item: 0,
            heir: None,
        }],
        ..Plan::default()
    };
    let backspace = candidate(vec![edit(5..7, "")], removed);
    assert_eq!(fails("para\n- [a]: /u", &backspace), [3]);
}

/// The plan means the new item to take the lazy line, which the empty item cannot hold.
#[test]
fn a_line_that_changes_its_holder_fails_the_lines_alone() {
    let continued = Plan {
        added: vec![Added {
            marker: ByteOffset::new(4),
            place: Place {
                parent: None,
                previous: Some(Who::Old(0)),
            },
            takes: Some(Who::Old(0)),
        }],
        ..Plan::default()
    };
    let unprefixed = candidate(vec![edit(3..3, "\n- ")], continued);
    assert_eq!(fails("- a\nb", &unprefixed), [3]);
}

/// Every line keeps its kind, but the two paragraphs merge into one.
#[test]
fn two_blocks_that_merge_fail_the_boundaries_alone() {
    let filled = candidate(vec![edit(2..2, "x")], Plan::default());
    assert_eq!(fails("a\n\nb", &filled), [4]);
}

#[test]
fn a_fence_opened_in_an_item_that_swallows_the_rest_fails_the_boundaries() {
    let fence = candidate(vec![edit(2..3, "```")], Plan::default());
    assert!(fails("- a\n\n  b", &fence).contains(&4));
}

/// `⇥` on `b`: two blanks, then `-` rewritten as `*`, the kind of the list it joins.
#[test]
fn a_rewritten_marker_holds_at_the_offset_its_plan_gives() {
    let text = "- a\n  * x\n- b";
    let hunks = || vec![edit(10..10, "  "), edit(10..11, "*")];
    let place = Place {
        parent: Some(Who::Old(0)),
        previous: Some(Who::Old(1)),
    };
    let planned = Plan {
        changed: vec![rewritten(2, 12, place)],
        ..Plan::default()
    };
    assert_eq!(fails(text, &candidate(hunks(), planned)), Vec::<u8>::new());
    let unplanned = Plan {
        changed: vec![Changed::placed(2, place)],
        ..Plan::default()
    };
    assert_eq!(fails(text, &candidate(hunks(), unplanned)), [1]);
}

#[test]
fn a_renumbering_that_grows_a_digit_needs_its_marker_in_the_plan() {
    let text = "9. a\n9. b";
    let hunks = || vec![edit(5..6, "10")];
    let place = Place {
        parent: None,
        previous: Some(Who::Old(0)),
    };
    let planned = Plan {
        changed: vec![rewritten(1, 5, place)],
        ..Plan::default()
    };
    assert_eq!(fails(text, &candidate(hunks(), planned)), Vec::<u8>::new());
    let unplanned = Plan {
        changed: vec![Changed::placed(1, place)],
        ..Plan::default()
    };
    assert_eq!(fails(text, &candidate(hunks(), unplanned)), [1]);
}

/// `⇥` on `- p\n- |`: `p` turns into a heading and the empty item into a fallback one (D8).
#[test]
fn an_item_that_enters_the_transient_reading_holds_only_when_marked() {
    let text = "- p\n- ";
    let place = Place {
        parent: Some(Who::Old(0)),
        previous: None,
    };
    let marked = Plan {
        changed: vec![Changed::placed(1, place)],
        transient: vec![Who::Old(1)],
        ..Plan::default()
    };
    let indent = || vec![edit(4..4, "  ")];
    assert_eq!(fails(text, &candidate(indent(), marked)), Vec::<u8>::new());
    let unmarked = Plan {
        changed: vec![Changed::placed(1, place)],
        ..Plan::default()
    };
    assert_eq!(fails(text, &candidate(indent(), unmarked)), [1]);
}

/// `⇧⇥` and `↩` on `- p\n  - |`, whose old parse reads `p` as a heading (D8).
#[test]
fn an_item_that_leaves_the_transient_reading_holds() {
    let text = "- p\n  - ";
    let markdown = parse(text);
    let plan = plans::outdented_fallback(doc(text, &markdown), 0, 4, ByteOffset::new(4));
    let outdent = candidate(vec![edit(4..6, "")], plan);
    assert_eq!(failed(doc(text, &markdown), &outdent), Vec::<u8>::new());
    let enter = continue_list(text, &markdown, ByteOffset::new(8));
    assert_eq!(enter.map(|edit| edit.hunks), Some(vec![edit(4..6, "")]));
}

/// The copies `↩` at `caret` parses.
fn copies(text: &str, caret: usize) -> usize {
    COPIES.set(0);
    let _ = continue_list(text, &parse(text), ByteOffset::new(caret));
    COPIES.get()
}

#[test]
fn a_key_parses_one_copy_when_its_first_candidate_holds() {
    assert_eq!(copies("- a", 3), 1);
    assert_eq!(copies("- a\n- b", 6), 1);
}

#[test]
fn a_key_whose_first_candidate_fails_parses_the_next() {
    assert_eq!(copies("para\n- abc", 7), 2);
}

#[test]
fn the_judge_parses_no_more_than_its_bound() {
    let text = "- a";
    let markdown = parse(text);
    let failing = (0..PARSES + 2).map(|_| candidate(vec![edit(3..3, "\n- ")], Plan::default()));
    COPIES.set(0);
    assert!(first_holding(doc(text, &markdown), failing).is_none());
    assert_eq!(COPIES.get(), PARSES);
}
