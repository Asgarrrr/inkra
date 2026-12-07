//! Generated notes: lists of bullets and numbers, tasks, quotes, tabs in the indent, held lines,
//! lazy lines, code blocks and quotes in items, nesting up to four; with items
//! whose text opens a quote; with the block forms, texts that open a block of their own or change
//! the block above, and multi-byte text; and with the varied forms, texts led by an escape and
//! quote prefixes other than `> `.

use proptest::prelude::*;

use super::oracle::oracle;
use crate::spans::{line_end, line_start};
use write::{Marker, Number, Row, Step, Written, note};

mod write;

/// The numbers an ordered item starts at where it follows no number, or restarts: past `1`,
/// across a width change, and `0`; with the deferred forms the generators write, more.
const STARTS: [&str; 11] = ["1", "1", "1", "3", "8", "9", "10", "98", "99", "123", "0"];

/// A marker form the generators write only from the step of the list-editing lane that makes the
/// suites green on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Deferred {
    /// Zero-padded numbers: `01.`, `08.`.
    Padded,
    /// The last two nine-digit numbers.
    NineDigits,
    /// A tab right after the marker.
    TabAfter,
}

/// The deferred forms the generators write: step 3 adds `Padded`, step 4 `NineDigits`; `TabAfter`
/// is another lane's.
pub(super) const WRITTEN: &[Deferred] = &[];

impl Deferred {
    /// The starts this form adds, and the chance it adds of a tab after a number marker.
    fn adds(self) -> (&'static [&'static str], f64) {
        match self {
            Self::Padded => (&["01", "08"], 0.0),
            Self::NineDigits => (&["999999998", "999999999"], 0.0),
            Self::TabAfter => (&[], 0.1),
        }
    }
}

/// A marker: a bullet, or with `ordered` mostly a number, which follows its previous sibling's
/// in sequence, by hand (`1. 1. 1.`, `1. 5. 9.`) or from its own start.
fn marker(ordered: bool) -> BoxedStrategy<Marker> {
    let bullet = prop::sample::select(vec!["-", "*"]).prop_map(Marker::Bullet);
    if !ordered {
        return bullet.boxed();
    }
    let step = prop_oneof![
        4 => Just(Step::Next),
        1 => Just(Step::Same),
        1 => Just(Step::Jump),
        2 => Just(Step::Restart),
    ];
    let delimiter = prop_oneof![4 => Just(None), 1 => Just(Some('.')), 1 => Just(Some(')'))];
    let adds = WRITTEN.iter().map(|form| form.adds());
    let starts = STARTS
        .iter()
        .chain(adds.clone().flat_map(|(starts, _)| starts));
    let tab = prop::bool::weighted(adds.map(|(_, tab)| tab).sum());
    let number = (
        step,
        prop::sample::select(starts.copied().collect::<Vec<_>>()),
        delimiter,
        tab,
    )
        .prop_map(|(step, start, delimiter, tab)| {
            Marker::Number(Number {
                step,
                start,
                delimiter,
                tab,
            })
        });
    prop_oneof![1 => bullet, 3 => number].boxed()
}

/// The steps of the siblings an item beside the last one writes below it: none, a run, a gap
/// mid-run (`1. 2. 5. 6.`), and hand-numbered lists (`1. 1. 1.`, `1. 5. 9.`).
const RUNS: [&[Step]; 6] = [
    &[],
    &[],
    &[Step::Next],
    &[Step::Next, Step::Jump, Step::Next],
    &[Step::Same, Step::Same],
    &[Step::Jump, Step::Jump],
];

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

fn row(ordered: bool, forms: Forms) -> impl Strategy<Value = Row> {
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
    let marker = marker(ordered);
    let task = prop::sample::select(vec!["", "", "[ ] ", "[x] "]);
    let weight = u32::from(!blocks.is_empty());
    let quote = prop::sample::select(QUOTED.to_vec());
    prop_oneof![
        u32::from(forms.quoted_items) => (0..4usize, marker.clone(), quote.clone())
            .prop_map(|(level, marker, lines)| Row::QuotedItem(level, marker, lines)),
        // `None` writes the item beside the last one, with its siblings below.
        7 => (
            prop_oneof![4 => (0..4usize).prop_map(Some), 3 => Just(None)],
            prop::sample::select(RUNS.to_vec()),
            marker,
            task,
            text,
        )
            .prop_map(|(level, run, marker, task, text)| {
                let task = boxed(task, text);
                level.map_or(Row::Beside(marker, run, task, text), |level| {
                    Row::Item(level, marker, task, text)
                })
            }),
        2 => (1..4usize, prop::sample::select(lines.clone()))
            .prop_map(|(level, text)| Row::Held(level, text)),
        1 => prop::sample::select(vec!["z", "y x"]).prop_map(Row::Lazy),
        1 => Just(Row::Blank),
        1 => (1..4usize).prop_map(Row::Code),
        1 => (1..4usize, quote).prop_map(|(level, lines)| Row::Quoted(level, lines)),
        weight => (0..4usize).prop_map(Row::Table),
        1 => prop::sample::select(lines).prop_map(Row::Top),
        1 => (0..3usize).prop_map(Row::Quotes),
    ]
}

/// An item's box: `task`, but always one before `BOXED_MARKER`.
fn boxed(task: &'static str, text: &'static str) -> &'static str {
    if text == BOXED_MARKER && task.is_empty() {
        "[ ] "
    } else {
        task
    }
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
    case_of(true, PLAIN, Reading::AsWritten)
}

/// A note as `case` makes them, with bullet lists alone.
pub(super) fn bullet_case() -> impl Strategy<Value = (String, usize)> {
    case_of(false, PLAIN, Reading::AsWritten)
}

/// A note as `case` makes them, with items whose text opens a quote, where an empty marker under a
/// paragraph may read as no item: a fallback item (D8).
pub(super) fn fallback_case() -> impl Strategy<Value = (String, usize)> {
    let forms = Forms {
        quoted_items: true,
        ..PLAIN
    };
    case_of(true, forms, Reading::Fallbacks)
}

/// A note as `fallback_case` makes them, with HTML blocks, fences, indented code and tables.
pub(super) fn fallback_case_with_code() -> impl Strategy<Value = (String, usize)> {
    let forms = Forms {
        blocks: &CODE_BLOCKS,
        quoted_items: true,
        ..PLAIN
    };
    case_of(true, forms, Reading::Fallbacks)
}

/// A note as `case` makes them, with the varied forms, where an empty marker under a paragraph may
/// read as no item.
pub(super) fn varied_fallback_case() -> impl Strategy<Value = (String, usize)> {
    let forms = Forms {
        varied: true,
        ..PLAIN
    };
    case_of(true, forms, Reading::Fallbacks)
}

/// A note as `case` makes them, with the block forms: in item texts, held lines, lines at no indent
/// and tables; kept however it reads.
pub(super) fn case_with_blocks() -> impl Strategy<Value = (String, usize)> {
    let forms = Forms {
        blocks: &BLOCKS,
        ..PLAIN
    };
    case_of(true, forms, Reading::Any)
}

/// A note as `case_with_blocks` makes them, with the varied forms.
pub(super) fn varied_case_with_blocks() -> impl Strategy<Value = (String, usize)> {
    let forms = Forms {
        blocks: &BLOCKS,
        varied: true,
        ..PLAIN
    };
    case_of(true, forms, Reading::Any)
}

/// Plain items alone.
const PLAIN: Forms = Forms {
    blocks: &[],
    varied: false,
    quoted_items: false,
};

/// Notes of bullets, and numbers when `ordered`, with `forms`, kept as `reading` says.
fn case_of(
    ordered: bool,
    forms: Forms,
    reading: Reading,
) -> impl Strategy<Value = (String, usize)> {
    (
        prop::collection::vec((row(ordered, forms), lead(forms.varied)), 1..8),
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
