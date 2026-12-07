//! Numbered notes: a first item, then runs of ordered siblings, children, held lines, and what
//! ends a list beside another: a paragraph, a block, a bullet, a held heading.

use proptest::prelude::*;

use super::write::{Marker, Number, Row, Step};
use super::{Forms, lead};

/// The numbers an ordered item starts at where it follows no number, or restarts: past `1`, one
/// below a width change, and `0`; with the deferred forms the generators write, more.
const STARTS: [&str; 9] = ["1", "1", "1", "1", "3", "9", "99", "99", "0"];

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

/// The deferred forms the generators write: `Padded` from step 3; step 4 adds `NineDigits`;
/// `TabAfter` is another lane's.
pub(super) const WRITTEN: &[Deferred] = &[Deferred::Padded];

impl Deferred {
    /// The starts this form adds, and the chance it adds of a tab after a number marker.
    fn adds(self) -> (&'static [&'static str], f64) {
        match self {
            // `01` twice is a weight: once leaves the varied generator under the census floor.
            Self::Padded => (&["01", "01", "08"], 0.0),
            Self::NineDigits => (&["999999998", "999999999"], 0.0),
            Self::TabAfter => (&[], 0.1),
        }
    }
}

/// A number marker, which follows its previous sibling's in sequence, by hand (`1. 1. 1.`,
/// `1. 5. 9.`) or from its own start.
fn number() -> BoxedStrategy<Marker> {
    let step = prop_oneof![
        4 => Just(Step::Next),
        1 => Just(Step::Same),
        1 => Just(Step::Jump),
        2 => Just(Step::Restart),
    ];
    let delimiter = prop_oneof![6 => Just(None), 1 => Just(Some('.')), 1 => Just(Some(')'))];
    let adds = WRITTEN.iter().map(|form| form.adds());
    let starts = STARTS
        .iter()
        .chain(adds.clone().flat_map(|(starts, _)| starts));
    let tab = prop::bool::weighted(adds.map(|(_, tab)| tab).sum());
    (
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
        })
        .boxed()
}

fn bullet() -> impl Strategy<Value = Marker> + Clone {
    prop::sample::select(vec!["-", "*"]).prop_map(Marker::Bullet)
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

/// The texts of a numbered note's items, held lines and paragraphs: plain, so the other forms keep
/// the rates the old notes give them.
const TEXTS: [&str; 2] = ["a", "b c"];

fn text() -> impl Strategy<Value = &'static str> + Clone {
    prop::sample::select(TEXTS.to_vec())
}

/// The sibling right below the last item, one past it.
const NEXT: Marker = Marker::Number(Number {
    step: Step::Next,
    start: "1",
    delimiter: None,
    tab: false,
});

/// What a numbered note writes after its first item, as rows: a run beside the last item, or
/// one form and an item at no indent past it, which the form holds apart from the item above.
fn chunk(forms: Forms) -> impl Strategy<Value = Vec<Row>> {
    let blocks = !forms.blocks.is_empty();
    let headings = forms.blocks.contains(&"# h");
    let held = prop_oneof![
        (1..4usize, text()).prop_map(|(level, text)| Row::Held(level, text)),
        prop::sample::select(vec!["z", "y x"]).prop_map(Row::Lazy),
        (1..4usize).prop_map(Row::Code),
    ];
    let below = |rows: Vec<Row>, marker: Marker, text: &'static str| {
        rows.into_iter()
            .chain([Row::Item(0, marker, "", text)])
            .collect::<Vec<_>>()
    };
    let paragraph = |text| vec![Row::Blank, Row::Top(text), Row::Blank];
    let table = vec![Row::Blank, Row::Table(0), Row::Blank];
    prop_oneof![
        RUN => (number(), prop::sample::select(RUNS.to_vec()), text())
            .prop_map(|(marker, run, text)| vec![Row::Beside(marker, run, "", text)]),
        CHILD => (prop_oneof![number(), bullet()], text()).prop_map(move |(marker, text)| {
            below(vec![Row::Item(1, marker, "", text)], NEXT, text)
        }),
        HELD => (held, text()).prop_map(move |(row, text)| below(vec![row], NEXT, text)),
        // A heading held between two marker lines.
        u32::from(headings) * HEADING => text()
            .prop_map(move |text| below(vec![Row::Held(1, "# h")], NEXT, text)),
        SPLIT => (text(), number())
            .prop_map(move |(text, marker)| below(paragraph(text), marker, text)),
        u32::from(blocks) * SPLIT => (number(), text())
            .prop_map(move |(marker, text)| below(table.clone(), marker, text)),
        SPLIT => (bullet(), number(), text()).prop_map(move |(bullet, marker, text)| {
            below(vec![Row::Item(0, bullet, "", text)], marker, text)
        }),
        // The child forms come last, so where they weigh nothing the other arms draw as before.
        u32::from(forms.children) * CHILDREN => (
            number(),
            any::<bool>(),
            prop::sample::select(RUNS.to_vec()),
            text(),
        )
            .prop_map(move |(marker, blank, run, text)| {
                let first = Row::Item(1, marker, "", text);
                let gap = blank.then_some(Row::Blank);
                let rest = Row::Beside(NEXT, run, "", text);
                below([first].into_iter().chain(gap).chain([rest]).collect(), NEXT, text)
            }),
        u32::from(forms.children) * KINDS => (number(), bullet(), any::<bool>(), text())
            .prop_map(move |(number, bullet, numbered_first, text)| {
                let (first, second) = if numbered_first { (number, bullet) } else { (bullet, number) };
                below(vec![Row::Item(1, first, "", text), Row::Item(1, second, "", text)], NEXT, text)
            }),
        u32::from(forms.children) * NESTED => (
            prop_oneof![number(), bullet()],
            any::<bool>(),
            number(),
            text(),
        )
            .prop_map(move |(child, blank, grandchild, text)| {
                let gap = blank.then_some(Row::Blank);
                let below_child = [Row::Item(2, grandchild, "", text), Row::Item(1, NEXT, "", text)];
                let rows = [Row::Item(1, child, "", text)].into_iter().chain(gap).chain(below_child);
                below(rows.collect(), NEXT, text)
            }),
    ]
}

/// The weights of a numbered note's chunks: a run; a child, a held line, a held heading; each split;
/// then the child forms: a run of children, a blank line after the first in some; two child lists of
/// different kinds; a child list two levels down, the child list below it at the child's depth.
const RUN: u32 = 5;
const CHILD: u32 = 1;
const CHILDREN: u32 = 2;
const KINDS: u32 = 1;
const NESTED: u32 = 2;
const HELD: u32 = 2;
const HEADING: u32 = 1;
const SPLIT: u32 = 1;

/// A numbered note's rows, each with its quote lead.
pub(super) fn rows(forms: Forms) -> impl Strategy<Value = Vec<(Row, String)>> {
    let first = (number(), text(), lead(forms.varied));
    let chunks = prop::collection::vec((chunk(forms), lead(forms.varied)), 2..6);
    (first, chunks).prop_map(|((marker, text, lead), chunks)| {
        std::iter::once((Row::Item(0, marker, "", text), lead))
            .chain(
                chunks
                    .into_iter()
                    .flat_map(|(rows, lead)| rows.into_iter().map(move |row| (row, lead.clone()))),
            )
            .collect()
    })
}
