//! Generated notes: lists of bullets, numbers up to three digits, tasks, quotes, tabs in the
//! indent, held lines, lazy lines, code blocks and quotes in items, nesting up to four; with items
//! whose text opens a quote; with the block forms, texts that open a block of their own or change
//! the block above, and multi-byte text; and with the varied forms, texts led by an escape and
//! quote prefixes other than `> `.

use proptest::prelude::*;

use super::oracle::oracle;
use crate::spans::{line_end, line_start};

/// A generated note's line, before its quote prefix.
#[derive(Debug, Clone)]
enum Row {
    /// An item at a nesting level, its marker, its box and its text.
    Item(usize, &'static str, &'static str, &'static str),
    /// A line held at a nesting level, past its item's content column.
    Held(usize, &'static str),
    /// A lazy line: no indent, no quote prefix.
    Lazy(&'static str),
    Blank,
    /// A fenced code block held at a nesting level.
    Code(usize),
    /// A quote held at a nesting level, its lines past the held column as one of `QUOTED` writes.
    Quoted(usize, &'static [&'static str]),
    /// An item at a nesting level, its marker, and its text a quote as one of `QUOTED` writes: the
    /// first line on the marker line, the others past its content column.
    QuotedItem(usize, &'static str, &'static [&'static str]),
    /// A table held at a nesting level, `0` for none.
    Table(usize),
    /// A line in the quotes alone, at no indent.
    Top(&'static str),
    /// The quotes the lines below are in, which ends the lists open when it differs: a list across
    /// a quote boundary.
    Quotes(usize),
}

/// Every marker the notes use.
const MARKERS: [&str; 8] = ["-", "*", "1.", "9.", "10.", "99.", "1)", "123)"];

/// An item text that opens a fenced code block, closed at the item's content column.
const FENCE: &str = "```";

/// The texts that open a block of their own, or under a text line change it (`===` and `---` are
/// setext underlines there), and multi-byte text; with `Row::Table` and `BOXED_MARKER`, the block
/// forms.
const BLOCKS: [&str; 10] = [
    "# h", "> q", FENCE, "***", "<div>", "[a]: /u", "===", "---", "<span>x", "ça é",
];

/// An item text, always after a box, that opens a list once the box is gone.
const BOXED_MARKER: &str = "- b";

/// The block forms a moved line can land in or end: an HTML block, a closed and an open fence, and
/// indented code; with `Row::Table`, tables.
const CODE_BLOCKS: [&str; 4] = ["<div>", FENCE, "~~~", "    x"];

/// The lines of a quote held in an item: plain with its middle line empty, a tab or no blank past
/// the `>`, nested, a line showing fewer `>`s or none, and items inside it.
const QUOTED: [&[&str]; 7] = [
    &["> q", ">", "> r"],
    &[">\tq", ">", ">\tr"],
    &[">q", ">r"],
    &["> > q", "> >", "> > r"],
    &["> > q", "> z"],
    &["> q", "r"],
    &["> - b", ">   c", "> - d"],
];

/// Texts whose first byte is an escape's backslash, which pulldown-cmark's text event leaves out.
const ESCAPED: [&str; 2] = ["\\*d", "\\[x]"];

/// What a note writes past plain items.
#[derive(Clone, Copy)]
struct Forms {
    /// The texts item texts, held lines and lines at no indent add; when any, tables too.
    blocks: &'static [&'static str],
    /// Texts led by an escape and quote prefixes other than `> `.
    varied: bool,
    /// Items whose text opens a quote.
    quoted_items: bool,
}

fn row(markers: &[&'static str], forms: Forms) -> impl Strategy<Value = Row> {
    let Forms { blocks, varied, .. } = forms;
    let mut texts = vec!["a", "b c", ""];
    if varied {
        texts.extend(ESCAPED);
    }
    let mut lines = texts.clone();
    texts.extend(blocks);
    lines.extend(blocks);
    if !blocks.is_empty() {
        texts.push(BOXED_MARKER);
    }
    let text = prop::sample::select(texts);
    let marker = prop::sample::select(markers.to_vec());
    let task = prop::sample::select(vec!["", "", "[ ] ", "[x] "]);
    let weight = u32::from(!blocks.is_empty());
    let quote = prop::sample::select(QUOTED.to_vec());
    prop_oneof![
        u32::from(forms.quoted_items) => (0..4usize, marker.clone(), quote.clone())
            .prop_map(|(level, marker, lines)| Row::QuotedItem(level, marker, lines)),
        4 => (0..4usize, marker, task, text).prop_map(|(level, marker, task, text)| {
            let task = if text == BOXED_MARKER && task.is_empty() { "[ ] " } else { task };
            Row::Item(level, marker, task, text)
        }),
        2 => (1..4usize, prop::sample::select(lines.clone()))
            .prop_map(|(level, text)| Row::Held(level, text)),
        1 => prop::sample::select(vec!["z", "y x"]).prop_map(Row::Lazy),
        1 => Just(Row::Blank),
        1 => (1..4usize).prop_map(Row::Code),
        1 => (1..4usize, quote).prop_map(|(level, lines)| Row::Quoted(level, lines)),
        weight => (0..4usize).prop_map(Row::Table),
        weight => prop::sample::select(lines).prop_map(Row::Top),
        1 => (0..3usize).prop_map(Row::Quotes),
    ]
}

/// One quote level's prefix: `> `; with the varied forms mostly, else zero to three spaces or a tab
/// within them before the `>`, which a continued quote's line alone reads as one, and a space, none
/// or a tab after it.
fn lead(varied: bool) -> BoxedStrategy<String> {
    let plain = Just("> ".to_owned());
    if !varied {
        return plain.boxed();
    }
    let before = prop::sample::select(vec!["", " ", "  ", "   ", "\t", " \t", "  \t"]);
    let after = prop::sample::select(vec![" ", "", "\t"]);
    prop_oneof![
        2 => plain,
        1 => (before, after).prop_map(|(before, after)| format!("{before}>{after}")),
    ]
    .boxed()
}

/// An item as a note writes it.
struct Written {
    /// Its line's index.
    line: usize,
    depth: usize,
    /// Whether nothing follows its marker.
    empty: bool,
}

/// The note `rows` write in `quotes` quotes until a `Row::Quotes`, each row's quote levels by its
/// lead, a tab for each indent's first four columns when `tabs`, and each item as written; each
/// item's level is cut to one past the levels open.
fn note(rows: &[(Row, String)], mut quotes: usize, tabs: bool) -> (String, Vec<Written>) {
    // Each open level's content column, past the quote prefix.
    let mut columns: Vec<usize> = Vec::new();
    let indent = |column: usize, quotes: usize| {
        if tabs && quotes == 0 && column >= 4 {
            format!("\t{:1$}", "", column - 4)
        } else {
            " ".repeat(column)
        }
    };
    let (mut lines, mut depths) = (Vec::new(), Vec::new());
    let mut after_empty = false;
    for (row, lead) in rows {
        let quote = lead.repeat(quotes);
        let blank = quote.trim_end();
        let indent = |column: usize| indent(column, quotes);
        // An empty item ends at a blank line (`CommonMark` 5.2).
        if after_empty && matches!(row, Row::Blank) {
            columns.pop();
        }
        after_empty = matches!(row, Row::Item(.., ""));
        match *row {
            Row::Item(level, marker, task, text) => {
                columns.truncate(level.min(columns.len()));
                let at = columns.last().copied().unwrap_or(0);
                depths.push(Written {
                    line: lines.len(),
                    depth: columns.len(),
                    empty: task.is_empty() && text.is_empty(),
                });
                lines.push(format!("{quote}{}{marker} {task}{text}", indent(at)));
                columns.push(at + marker.len() + 1);
                if text == FENCE {
                    let inner = indent(at + marker.len() + 1);
                    lines.extend([format!("{quote}{inner}x"), format!("{quote}{inner}{FENCE}")]);
                }
            }
            Row::QuotedItem(level, marker, shape) => {
                columns.truncate(level.min(columns.len()));
                let at = columns.last().copied().unwrap_or(0);
                let content = at + marker.len() + 1;
                depths.push(Written {
                    line: lines.len(),
                    depth: columns.len(),
                    empty: false,
                });
                columns.push(content);
                let heads = std::iter::once(format!("{quote}{}{marker} ", indent(at)))
                    .chain(std::iter::repeat(format!("{quote}{}", indent(content))));
                push_quoted(&mut lines, &mut depths, columns.len(), heads.zip(shape));
            }
            Row::Held(level, text) if !columns.is_empty() && !text.is_empty() => {
                columns.truncate(level.min(columns.len()));
                let at = indent(columns[columns.len() - 1]);
                lines.push(format!("{quote}{at}{text}"));
                if text == FENCE {
                    lines.extend([format!("{quote}{at}x"), format!("{quote}{at}{FENCE}")]);
                }
            }
            Row::Lazy(text) => lines.push(text.to_owned()),
            Row::Table(level) => {
                columns.truncate(level.min(columns.len()));
                let at = indent(columns.last().copied().unwrap_or(0));
                lines.extend([format!("{quote}{at}| a |"), format!("{quote}{at}| - |")]);
            }
            Row::Top(text) if !text.is_empty() => {
                columns.clear();
                lines.push(format!("{quote}{text}"));
            }
            Row::Quotes(depth) if depth != quotes => {
                columns.clear();
                quotes = depth;
            }
            Row::Quotes(_) => {}
            Row::Quoted(level, shape) if !columns.is_empty() => {
                columns.truncate(level.min(columns.len()));
                let head = format!("{quote}{}", indent(columns[columns.len() - 1]));
                let heads = std::iter::repeat(head);
                push_quoted(&mut lines, &mut depths, columns.len(), heads.zip(shape));
            }
            Row::Code(level) if !columns.is_empty() => {
                columns.truncate(level.min(columns.len()));
                let at = indent(columns[columns.len() - 1]);
                lines.extend([
                    format!("{quote}{at}```"),
                    format!("{quote}{at}x"),
                    format!("{quote}{at}```"),
                ]);
            }
            _ => lines.push(blank.to_owned()),
        }
    }
    (lines.join("\n"), depths)
}

/// Writes a quote's lines, each after its head, and an item at `depth` for each line that opens one
/// inside the quote.
fn push_quoted<'a>(
    lines: &mut Vec<String>,
    depths: &mut Vec<Written>,
    depth: usize,
    quoted: impl Iterator<Item = (String, &'a &'static str)>,
) {
    for (head, line) in quoted {
        if line.starts_with("> - ") {
            depths.push(Written {
                line: lines.len(),
                depth,
                empty: false,
            });
        }
        lines.push(format!("{head}{line}"));
    }
}

/// Which generated notes a strategy keeps, by how their items read.
#[derive(Clone, Copy)]
enum Reading {
    /// Every item opens at its written depth.
    AsWritten,
    /// As written, but an empty item may open no item: a fallback item (D8).
    Fallbacks,
    /// Any note.
    Any,
}

impl Reading {
    /// Whether `text`, written as `written`, reads as `self` keeps.
    fn keeps(self, text: &str, written: &[Written]) -> bool {
        let starts: Vec<usize> = std::iter::once(0)
            .chain(text.match_indices('\n').map(|(at, _)| at + 1))
            .collect();
        let read: Vec<(usize, usize)> = oracle(text)
            .0
            .iter()
            .map(|item| (line_start(text, item.marker), item.depth))
            .collect();
        let opens = |item: &&Written| read.iter().any(|&(line, _)| line == starts[item.line]);
        let want = |fallbacks: bool| -> Vec<(usize, usize)> {
            written
                .iter()
                .filter(|item| !(fallbacks && item.empty) || opens(item))
                .map(|item| (starts[item.line], item.depth))
                .collect()
        };
        match self {
            Self::AsWritten => read == want(false),
            Self::Fallbacks => read == want(true),
            Self::Any => true,
        }
    }
}

/// A note that parses as it was written, and a caret in it: on a chosen line, at its end or at a
/// chosen byte. A marker that cannot interrupt a paragraph, or a sibling indented under an empty
/// item, reads as other than written; such a note is rejected.
pub(super) fn case() -> impl Strategy<Value = (String, usize)> {
    case_of(&MARKERS, PLAIN, Reading::AsWritten)
}

/// A note as `case` makes them, with bullet lists alone.
pub(super) fn bullet_case() -> impl Strategy<Value = (String, usize)> {
    case_of(&MARKERS[..2], PLAIN, Reading::AsWritten)
}

/// A note as `case` makes them, with items whose text opens a quote, where an empty marker under a
/// paragraph may read as no item: a fallback item (D8).
pub(super) fn fallback_case() -> impl Strategy<Value = (String, usize)> {
    let forms = Forms {
        quoted_items: true,
        ..PLAIN
    };
    case_of(&MARKERS, forms, Reading::Fallbacks)
}

/// A note as `fallback_case` makes them, with HTML blocks, fences, indented code and tables.
pub(super) fn fallback_case_with_code() -> impl Strategy<Value = (String, usize)> {
    let forms = Forms {
        blocks: &CODE_BLOCKS,
        quoted_items: true,
        ..PLAIN
    };
    case_of(&MARKERS, forms, Reading::Fallbacks)
}

/// A note as `case` makes them, with the varied forms, where an empty marker under a paragraph may
/// read as no item.
pub(super) fn varied_fallback_case() -> impl Strategy<Value = (String, usize)> {
    let forms = Forms {
        varied: true,
        ..PLAIN
    };
    case_of(&MARKERS, forms, Reading::Fallbacks)
}

/// A note as `case` makes them, with the block forms: in item texts, held lines, lines at no indent
/// and tables; kept however it reads.
pub(super) fn case_with_blocks() -> impl Strategy<Value = (String, usize)> {
    let forms = Forms {
        blocks: &BLOCKS,
        ..PLAIN
    };
    case_of(&MARKERS, forms, Reading::Any)
}

/// A note as `case_with_blocks` makes them, with the varied forms.
pub(super) fn varied_case_with_blocks() -> impl Strategy<Value = (String, usize)> {
    let forms = Forms {
        blocks: &BLOCKS,
        varied: true,
        ..PLAIN
    };
    case_of(&MARKERS, forms, Reading::Any)
}

/// Plain items alone.
const PLAIN: Forms = Forms {
    blocks: &[],
    varied: false,
    quoted_items: false,
};

/// Notes of `markers` with `forms`, kept as `reading` says.
fn case_of(
    markers: &[&'static str],
    forms: Forms,
    reading: Reading,
) -> impl Strategy<Value = (String, usize)> {
    (
        prop::collection::vec((row(markers, forms), lead(forms.varied)), 1..8),
        0..3usize,
        any::<bool>(),
        any::<prop::sample::Index>(),
        any::<prop::sample::Index>(),
        any::<bool>(),
    )
        .prop_filter_map(
            "parses as written",
            move |(rows, quotes, tabs, line, byte, at_end)| {
                let (text, written) = note(&rows, quotes, tabs);
                if !reading.keeps(&text, &written) {
                    return None;
                }
                let starts: Vec<usize> = std::iter::once(0)
                    .chain(text.match_indices('\n').map(|(at, _)| at + 1))
                    .collect();
                let start = starts[line.index(starts.len())];
                let end = line_end(&text, start);
                let mut caret = if at_end {
                    end
                } else {
                    start + byte.index(end - start + 1)
                };
                while !text.is_char_boundary(caret) {
                    caret -= 1;
                }
                Some((text, caret))
            },
        )
}

#[cfg(test)]
mod tests;
