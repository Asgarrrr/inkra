//! The `>`s of the quotes inside a holder: read as pulldown-cmark's container walk reads them, and
//! written so that they read again (list editing spec, D2).

use proptest::prelude::*;
use pulldown_cmark::{Event, Parser, Tag, TagEnd};

use crate::items::columns::InnerWalk;
use crate::list_edit::Doc;
use crate::spans::line_ranges;
use crate::{cmark::options, parse};

/// The inner `>`s of the line starting at `line`.
fn inner_markers(text: &str, line: usize) -> Vec<usize> {
    let markdown = parse(text);
    let doc = Doc {
        text,
        markdown: &markdown,
    };
    let line = doc.line_at(line);
    let walk = line.inner().walk.iter();
    walk.flat_map(InnerWalk::marks).map(|(at, _)| at).collect()
}

/// pulldown-cmark starts a quote's range at its `>`, past the holder's container bytes, so no
/// quote inside a holder starts at a line's start: `inner_walk` counts the quotes above a line by
/// one search whose found and not-found answers are the same.
#[test]
fn no_holder_quote_starts_a_line() {
    let notes = [
        "- a\n\n  > q\nlazy",
        "-\t> q\n\t> r",
        "- a\n\n\t> q\n\t> r",
        "1. a\n\n   > q\n   > r",
        "- > > q\n  > > r",
        "> q\n- a\n\n  > b",
        "- a\n\n  >\n  > q",
        "- >\n  > q",
    ];
    for text in notes {
        let markdown = parse(text);
        let doc = Doc {
            text,
            markdown: &markdown,
        };
        let mut read = 0;
        for range in line_ranges(text, 0) {
            let quotes = doc.line_at(range.start).quotes_in_holder();
            read += quotes.len();
            assert!(
                quotes.iter().all(|quote| quote.start.get() != range.start),
                "a quote in a holder starts the line at {} of {text:?}",
                range.start
            );
        }
        assert!(read > 0, "{text:?} holds no quote in a holder");
    }
}

/// A tab the holder splits leaves its other columns before the `>`: four of them make it text.
#[test]
fn an_inner_quote_counts_a_split_tabs_columns_before_its_marker() {
    assert_eq!(
        inner_markers("- a\n\n \t> q\n \t  > r", 11),
        [] as [usize; 0]
    );
    assert_eq!(inner_markers("- a\n\n \t> q\n \t  > r", 5), [7]);
    assert_eq!(
        inner_markers("- a\n\n  > q\n      > r", 11),
        [] as [usize; 0]
    );
    assert_eq!(inner_markers("- a\n\n  > q\n  > r", 11), [13]);
}

/// The blockquotes and items holding the byte at `at`, and whether indented code holds it.
fn reading(text: &str, at: usize) -> (usize, usize, bool) {
    let (mut quotes, mut items, mut code) = (0usize, 0usize, false);
    for (event, range) in Parser::new_ext(text, options()).into_offset_iter() {
        match event {
            Event::Start(Tag::BlockQuote(_)) => quotes += 1,
            Event::End(TagEnd::BlockQuote(_)) => quotes -= 1,
            Event::Start(Tag::Item) => items += 1,
            Event::End(TagEnd::Item) => items -= 1,
            Event::Start(Tag::CodeBlock(_)) => code = true,
            Event::End(TagEnd::CodeBlock) => code = false,
            Event::Text(_) if range.contains(&at) => return (quotes, items, code),
            _ => {}
        }
    }
    panic!("{at} is no text in {text:?}")
}

/// The `>`s before the line's first text, which pulldown-cmark read as markers.
fn read_markers(text: &str, line: std::ops::Range<usize>) -> usize {
    let first = Parser::new_ext(text, options())
        .into_offset_iter()
        .filter(|(event, range)| matches!(event, Event::Text(_)) && line.contains(&range.start))
        .map(|(_, range)| range.start)
        .min()
        .expect("text on the line");
    text[line.start..first].matches('>').count()
}

fn blanks(len: std::ops::RangeInclusive<usize>) -> impl Strategy<Value = String> {
    prop::collection::vec(prop::sample::select(vec![' ', '\t']), len).prop_map(String::from_iter)
}

/// A `>` with blanks before it, the scan's three columns or more, and any blank after it.
fn marker(before: &'static [&'static str]) -> impl Strategy<Value = String> {
    let after = prop::sample::select(vec!["", " ", "\t", "  "]);
    (prop::sample::select(before), after).prop_map(|(before, after)| format!("{before}>{after}"))
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 4096,
        max_global_rejects: 65536,
        ..ProptestConfig::default()
    })]

    /// On each line a gutter item holds, the inner `>`s are the ones pulldown-cmark reads; and the
    /// container prefix `↩` writes there holds a new line in that line's quotes and items, its
    /// text in code exactly from four columns past the prefix.
    #[test]
    fn inner_quotes_agree_with_the_parser(
        opening in prop::collection::vec(marker(&["", " ", "\t"]), 0..=2),
        continued in prop::collection::vec(marker(&["", " ", "  ", "\t"]), 2),
        gap in blanks(1..=4),
        lead in blanks(0..=5),
        first in prop::collection::vec(marker(&["", " ", "  ", "   ", "\t", " \t"]), 1..=2),
        under in blanks(0..=6),
        item in prop::sample::select(vec!["", "- ", "-\t", "1. "]),
        second in prop::collection::vec(marker(&["", " ", "  ", "   ", "\t", " \t"]), 0..=3),
    ) {
        let (opening, continued) = (opening.concat(), continued[..opening.len()].concat());
        let depth = opening.matches('>').count();
        let text = format!(
            "{opening}-{gap}a\n{continued}\n{continued}{lead}{}q\n{continued}{under}{item}{}y",
            first.concat(),
            second.concat(),
        );
        let markdown = parse(&text);
        prop_assume!(markdown.gutters.iter().all(|gutter| gutter.quotes.len() == gutter.depth));
        prop_assume!(markdown.gutters.first().is_some_and(|gutter| gutter.depth == depth));
        let doc = Doc { text: &text, markdown: &markdown };
        let third = text.find('q').expect("a q");
        for at in [third, text.len() - 1] {
            let line = doc.line_at(at);
            let Some(content) = line.item().or_else(|| line.holder()) else {
                continue;
            };
            let leading = line.gutter.map_or(0, |gutter| gutter.quotes.len());
            let read = read_markers(&text, line.range.clone()) - leading;
            prop_assert_eq!(line.inner().shown, read, "{:?} at {}", text, at);
            // With no holder, the line's quotes open inside the item opening on it: none holds a
            // new line under it (D2).
            if line.holder().is_none() {
                continue;
            }
            let prefix = line.container_prefix(Some(doc.content_indent(content))).into_string();
            let (quotes, items, _) = reading(&text, at);
            for k in [0, 3, 4] {
                let (above, below) = text.split_at(line.range.end);
                let new = format!("\n{prefix}\n{prefix}{}z", " ".repeat(k));
                let probe = format!("{above}{new}{below}");
                let want = (quotes, items, k >= 4);
                prop_assert_eq!(reading(&probe, above.len() + new.len() - 1), want, "{:?}", probe);
            }
        }
    }
}
