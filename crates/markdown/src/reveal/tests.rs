use std::ops::Range;

use inkra_text::ByteOffset;
use proptest::prelude::*;

use super::{Conceal, Conceals, is_active};
use crate::parse;

fn range(start: usize, end: usize) -> Range<ByteOffset> {
    ByteOffset::new(start)..ByteOffset::new(end)
}

fn bold() -> Conceal {
    // "a **b** c": the opening `**`.
    Conceal {
        element: range(2, 7),
        marker: range(2, 4),
        replacement: "",
    }
}

#[test]
fn a_caret_away_from_the_element_leaves_it_hidden() {
    assert!(is_active(&bold(), &range(0, 0)));
    assert!(is_active(&bold(), &range(1, 1)));
    assert!(is_active(&bold(), &range(8, 8)));
}

#[test]
fn a_caret_at_either_end_or_inside_reveals_it() {
    for caret in [2, 3, 5, 7] {
        assert!(!is_active(&bold(), &range(caret, caret)), "caret {caret}");
    }
}

#[test]
fn a_selection_reveals_what_it_touches() {
    assert!(!is_active(&bold(), &range(0, 2)));
    assert!(!is_active(&bold(), &range(7, 9)));
    assert!(is_active(&bold(), &range(0, 1)));
}

#[test]
fn touched_lists_each_touched_element_once_per_conceal() {
    let closing = Conceal {
        element: range(2, 7),
        marker: range(5, 7),
        replacement: "",
    };
    let other = Conceal {
        element: range(10, 13),
        marker: range(10, 11),
        replacement: "",
    };
    let conceals = Conceals::from(vec![bold(), closing, other]);
    let at_bold = range(3, 3);
    assert_eq!(conceals.touched(&at_bold).count(), 2);
    let away = range(8, 8);
    assert_eq!(conceals.touched(&away).count(), 0);
    let inside_bold = range(4, 4);
    assert!(
        conceals
            .touched(&at_bold)
            .eq(conceals.touched(&inside_bold))
    );
}

fn fragment() -> impl Strategy<Value = String> {
    prop_oneof![
        Just("```\n".to_string()),
        Just("~~~rs\n".to_string()),
        Just("# ".to_string()),
        Just("> ".to_string()),
        Just("- ".to_string()),
        Just("- [ ] ".to_string()),
        Just("1. ".to_string()),
        Just("  ".to_string()),
        Just("**".to_string()),
        Just("*".to_string()),
        Just("~~".to_string()),
        Just("`".to_string()),
        Just("[".to_string()),
        Just("](u)".to_string()),
        Just("[[p|a]]".to_string()),
        "[a-z ]{1,4}".prop_map(String::from),
        Just("\n".to_string()),
        Just("\n\n".to_string()),
    ]
}

proptest! {
    /// Over every selection, either way round, the search answers what a scan of every conceal does.
    #[test]
    fn touched_answers_what_a_scan_of_every_conceal_does(
        fragments in prop::collection::vec(fragment(), 0..24)
    ) {
        let text = fragments.concat();
        let conceals = parse(&text).conceals;
        for start in 0..=text.len() {
            for end in 0..=text.len() {
                let selection = range(start, end);
                let scan: Vec<_> = conceals
                    .iter()
                    .filter(|conceal| !is_active(conceal, &selection))
                    .collect();
                let searched: Vec<_> = conceals.touched(&selection).collect();
                prop_assert_eq!(searched, scan, "{:?} at {:?}", text, selection);
            }
        }
    }
}
