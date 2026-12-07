//! Writing a generated note: its rows as lines, in their quotes and at their indents, and the
//! items it writes.

use super::FENCE;

/// A generated note's line, before its quote prefix.
#[derive(Debug, Clone)]
pub(super) enum Row {
    /// An item at a nesting level, its marker, its box and its text.
    Item(usize, Marker, &'static str, &'static str),
    /// An item at the depth of the last item written, its marker, its box and its text: a sibling,
    /// so lists run longer than chance makes them; and a sibling of it below for each step, with
    /// its box and its text.
    Beside(Marker, &'static [Step], &'static str, &'static str),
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
    QuotedItem(usize, Marker, &'static [&'static str]),
    /// A table held at a nesting level, `0` for none.
    Table(usize),
    /// A line in the quotes alone, at no indent.
    Top(&'static str),
    /// The quotes the lines below are in, which ends the lists open when it differs: a list across
    /// a quote boundary.
    Quotes(usize),
}

/// A row and its lead, and the siblings an item beside the last one writes below it, with that
/// lead.
fn with_siblings((row, lead): &(Row, String)) -> impl Iterator<Item = (Row, &String)> {
    let run: &[Step] = match *row {
        Row::Beside(_, run, ..) => run,
        _ => &[],
    };
    let below = run.iter().filter_map(move |&step| match *row {
        Row::Beside(marker, _, task, text) => Some(Row::Beside(marker.then(step), &[], task, text)),
        _ => None,
    });
    std::iter::once(row.clone())
        .chain(below)
        .map(move |row| (row, lead))
}

/// An item's marker as a row writes it: a bullet, or a number read against its previous sibling's.
#[derive(Debug, Clone, Copy)]
pub(super) enum Marker {
    Bullet(&'static str),
    Number(Number),
}

/// A number marker: how it follows the previous sibling's number, its own start where no number
/// is above it, its delimiter, and whether a tab follows it.
#[derive(Debug, Clone, Copy)]
pub(super) struct Number {
    pub(super) step: Step,
    pub(super) start: &'static str,
    /// `None` keeps the previous sibling's delimiter, else `.`.
    pub(super) delimiter: Option<char>,
    pub(super) tab: bool,
}

/// How a number follows the previous sibling's number, at its digit count.
#[derive(Debug, Clone, Copy)]
pub(super) enum Step {
    /// One past it.
    Next,
    /// It again: `1. 1. 1.`.
    Same,
    /// Four past it: `1. 5. 9.`.
    Jump,
    /// Its own start.
    Restart,
}

/// A written number: its value, its digit count and its delimiter.
type Numbered = (u64, usize, char);

impl Marker {
    /// The marker written after a sibling numbered `previous`, and the number it writes.
    fn write(self, previous: Option<Numbered>) -> (String, Option<Numbered>) {
        let number = match self {
            Self::Bullet(bullet) => return (bullet.to_owned(), None),
            Self::Number(number) => number,
        };
        let (value, digits) = match (number.step, previous) {
            (Step::Next, Some((value, digits, _))) => (value + 1, digits),
            (Step::Same, Some((value, digits, _))) => (value, digits),
            (Step::Jump, Some((value, digits, _))) => (value + 4, digits),
            _ => (
                number.start.parse().expect("a start is digits"),
                number.start.len(),
            ),
        };
        let delimiter = number
            .delimiter
            .or(previous.map(|(.., delimiter)| delimiter))
            .unwrap_or('.');
        let marker = format!("{value:0digits$}{delimiter}");
        let digits = marker.len() - 1;
        (marker, Some((value, digits, delimiter)))
    }

    /// The marker of a sibling below one with this marker, numbered by `step`.
    fn then(self, step: Step) -> Self {
        match self {
            Self::Number(number) => Self::Number(Number {
                step,
                delimiter: None,
                ..number
            }),
            bullet @ Self::Bullet(_) => bullet,
        }
    }

    fn tab(self) -> bool {
        matches!(self, Self::Number(Number { tab: true, .. }))
    }
}

/// The number the last item at each open depth wrote, `None` for a bullet, and the depth of the
/// last item written.
#[derive(Default)]
struct Numbers {
    open: Vec<Option<Numbered>>,
    last: usize,
}

impl Numbers {
    /// The head of an item at `depth`, at column `at`, with `marker` after the last item written
    /// there: its marker, the blank past it, a tab where `tab`, and its content column.
    fn head(
        &mut self,
        marker: Marker,
        (depth, at): (usize, usize),
        tab: bool,
    ) -> (String, &'static str, usize) {
        let (written, number) = marker.write(self.open.get(depth).copied().flatten());
        self.open.truncate(depth);
        self.open.push(number);
        self.last = depth;
        let end = at + written.len();
        // A tab runs to the next stop, past the quote prefix none of these notes has.
        let (gap, content) = if tab {
            ("\t", end / 4 * 4 + 4)
        } else {
            (" ", end + 1)
        };
        (written, gap, content)
    }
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
    let mut numbers = Numbers::default();
    for (row, lead) in rows.iter().flat_map(with_siblings) {
        let quote = lead.repeat(quotes);
        let blank = quote.trim_end();
        let indent = |column: usize| indent(column, quotes);
        // An empty item ends at a blank line (`CommonMark` 5.2).
        if after_empty && matches!(row, Row::Blank) {
            columns.pop();
        }
        let row = match row {
            Row::Beside(marker, _, task, text) => Row::Item(numbers.last, marker, task, text),
            row => row,
        };
        after_empty = matches!(row, Row::Item(.., ""));
        match row {
            Row::Item(level, marker, task, text) => {
                columns.truncate(level.min(columns.len()));
                let at = columns.last().copied().unwrap_or(0);
                let empty = task.is_empty() && text.is_empty();
                depths.push(Written {
                    line: lines.len(),
                    depth: columns.len(),
                    empty,
                });
                let tab = marker.tab() && quotes == 0 && !empty;
                let (marker, gap, content) = numbers.head(marker, (columns.len(), at), tab);
                lines.push(format!("{quote}{}{marker}{gap}{task}{text}", indent(at)));
                columns.push(content);
                if text == FENCE {
                    let inner = indent(content);
                    lines.extend([format!("{quote}{inner}x"), format!("{quote}{inner}{FENCE}")]);
                }
            }
            Row::QuotedItem(level, marker, shape) => {
                columns.truncate(level.min(columns.len()));
                let at = columns.last().copied().unwrap_or(0);
                let (marker, gap, content) = numbers.head(marker, (columns.len(), at), false);
                depths.push(Written {
                    line: lines.len(),
                    depth: columns.len(),
                    empty: false,
                });
                columns.push(content);
                let heads = std::iter::once(format!("{quote}{}{marker}{gap}", indent(at)))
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
                numbers.open.clear();
                lines.push(format!("{quote}{text}"));
            }
            Row::Quotes(depth) if depth != quotes => {
                columns.clear();
                numbers.open.clear();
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
