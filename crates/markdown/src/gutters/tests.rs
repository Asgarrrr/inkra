//! `QuoteEnd`: where pulldown-cmark's scan of a line's `>`s stops (task boxes spec, D1).

use proptest::prelude::*;
use pulldown_cmark::{Event, Parser, Tag};

use super::{Gutter, QuoteEnd};
use crate::cmark::options;
use crate::items::{Marker, column_after};
use crate::{Markdown, parse};

/// The gutter of the line starting at `line`.
fn gutter_on(markdown: &Markdown, line: usize) -> &Gutter {
    markdown
        .gutters
        .iter()
        .find(|gutter| gutter.range.start.get() == line)
        .expect("a gutter")
}

/// The columns the scan takes, partial tabs included, plus one per `>`; open when the last `>`
/// takes no blank.
#[test]
fn the_quote_end_counts_the_columns_the_scan_takes_and_one_per_marker() {
    for (text, line, column, open) in [
        ("> a", 0, 2, false),
        (">a", 0, 1, true),
        (">\ta", 0, 2, false),
        ("> q\n \t> a", 4, 5, false),
        (">> a", 0, 3, false),
        ("> > a", 0, 4, false),
        ("   > a", 0, 5, false),
        ("> q\na", 4, 0, false),
    ] {
        let quote = gutter_on(&parse(text), line).quote;
        assert_eq!(quote, QuoteEnd { column, open }, "{text:?} at {line}");
    }
}

/// A quote marker: up to three spaces or a tab before it, and a space, a tab or nothing after it.
fn quote() -> impl Strategy<Value = String> {
    let before = prop::sample::select(vec!["", " ", "  ", "   ", "\t"]);
    let after = prop::sample::select(vec!["", " ", "\t"]);
    (before, after).prop_map(|(before, after)| format!("{before}>{after}"))
}

fn blanks(len: std::ops::RangeInclusive<usize>) -> impl Strategy<Value = String> {
    prop::collection::vec(prop::sample::select(vec![' ', '\t']), len).prop_map(String::from_iter)
}

proptest! {
    // About one case in three puts a `>` past the scan's three columns, which the test rejects.
    #![proptest_config(ProptestConfig {
        cases: 2048,
        max_global_rejects: 4096,
        ..ProptestConfig::default()
    })]

    /// pulldown-cmark holds `b` in the item past a blank line exactly when `b`'s column past its
    /// quote end reaches the item's content column past its marker line's: the column it counts
    /// an item's indent from.
    #[test]
    fn quote_end_agrees_with_the_parser(
        opening in prop::collection::vec(quote(), 1..=2),
        continued in prop::collection::vec(quote(), 2),
        gap in blanks(1..=5),
        lead in blanks(0..=6),
    ) {
        let (opening, continued) = (opening.concat(), continued[..opening.len()].concat());
        let depth = opening.matches('>').count();
        let text = format!("{opening}-{gap}a\n{continued}\n{continued}{lead}b");
        let line = text.rfind('\n').expect("three lines") + 1;
        let b = text.len() - 1;
        let markdown = parse(&text);
        // A `>` the scan does not reach is text, and its line lazy: no quote end to compare.
        let full = markdown.gutters.len() == 3
            && markdown.gutters.iter().all(|gutter| gutter.quotes.len() == depth);
        prop_assume!(full && markdown.structure.items.len() == 1);
        let held = Parser::new_ext(&text, options())
            .into_offset_iter()
            .any(|(event, range)| matches!(event, Event::Start(Tag::Item)) && range.contains(&b));
        let marker = opening.len();
        let content = Marker::at(&text, 0, marker).content_column - gutter_on(&markdown, 0).quote.column;
        let indent = column_after(0, &text.as_bytes()[line..b]) - gutter_on(&markdown, line).quote.column;
        prop_assert_eq!(held, indent >= content, "{:?}", text);
    }
}
