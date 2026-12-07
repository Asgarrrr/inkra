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

/// An item written where an old fallback marker stood is the hunk's, not the fallback line's, so
/// R2 does not let it open unnamed.
#[test]
fn an_item_a_hunk_writes_over_a_fallback_marker_needs_the_plan() {
    let unplanned = candidate(vec![edit(6..6, "- b\n  ")], Plan::default());
    assert!(fails("- a\n  - ", &unplanned).contains(&1));
}

/// A blank line after `r` ends the quote inside the item, so `z` leaves it: no gutter counts that
/// quote, but the line's containers still change.
#[test]
fn a_line_that_leaves_a_quote_inside_its_item_fails_the_lines() {
    let blank = candidate(vec![edit(17..17, "\n  ")], Plan::default());
    assert_eq!(fails("- a\n\n  > q\n  > r\n  z", &blank), [3]);
}

/// A hunk past the text start leaves the line its head, which holds no leaf before the hunk: the
/// result reads a paragraph there, so the kinds differ (J1 amendment 4).
#[test]
fn a_head_that_holds_no_leaf_fails_the_lines() {
    let joined = candidate(vec![edit(3..4, "")], Plan::default());
    assert_eq!(fails("- > a", &joined), [3]);
}

/// `q` enters a quote that opens at its own text start, inside its item.
#[test]
fn a_line_that_enters_a_quote_inside_its_item_fails_the_quotes_and_the_lines() {
    let quoted = candidate(vec![edit(5..5, "> ")], Plan::default());
    assert_eq!(fails("- a\n\n  q", &quoted), [2, 3]);
}

/// The inner quote's opener survives at a mapped offset, but nested one level shallower.
#[test]
fn a_quote_kept_one_level_shallower_fails_the_quotes() {
    let outer_gone = candidate(vec![edit(0..2, "")], Plan::default());
    assert!(fails("> > a", &outer_gone).contains(&2));
}

/// Condition 1 reads the list of an ordered item whose number a hunk writes: `3)` starts a list.
#[test]
fn a_rewritten_number_that_starts_a_list_fails_the_items() {
    let restarted = Plan {
        changed: [Changed {
            item: 1,
            marker: Some(ByteOffset::new(5)),
            place: None,
            takes: None,
        }]
        .into(),
        ..Plan::default()
    };
    let rewrite = candidate(vec![edit(5..7, "3)")], restarted);
    assert!(fails("1. a\n2. b", &rewrite).contains(&1));
}

/// An item the result reads as a fallback, under a paragraph it cannot interrupt, may not open
/// (R2).
#[test]
fn a_kept_item_the_result_reads_as_a_fallback_passes_the_items() {
    let joined = candidate(vec![edit(2..3, "")], Plan::default());
    assert!(!fails("p\n\n- ", &joined).contains(&1));
}

/// An empty item the plan removes and the hunks keep is no fallback the result may open.
#[test]
fn a_removed_empty_item_the_hunks_keep_fails_the_items() {
    let removed = Plan {
        removed: [Removed {
            item: 1,
            heir: None,
        }]
        .into(),
        ..Plan::default()
    };
    let kept = candidate(vec![edit(2..3, "b")], removed);
    assert_eq!(fails("- a\n- ", &kept), [1]);
}

/// L1's regression: the split leaves `9. a` under a paragraph it cannot interrupt.
#[test]
fn a_split_that_turns_an_item_into_text_fails_the_items() {
    let split = candidate(vec![edit(8..8, "\n    ")], Plan::default());
    assert!(fails("10. a\n\t# h\n\t9. a", &split).contains(&1));
}

/// `⌫` on the empty marker line hands `c` to `a`, whose paragraph then runs on below the hunk's
/// line: condition 4 starts past the removed item's lines, which condition 3 reads.
#[test]
fn a_leaf_the_result_joins_past_the_last_hunks_line_passes_the_boundaries() {
    let removed = Plan {
        removed: [Removed {
            item: 1,
            heir: Some(Who::Old(0)),
        }]
        .into(),
        ..Plan::default()
    };
    let gone = candidate(vec![edit(3..6, "")], removed);
    assert_eq!(fails("- a\n- \n  c\n\n  d", &gone), Vec::<u8>::new());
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
        removed: [Removed {
            item: 0,
            heir: None,
        }]
        .into(),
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

/// The plan's lookups binary-search its removals and changes, so the order a plan names them in
/// gives the same verdict.
#[test]
fn a_plan_names_its_removals_in_any_order() {
    let removing = |order: [usize; 2]| {
        let removed = order.map(|item| Removed { item, heir: None }).into();
        let plan = Plan {
            removed,
            ..Plan::default()
        };
        fails("- a\n- b", &candidate(vec![edit(0..7, "")], plan))
    };
    assert_eq!(removing([1, 0]), Vec::<u8>::new());
    assert_eq!(removing([0, 1]), Vec::<u8>::new());
}

/// The check is a `debug_assert!`, so a release build has nothing to panic.
#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "an item named twice")]
fn a_plan_that_changes_one_item_twice_is_a_caller_bug() {
    let place = Place {
        parent: None,
        previous: None,
    };
    let plan = Plan {
        changed: [Changed::placed(0, place), Changed::placed(0, place)].into(),
        ..Plan::default()
    };
    fails("- a\n- b", &candidate(Vec::new(), plan));
}

/// A plan that adds one top-level item at `marker`.
fn one_item(marker: usize) -> Plan {
    Plan {
        added: vec![Added {
            marker: ByteOffset::new(marker),
            place: Place {
                parent: None,
                previous: None,
            },
            takes: None,
        }],
        ..Plan::default()
    }
}

/// The added item wraps the quote: one quote still holds `a`'s text, so condition 2 holds; the
/// order of the containers is no condition's, and `a`'s holder is the item the plan adds.
#[test]
fn a_quote_an_added_item_wraps_keeps_its_nesting() {
    let wrapped = candidate(vec![edit(0..0, "- ")], one_item(0));
    assert_eq!(fails("> a", &wrapped), Vec::<u8>::new());
}

#[test]
fn a_line_whose_text_start_a_hunk_replaces_is_no_kept_line() {
    let heading = candidate(vec![edit(0..1, "# a")], Plan::default());
    assert_eq!(fails("a", &heading), Vec::<u8>::new());
}

/// `p` leaves the transient heading, exempt; `[a]: /u` turns into text, which is not.
#[test]
fn an_exempt_leaf_exempts_no_line_of_another_leaf() {
    let text = "- p\n  - \n\npara\n- [a]: /u";
    let markdown = parse(text);
    let plan = Plan {
        removed: [Removed {
            item: 1,
            heir: None,
        }]
        .into(),
        added: vec![plans::outdented_fallback(
            doc(text, &markdown),
            0,
            ByteOffset::new(4),
        )],
        ..Plan::default()
    };
    let hunks = vec![edit(4..6, ""), edit(15..17, "")];
    assert_eq!(failed(doc(text, &markdown), &candidate(hunks, plan)), [3]);
}

/// The marker line of `- - a` goes with its first item, the outer one, to that item's heir.
#[test]
fn a_removed_marker_lines_text_goes_to_its_first_items_heir() {
    let plan = |outer, inner| Plan {
        removed: [
            Removed {
                item: 1,
                heir: outer,
            },
            Removed {
                item: 2,
                heir: inner,
            },
        ]
        .into(),
        ..Plan::default()
    };
    let text = "- x\n- - a";
    let unmarked = || vec![edit(4..8, "  ")];
    let outer = candidate(unmarked(), plan(Some(Who::Old(0)), None));
    assert_eq!(fails(text, &outer), Vec::<u8>::new());
    let inner = candidate(unmarked(), plan(None, Some(Who::Old(0))));
    assert_eq!(fails(text, &inner), [3]);
}

/// The code keeps its line, but inside the item its text starts two columns further.
#[test]
fn a_block_past_the_last_hunk_that_moves_in_its_line_fails_the_boundaries() {
    let wrapped = candidate(vec![edit(0..0, "- ")], one_item(0));
    assert!(fails("x\n\n      a", &wrapped).contains(&4));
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
        changed: [rewritten(2, 12, place)].into(),
        ..Plan::default()
    };
    assert_eq!(fails(text, &candidate(hunks(), planned)), Vec::<u8>::new());
    let unplanned = Plan {
        changed: [Changed::placed(2, place)].into(),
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
        changed: [rewritten(1, 5, place)].into(),
        ..Plan::default()
    };
    assert_eq!(fails(text, &candidate(hunks(), planned)), Vec::<u8>::new());
    let unplanned = Plan {
        changed: [Changed::placed(1, place)].into(),
        ..Plan::default()
    };
    assert_eq!(fails(text, &candidate(hunks(), unplanned)), [1]);
}

/// `⇧⇥` and `↩` on `- p\n  - |`, whose old parse reads `p` as a heading (D8).
#[test]
fn an_item_that_leaves_the_transient_reading_holds() {
    let text = "- p\n  - ";
    let markdown = parse(text);
    let plan = Plan {
        added: vec![plans::outdented_fallback(
            doc(text, &markdown),
            0,
            ByteOffset::new(4),
        )],
        ..Plan::default()
    };
    let outdent = candidate(vec![edit(4..6, "")], plan);
    assert_eq!(failed(doc(text, &markdown), &outdent), Vec::<u8>::new());
    let enter = continue_list(text, &markdown, ByteOffset::new(8));
    assert_eq!(enter.map(|edit| edit.hunks), Some(vec![edit(4..6, "")]));
}

/// `⇥` on `- p\n- |`: the item reads as no item and `p` as a heading until text arrives, so its
/// line holds only with the transient mark, which hands it to the item's new parent (D8).
#[test]
fn an_item_that_enters_the_transient_reading_holds_when_marked() {
    let text = "- p\n- ";
    let hunks = || vec![edit(4..4, "  ")];
    let place = Place {
        parent: Some(Who::Old(0)),
        previous: None,
    };
    let marked = Plan {
        changed: [Changed::placed(1, place)].into(),
        transient: [1].into(),
        ..Plan::default()
    };
    assert_eq!(fails(text, &candidate(hunks(), marked)), Vec::<u8>::new());
    let unmarked = Plan {
        changed: [Changed::placed(1, place)].into(),
        ..Plan::default()
    };
    assert_eq!(fails(text, &candidate(hunks(), unmarked)), [3]);
}

/// A transient item that reads as no item hands its children to its planned parent (D8).
#[test]
fn a_transient_item_read_as_no_item_hands_its_children_to_its_planned_parent() {
    let text = "1. a\n1. \n   - b";
    let hunks = || vec![edit(5..5, "   "), edit(12..12, "   ")];
    let place = Place {
        parent: Some(Who::Old(0)),
        previous: None,
    };
    let marked = Plan {
        changed: [Changed::placed(1, place)].into(),
        transient: [1].into(),
        ..Plan::default()
    };
    assert_eq!(fails(text, &candidate(hunks(), marked)), Vec::<u8>::new());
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

/// An empty marker line, an item's or a fallback's, keeps the quotes that hold it: it leaves none
/// below the line above, though it has no text to keep.
#[test]
fn an_empty_marker_line_that_leaves_a_quote_fails_the_lines() {
    for (text, range) in [
        ("> - a\n> - ", 6..8),
        ("> p\n> * ", 4..6),
        ("> > p\n> > * ", 8..10),
        ("> a\n>\n> - ", 6..8),
    ] {
        let unquoted = candidate(vec![edit(range.clone(), "")], Plan::default());
        assert!(
            fails(text, &unquoted).contains(&3),
            "{text:?} with {range:?}"
        );
    }
    // A marker inside an inner quote is no fallback item (D8), so the item opened there is unnamed.
    let unquoted = candidate(vec![edit(12..14, "")], Plan::default());
    assert_eq!(fails("- a\n\n  > p\n  > * ", &unquoted), [1]);
}

/// `2. b` joins `a`'s paragraph once the blank line goes: an expected item the result lacks, with no
/// fallback on its line, fails the items.
#[test]
fn an_expected_item_the_result_lacks_fails_the_items() {
    let joined = candidate(vec![edit(3..4, "")], Plan::default());
    assert_eq!(fails("- a\n\n  2. b\n- c", &joined), [1, 4]);
}

/// R1: a bullet whose marker a hunk writes may leave its list; `* b` starts one.
#[test]
fn a_rewritten_bullet_that_starts_a_list_passes_the_items() {
    let restarted = Plan {
        changed: [Changed {
            item: 1,
            marker: Some(ByteOffset::new(4)),
            place: None,
            takes: None,
        }]
        .into(),
        ..Plan::default()
    };
    let rewrite = candidate(vec![edit(4..5, "*")], restarted);
    assert!(!fails("- a\n- b", &rewrite).contains(&1));
}

/// An empty marker line stays at its marker: the line a hunk appends at its end is another.
#[test]
fn a_line_appended_below_an_empty_marker_line_leaves_it_in_place() {
    let appended = candidate(vec![edit(1..1, "\nb")], Plan::default());
    assert_eq!(fails("-", &appended), []);
}

/// R1 reads the list of an item whose marker a hunk writes as a number: `1.` over a bullet starts a
/// list.
#[test]
fn a_number_written_over_a_bullet_that_starts_a_list_fails_the_items() {
    let numbered = Plan {
        changed: [Changed {
            item: 1,
            marker: Some(ByteOffset::new(4)),
            place: None,
            takes: None,
        }]
        .into(),
        ..Plan::default()
    };
    let rewrite = candidate(vec![edit(4..5, "1.")], numbered);
    assert!(fails("- a\n- b", &rewrite).contains(&1));
}

/// Condition 4 starts past a transient item's lines: read as no item, as `⇧⇥` leaves it under the
/// outdented item's paragraph, it hands them to its planned parent, which condition 3 reads (D8).
#[test]
fn condition_4_starts_past_a_transient_items_lines() {
    let text = "- p\n  - a\n  9. \n     a";
    let hunks = || vec![edit(4..6, ""), edit(12..14, "1.")];
    let changed = || {
        let outdented = Place {
            parent: None,
            previous: Some(Who::Old(0)),
        };
        let under = Place {
            parent: Some(Who::Old(1)),
            previous: None,
        };
        [
            Changed {
                takes: Some(Who::Old(0)),
                ..Changed::placed(1, outdented)
            },
            rewritten(2, 10, under),
        ]
        .into()
    };
    let marked = Plan {
        changed: changed(),
        transient: [2].into(),
        ..Plan::default()
    };
    assert_eq!(fails(text, &candidate(hunks(), marked)), Vec::<u8>::new());
    let unmarked = Plan {
        changed: changed(),
        ..Plan::default()
    };
    assert_eq!(fails(text, &candidate(hunks(), unmarked)), [3, 4]);
}
