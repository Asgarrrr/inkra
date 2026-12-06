//! Writing a generated note: its rows as lines, in their quotes and at their indents, and the
//! items it writes.

use super::FENCE;

/// A generated note's line, before its quote prefix.
#[derive(Debug, Clone)]
pub(super) enum Row {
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

/// An item as a note writes it.
pub(super) struct Written {
    /// Its line's index.
    pub(super) line: usize,
    pub(super) depth: usize,
    /// Whether nothing follows its marker.
    pub(super) empty: bool,
}

/// The note `rows` write in `quotes` quotes until a `Row::Quotes`, each row's quote levels by its
/// lead, a tab for each indent's first four columns when `tabs`, and each item as written; each
/// item's level is cut to one past the levels open.
pub(super) fn note(
    rows: &[(Row, String)],
    mut quotes: usize,
    tabs: bool,
) -> (String, Vec<Written>) {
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
