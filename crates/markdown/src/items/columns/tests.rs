//! `QuoteStop`: where pulldown-cmark's scan of a line's `>`s stops (task boxes spec, D1).

use proptest::prelude::*;
use pulldown_cmark::{Event, Parser, Tag};

use super::{Gutter, QuoteStop};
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
fn the_quote_stop_counts_the_columns_the_scan_takes_and_one_per_marker() {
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
        let quote = gutter_on(&parse(text), line).quote();
        assert_eq!(quote, QuoteStop { column, open }, "{text:?} at {line}");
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
    /// quote stop reaches the item's content column past its marker line's: the column it counts
    /// an item's indent from.
    #[test]
    fn quote_stop_agrees_with_the_parser(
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
        // A `>` the scan does not reach is text, and its line lazy: no quote stop to compare.
        let full = markdown.gutters.len() == 3
            && markdown.gutters.iter().all(|gutter| gutter.quotes.len() == depth);
        prop_assume!(full && markdown.structure.items.len() == 1);
        let held = Parser::new_ext(&text, options())
            .into_offset_iter()
            .any(|(event, range)| matches!(event, Event::Start(Tag::Item)) && range.contains(&b));
        let marker = opening.len();
        let content = Marker::at(&text, 0, marker).content_column - gutter_on(&markdown, 0).quote().column;
        let indent = column_after(0, &text.as_bytes()[line..b]) - gutter_on(&markdown, line).quote().column;
        prop_assert_eq!(held, indent >= content, "{:?}", text);
    }
}

/// A `>` as a continued line writes it: up to three columns of blanks before it, any blank after.
fn continued_quote() -> impl Strategy<Value = String> {
    let before = prop::sample::select(vec!["", " ", "  ", "   ", "\t", " \t", "  \t"]);
    let after = prop::sample::select(vec!["", " ", "\t", "\t\t", " \t", "  "]);
    (before, after).prop_map(|(before, after)| format!("{before}>{after}"))
}

/// The blockquotes holding `y`, and whether an indented code block holds it.
fn reading_of_y(text: &str) -> (usize, bool) {
    let y = text.rfind('y').expect("a y");
    let (mut depth, mut code, mut found) = (0usize, false, None);
    for (event, range) in Parser::new_ext(text, options()).into_offset_iter() {
        match event {
            Event::Start(Tag::BlockQuote(_)) => depth += 1,
            Event::End(pulldown_cmark::TagEnd::BlockQuote(_)) => depth -= 1,
            Event::Start(Tag::CodeBlock(pulldown_cmark::CodeBlockKind::Indented)) => code = true,
            Event::End(pulldown_cmark::TagEnd::CodeBlock) => code = false,
            Event::Text(_) if range.contains(&y) => found = Some((depth, code)),
            _ => {}
        }
    }
    found.expect("y is text")
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 4096,
        max_global_rejects: 65536,
        ..ProptestConfig::default()
    })]

    /// The quote part `↩` writes, copied from a source line's bytes through its `depth`th `>` and
    /// closed by a space when that `>` had no blank there, rescans as `depth` closed quotes at the
    /// source's quote stop; and pulldown-cmark reads it as that many quotes, with the indent past
    /// it that `Written::indent` gives.
    #[test]
    fn a_written_quote_part_reads_as_its_source(
        quotes in prop::collection::vec(continued_quote(), 1..=3),
        depth in 1usize..=3,
    ) {
        let open = quotes.len();
        prop_assume!(depth <= open);
        let source = quotes.concat();
        let text = format!("{} q\n{source}x", ">".repeat(open));
        let markdown = parse(&text);
        let gutter = gutter_on(&markdown, open + 3);
        prop_assume!(gutter.quotes.len() == open);
        let written = super::Written::quotes(Some(gutter), &text, depth);
        let indent = written.indent() - super::Indent(0);
        let written = written.into_string();
        let mut count = 0;
        let (end, quote) = super::scan_quotes(written.as_bytes(), depth, |_| count += 1);
        prop_assert_eq!((count, end, quote.open), (depth, written.len(), false), "{:?}", written);
        let (_, at_source) = super::scan_quotes(source.as_bytes(), depth, |_| {});
        prop_assert_eq!(quote.column, at_source.column + usize::from(at_source.open));
        for k in 0..=4 {
            let probe = format!("{text}\n{}\n{}{}y", ">".repeat(depth), written, " ".repeat(k));
            let read = reading_of_y(&probe);
            prop_assert_eq!(read, (depth, indent + k.cast_signed() >= 4), "{:?} k={}", probe, k);
        }
    }
}

/// An indent counts past the leading quote part only: past an inner `>`, it is not where that
/// quote's items count from (D9).
#[test]
#[should_panic(expected = "past an inner `>`")]
fn an_indent_past_an_inner_quote_marker_panics() {
    let text = "- a\n  > - b";
    let _ = parse(text).indent(text, inkra_text::ByteOffset::new(8));
}

/// A marker's content indent measured on its line equals the one its written line gives, and a
/// marker's width is its text's length.
#[test]
fn a_measured_marker_content_matches_the_written_one() {
    use super::{Indent, Written};
    use crate::items::kind::Kind;
    let kinds = [
        (Kind::Bullet(b'-'), 0),
        (Kind::at("9. ", 0), 1),
        (Kind::at("09) ", 0), 1),
        (Kind::at("99. ", 0), 1),
    ];
    for (kind, step) in kinds {
        assert_eq!(kind.width(step), kind.nth(step).len());
    }
    for text in [
        "- a",
        "> - a",
        ">\t- a",
        ">\t\t>- a",
        "> > \t- a",
        ">>  - a",
    ] {
        let markdown = parse(text);
        let gutter = markdown.gutters.first();
        for (target, (kind, blanks)) in (0..6).zip(
            kinds
                .into_iter()
                .cycle()
                .zip([" ", "\t", "  "].into_iter().cycle()),
        ) {
            let target = Indent(target);
            let mut written = Written::reopened(gutter, text);
            written.pad_to(target);
            let (_, content) = written.push_marker(kind, blanks);
            assert_eq!(
                Indent::of_marker(gutter, text, target, kind, blanks),
                content,
                "{text:?} {target:?}"
            );
        }
    }
}
