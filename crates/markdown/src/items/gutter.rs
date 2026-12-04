//! Gutters: each quoted line's `>` prefix, found from the parse (markdown blocks spec, D1), then
//! the item part of a line a gutter item holds (task boxes spec, D1, D11).

use std::ops::Range;

use inkra_text::{ByteOffset, Hunk};

use super::columns::{QuoteStop, scan_quotes};
use crate::Markdown;
use crate::spans::{first_from, line_ranges, line_start, to_offsets};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gutter {
    /// From the line's start through its quote part, then its item part; empty on a lazy line.
    pub range: Range<ByteOffset>,
    /// Each `>` on the line, outermost first; fewer than `depth` on a lazy line.
    pub quotes: Vec<ByteOffset>,
    /// The leading quotes that contain the line, `>` or not; 0 on an item line outside a quote.
    pub depth: usize,
    /// The bytes past the quote part on a line a gutter item holds (D11).
    pub item: Option<ItemPart>,
    quote: QuoteStop,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemPart {
    /// Where it starts: past the quote part's last `>` and its blank, or the line's start.
    pub start: ByteOffset,
    /// Its blank slots: one per column of each gutter item holding the line whose marker stands
    /// on an earlier line (D11). Slots, not an `Indent`.
    pub indent: usize,
    /// Where `Markdown::width_keys` holds the width key of each number slot on the line, blank or
    /// marked, in slot order; empty under no ordered list (D1, D3).
    pub keys: Range<usize>,
    /// The box, when the innermost gutter item opening on the line is a task.
    pub task: Option<Task>,
    /// Whether it holds a mark: on a marker line alone, as a marker is never empty (D2).
    pub marked: bool,
}

/// What a list's number width depends on: its longest number (D3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WidthKey {
    pub digits: u8,
    /// `.` or `)`; a new delimiter starts a new list.
    pub delimiter: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Task {
    /// The three checkbox bytes.
    pub checkbox: Range<ByteOffset>,
    pub checked: bool,
}

/// What one slot of a marker line shows besides the box.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ItemMarker {
    /// A `-`, `*` or `+`, painted as `•`.
    Bullet,
    /// A number's digits and its `.` or `)`, painted as typed.
    Number(Range<ByteOffset>),
}

impl Gutter {
    /// The quote part's end, past its last `>` and the one space or tab after it.
    #[must_use]
    pub fn quote_end(&self) -> ByteOffset {
        self.item.as_ref().map_or(self.range.end, |item| item.start)
    }

    /// Where the scan of its `>`s stopped.
    pub(crate) fn quote(&self) -> QuoteStop {
        self.quote
    }
}

impl ItemPart {
    /// A marker line's marks in slot order, before the box; `part` is the item part's text, from
    /// `start` to its gutter's end. They are its runs of non-blanks before the checkbox, a number's
    /// starting with a digit, but a task's own bullet, whose slot the box takes (D10).
    pub fn marks<'p>(&self, part: &'p str) -> impl Iterator<Item = ItemMarker> + 'p {
        let start = self.start;
        let head = self
            .task
            .as_ref()
            .map_or(part, |task| &part[..task.checkbox.start - start]);
        let boxed = self.task.is_some();
        let mut runs = head
            .split([' ', '\t'])
            .scan(0, |at, run| {
                let from = *at;
                *at += run.len() + 1;
                Some((from, run))
            })
            .filter(|(_, run)| !run.is_empty())
            .peekable();
        std::iter::from_fn(move || {
            loop {
                let (at, run) = runs.next()?;
                if run.starts_with(|c: char| c.is_ascii_digit()) {
                    let at = start + at;
                    return Some(ItemMarker::Number(at..at + run.len()));
                }
                if !boxed || runs.peek().is_some() {
                    return Some(ItemMarker::Bullet);
                }
            }
        })
    }
}

impl Markdown {
    /// The task whose gutter starts at the line start `line_start` (D1).
    #[must_use]
    pub fn task_at(&self, line_start: ByteOffset) -> Option<&Task> {
        self.gutter_on(line_start)?.item.as_ref()?.task.as_ref()
    }

    /// The gutter of the line starting at `line_start`.
    pub(crate) fn gutter_on(&self, line_start: ByteOffset) -> Option<&Gutter> {
        first_from(&self.gutters, line_start, |gutter| gutter.range.start)
            .filter(|gutter| gutter.range.start == line_start)
    }
}

impl Task {
    /// Ticks or clears it by its middle byte alone, so `[X]` clears as `[x]` does (D5).
    #[must_use]
    pub fn flip(&self) -> Hunk {
        let middle = self.checkbox.start + 1;
        Hunk {
            range: middle..middle + 1,
            text: if self.checked { " " } else { "x" }.to_owned(),
        }
    }
}

/// One gutter per line inside a leading quote; `quotes` holds their ranges, without a trailing
/// `\n`, in start order.
pub(crate) fn quote_gutters(text: &str, quotes: &[Range<usize>]) -> Vec<Gutter> {
    let mut gutters = Vec::new();
    // The end of each quote open on this line.
    let mut open: Vec<usize> = Vec::new();
    let mut rest = quotes;
    let Some(first) = rest.first() else {
        return gutters;
    };
    let first = line_start(text, first.start);
    for Range { start, end } in line_ranges(text, first) {
        let entering = rest.iter().take_while(|quote| quote.start <= end).count();
        if open.is_empty() && entering == 0 {
            if rest.is_empty() {
                break;
            }
            continue;
        }
        open.extend(rest[..entering].iter().map(|quote| quote.end));
        rest = &rest[entering..];
        gutters.push(gutter(text, start..end, open.len()));
        open.retain(|&quote_end| end < quote_end);
    }
    gutters
}

pub(crate) fn gutter_at(start: usize, depth: usize) -> Gutter {
    Gutter {
        range: to_offsets(start..start),
        quotes: Vec::new(),
        depth,
        item: None,
        quote: QuoteStop::NONE,
    }
}

/// One `>` per open quote, outermost first.
fn gutter(text: &str, line: Range<usize>, depth: usize) -> Gutter {
    let mut gutter = gutter_at(line.start, depth);
    let (end, quote) = scan_quotes(&text.as_bytes()[line.clone()], depth, |at| {
        gutter.quotes.push(ByteOffset::new(line.start + at));
    });
    gutter.range.end = ByteOffset::new(line.start + end);
    gutter.quote = quote;
    gutter
}
