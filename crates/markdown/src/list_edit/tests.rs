//! A line's holder and the container prefix (list editing spec, D1, D2).

use super::Doc;
use crate::parse;

/// The holder's marker, for the line starting at `line`.
fn holder_marker(text: &str, line: usize) -> Option<usize> {
    let markdown = parse(text);
    let doc = Doc {
        text,
        markdown: &markdown,
    };
    doc.line_at(line)
        .holder()
        .map(|at| markdown.structure.items[at].marker.get())
}

#[test]
fn a_lines_holder_is_the_innermost_gutter_item_holding_it() {
    assert_eq!(holder_marker("- a\n  - b\n\n  c", 11), Some(0));
    assert_eq!(holder_marker("- a\n  - b\n    c", 10), Some(6));
    assert_eq!(holder_marker("- a\nb", 4), Some(0));
    assert_eq!(holder_marker("- a\n\nb", 5), None);
    assert_eq!(holder_marker("a\nb", 2), None);
    assert_eq!(
        holder_marker("- > - a\n  b", 8),
        Some(0),
        "the inner item is in no gutter"
    );
}

/// An item inside an inner quote counts its content past its line's leading quote part, which holds
/// no `>` here: its inner `>` is not where its own items count from (D10, the narrowing).
#[test]
fn a_content_indent_counts_past_the_leading_quote_part_only() {
    let text = "- a\n  > - b";
    let markdown = parse(text);
    let doc = Doc {
        text,
        markdown: &markdown,
    };
    assert_eq!(doc.content_indent(1) - doc.content_indent(0), 4);
}

/// `line` is the start of the line whose quotes the new line takes; the item opening on it or its
/// holder gives the content indent.
#[test]
fn the_container_prefix_holds_the_new_line_in_its_quotes_and_items() {
    for (text, line, want) in [
        ("a", 0, ""),
        ("- a", 0, "  "),
        ("> a", 0, "> "),
        ("> > a", 0, "> > "),
        ("> - a", 0, ">   "),
        ("  > a", 0, "  > "),
        (">a", 0, "> "),
        (">\t- a", 0, ">     "),
        ("- a\n\tb", 4, "  "),
        ("> > a\nb", 6, "> > "),
        ("> a\n> > b\nc", 10, "> > "),
        ("> a\n\n> b", 5, "> "),
        ("   > - a\n>   b", 9, ">   "),
        ("> q\n\t> a", 4, "\t>"),
    ] {
        let markdown = parse(text);
        let doc = Doc {
            text,
            markdown: &markdown,
        };
        let line = doc.line_at(line);
        let indent = line.item().or_else(|| line.holder());
        assert_eq!(
            line.container_prefix(indent.map(|at| doc.content_indent(at)))
                .into_string(),
            want,
            "{text:?} at {line:?}",
            line = line.range
        );
    }
}

#[test]
#[should_panic(expected = "lies off its line")]
fn a_lines_indent_of_a_byte_off_it_panics() {
    let text = "- a\n  b";
    let markdown = parse(text);
    let doc = Doc {
        text,
        markdown: &markdown,
    };
    let _ = doc.line_at(0).indent(6);
}
