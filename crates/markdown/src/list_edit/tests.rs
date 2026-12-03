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

/// `line` is the start of the line whose quotes the new line takes; `column` the holder's content
/// column.
#[test]
fn the_container_prefix_holds_the_new_line_in_its_quotes_and_items() {
    for (text, line, column, want) in [
        ("a", 0, 0, ""),
        ("- a", 0, 2, "  "),
        ("> a", 0, 0, "> "),
        ("> > a", 0, 0, "> > "),
        ("> - a", 0, 4, ">   "),
        ("  > a", 0, 0, "  > "),
        (">a", 0, 0, "> "),
        (">\t- a", 0, 6, ">     "),
        ("- a\n\tb", 4, 2, "  "),
        ("> > a\nb", 6, 0, "> > "),
        ("> a\n> > b\nc", 10, 0, "> > "),
        ("> a\n\n> b", 5, 0, "> "),
    ] {
        let markdown = parse(text);
        let doc = Doc {
            text,
            markdown: &markdown,
        };
        assert_eq!(
            doc.line_at(line).container_prefix(column),
            want,
            "{text:?} at {line}"
        );
    }
}
