use proptest::prelude::*;

use crate::{LeafKind, parse};

/// Each item's marker.
fn items(text: &str) -> Vec<usize> {
    let items = parse(text).structure.items.into_iter();
    items.map(|item| item.marker.get()).collect()
}

/// Each item's marker, end, parent and list.
fn tree(text: &str) -> Vec<(usize, usize, Option<u32>, u32)> {
    let items = parse(text).structure.items.into_iter();
    items
        .map(|item| (item.marker.get(), item.end.get(), item.parent, item.list))
        .collect()
}

fn quotes(text: &str) -> Vec<usize> {
    let quotes = parse(text).structure.quotes.into_iter();
    quotes.map(|quote| quote.start.get()).collect()
}

fn skipped(text: &str) -> Vec<&str> {
    let skipped = parse(text).structure.skipped.into_iter();
    skipped
        .map(|range| &text[range.start.get()..range.end.get()])
        .collect()
}

/// The marker past a tab's leftover columns and past the quote markers before it on its line.
#[test]
fn an_item_holds_its_marker() {
    for (text, want) in [
        ("- a", vec![0]),
        ("- 1. a", vec![0, 2]),
        ("-", vec![0]),
        ("  -\t ", vec![2]),
        ("12) a", vec![0]),
        ("- > - a", vec![0, 4]),
        ("-\t- a", vec![0, 2]),
        (">\t- a", vec![2]),
        ("- a\n\n  -\t  ", vec![0, 7]),
        ("a\n-", vec![]),
    ] {
        assert_eq!(items(text), want, "{text:?}");
    }
}

/// A child's parent is the item it nests in; an item ends before its last line ending, so the
/// last line's added `\n` reaches no offset.
#[test]
fn an_item_knows_its_end_its_parent_and_its_list() {
    assert_eq!(
        tree("- a\n  - b\n- c"),
        vec![(0, 9, None, 0), (6, 9, Some(0), 1), (10, 13, None, 0)]
    );
    assert_eq!(
        tree("- a\nb\n\n  1. c\n"),
        vec![(0, 13, None, 0), (9, 13, Some(0), 1)]
    );
}

/// Siblings share a list, not merely a parent: a block between two items, or a quote ending,
/// starts a new list.
#[test]
fn a_block_between_items_starts_a_new_list() {
    let lists = |text| {
        tree(text)
            .into_iter()
            .map(|item| item.3)
            .collect::<Vec<_>>()
    };
    assert_eq!(lists("1. a\n\npara\n\n2. x"), vec![0, 1]);
    assert_eq!(lists("> - a\n\n- b"), vec![0, 1]);
    assert_eq!(lists("- a\n* b\n- c"), vec![0, 1, 2]);
    assert_eq!(lists("- a\n  - b\n- c\n  - d"), vec![0, 1, 0, 2]);
}

/// A tab's leftover columns start the range on the line before; the item still nests by its
/// marker.
#[test]
fn an_item_starting_its_range_early_still_nests_by_its_marker() {
    let parents = tree("- a\n\n  -\t  b").into_iter().map(|item| item.2);
    assert_eq!(parents.collect::<Vec<_>>(), vec![None, Some(0)]);
}

#[test]
fn a_quote_and_an_item_open_in_document_order() {
    assert_eq!((quotes("> - a"), items("> - a")), (vec![0], vec![2]));
    assert_eq!((quotes("- > a"), items("- > a")), (vec![2], vec![0]));
}

/// A quote's range starts at its `>`, past the blanks and containers before it: the inner walk's
/// `open` count compares a quote's start with a line start, which no `>` of an inner quote is.
#[test]
fn a_quote_starts_at_its_marker() {
    for text in [
        "> a",
        "   > a",
        ">>a",
        "> > > a",
        ">\t> a",
        "> \t> a",
        "- > a",
        "1. > - > a",
        "- a\n\n  > q\n  > r",
        "- a\n\n \t> q",
    ] {
        let starts = quotes(text);
        assert!(!starts.is_empty(), "{text:?}");
        for start in starts {
            assert_eq!(text.as_bytes()[start], b'>', "{text:?} at {start}");
        }
    }
}

#[test]
fn a_block_is_skipped_from_its_first_lines_start_without_its_last_newline() {
    for (text, want) in [
        ("```\na\n```\n", vec!["```\na\n```"]),
        ("- a\n\n  ```\n  b\n  ```\n", vec!["  ```\n  b\n  ```"]),
        ("---\nt: x\n---\nb", vec!["---\nt: x\n---"]),
        ("| a |\n|---|\n| b |\n", vec!["| a |\n|---|\n| b |"]),
        ("<div>\nb\n</div>\n", vec!["<div>\nb\n</div>"]),
        ("# a\nb", vec!["# a"]),
        ("- # a", vec!["- # a"]),
        ("> # a", vec!["> # a"]),
        ("- > - [ ] a\nb", vec!["- > - [ ] a"]),
        (
            "a\n```\nb\n```\n- > - [ ] c\n# d",
            vec!["```\nb\n```", "- > - [ ] c", "# d"],
        ),
    ] {
        assert_eq!(skipped(text), want, "{text:?}");
    }
}

#[test]
fn a_setext_heading_and_a_boxed_task_are_not_skipped() {
    for text in ["a\n===", "a\n- ", "#a\n===", "- [ ] a", "- [ ] # a"] {
        assert_eq!(skipped(text), Vec::<&str>::new(), "{text:?}");
    }
}

/// Each leaf's text and kind.
fn leaves(text: &str) -> Vec<(&str, LeafKind)> {
    let leaves = parse(text).structure.leaves.into_iter();
    leaves
        .map(|leaf| {
            (
                &text[leaf.range.start.get()..leaf.range.end.get()],
                leaf.kind,
            )
        })
        .collect()
}

/// A tight item's paragraph, which pulldown-cmark opens with no event, is a paragraph as a loose
/// one is, from its first text byte to its last line's end.
#[test]
fn a_tight_and_a_loose_paragraph_are_paragraphs() {
    use LeafKind::Paragraph;
    for (text, want) in [
        ("a\nb\n\nc", vec![("a\nb", Paragraph), ("c", Paragraph)]),
        (
            "- a\nz\n- *b* c",
            vec![("a\nz", Paragraph), ("*b* c", Paragraph)],
        ),
        ("- a\n\n- b", vec![("a", Paragraph), ("b", Paragraph)]),
        ("- a\n  - b", vec![("a", Paragraph), ("b", Paragraph)]),
        ("- [ ] a", vec![("a", Paragraph)]),
        ("> q\n- > q", vec![("q", Paragraph), ("q", Paragraph)]),
        ("- a <span>x", vec![("a <span>x", Paragraph)]),
        ("- ", vec![]),
        // Its trailing blanks are its last line's, tight or loose.
        ("- a *  \n- b", vec![("a *  ", Paragraph), ("b", Paragraph)]),
        (
            "- a *  \n\n- b",
            vec![("a *  ", Paragraph), ("b", Paragraph)],
        ),
    ] {
        assert_eq!(leaves(text), want, "{text:?}");
    }
}

proptest! {
    /// pulldown-cmark decides a list's tightness once the list ends; no leaf in it moves with it.
    #[test]
    fn a_list_made_loose_moves_no_leaf(text in "[ a*_\\\\\\[\\]x&;#<>`!()-]{1,6}") {
        let tight = format!("- {text}\n- b");
        let loose = format!("{tight}\n\n- c");
        let loose = parse(&loose).structure.leaves;
        let below = loose.iter().filter(|leaf| leaf.range.start.get() < tight.len());
        prop_assert_eq!(parse(&tight).structure.leaves, below.cloned().collect::<Vec<_>>());
    }
}

/// A definition has its own kind; pulldown-cmark keeps the first of a label, so a repeated one
/// has no leaf.
#[test]
fn a_definition_is_its_own_leaf_and_a_repeated_one_has_none() {
    use LeafKind::{Definition, Paragraph};
    for (text, want) in [
        (
            "[x]: /u\nb",
            vec![("[x]: /u", Definition), ("b", Paragraph)],
        ),
        (
            "- a\n\n  [x]: /u",
            vec![("a", Paragraph), ("[x]: /u", Definition)],
        ),
        (
            "[x]: /u\n[x]: /v\nb",
            vec![("[x]: /u", Definition), ("b", Paragraph)],
        ),
    ] {
        assert_eq!(leaves(text), want, "{text:?}");
    }
}

/// A heading of either form, code, HTML, a table, a break and front matter each hold their own
/// leaf; a setext heading's range takes in its underline.
#[test]
fn each_leaf_block_has_its_kind() {
    use LeafKind::{Code, FrontMatter, Heading, Html, Paragraph, Rule, Table};
    for (text, want) in [
        ("# h", vec![("# h", Heading)]),
        ("a\n---", vec![("a\n---", Heading)]),
        ("- p\n  - ", vec![("p\n  - ", Heading)]),
        ("- # h\n  b", vec![("# h", Heading), ("b", Paragraph)]),
        ("```\nx\n```", vec![("```\nx\n```", Code)]),
        ("    x\n    y", vec![("x\n    y", Code)]),
        ("- ```\n  x\n  ```", vec![("```\n  x\n  ```", Code)]),
        ("<div>\nx\n\ny", vec![("<div>\nx", Html), ("y", Paragraph)]),
        ("| a |\n| - |\n| b |", vec![("| a |\n| - |\n| b |", Table)]),
        ("- ***", vec![("***", Rule)]),
        (
            "---\nt: 1\n---\nx",
            vec![("---\nt: 1\n---", FrontMatter), ("x", Paragraph)],
        ),
    ] {
        assert_eq!(leaves(text), want, "{text:?}");
    }
}

/// A fallback pass from a tab stop pads nothing, so three blanks before a marker still open an item.
#[test]
fn a_fallback_read_from_a_tab_stop_pads_nothing() {
    let text = "p\n   - ";
    let fallback = super::Fallback::read(text, &(2..text.len()), 2);
    assert_eq!(fallback.map(|fallback| fallback.marker), Some(3));
}
