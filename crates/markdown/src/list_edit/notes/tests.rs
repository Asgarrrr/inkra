//! The generated notes as written from their rows, and the forms of ordered lists they show.

use std::collections::BTreeMap;

use proptest::strategy::{BoxedStrategy, Strategy, ValueTree};
use proptest::test_runner::{Config, RngAlgorithm, TestRng, TestRunner};

use super::write::{Marker, Row, note};
use super::{Deferred, WRITTEN};
use crate::list_edit::oracle::{Read, oracle, parent, previous_sibling};
use crate::spans::{line_end, line_start};

fn written(rows: &[Row], quotes: usize) -> String {
    let rows: Vec<(Row, String)> = rows
        .iter()
        .map(|row| (row.clone(), "> ".to_owned()))
        .collect();
    note(&rows, quotes, false).0
}

/// A quote boundary at the depth the lines are in already is no boundary: the lists stay open.
#[test]
fn quotes_at_the_current_depth_end_no_list() {
    let dash = Marker::Bullet("-");
    let (a, b) = (Row::Item(0, dash, "", "a"), Row::Item(1, dash, "", "b"));
    assert_eq!(
        written(&[a.clone(), Row::Quotes(0), b.clone()], 0),
        "- a\n  - b"
    );
    assert_eq!(
        written(&[a.clone(), Row::Quotes(1), b.clone()], 1),
        "> - a\n>   - b"
    );
    assert_eq!(written(&[a, Row::Quotes(1), b], 0), "- a\n> - b");
}

/// An ordered marker's number, its digit count and its delimiter; `None` on a bullet.
fn number(text: &str, marker: usize) -> Option<(u64, usize, u8)> {
    let digits = text[marker..]
        .bytes()
        .take_while(u8::is_ascii_digit)
        .count();
    let value = text[marker..marker + digits].parse().ok()?;
    Some((value, digits, text.as_bytes()[marker + digits]))
}

/// A note as the census reads it: its items, each ordered one's number, and its lines' starts.
struct Census<'a> {
    text: &'a str,
    items: Vec<Read>,
    numbers: Vec<Option<(u64, usize, u8)>>,
    lines: Vec<usize>,
}

impl<'a> Census<'a> {
    fn new(text: &'a str) -> Self {
        let (items, _) = oracle(text);
        let numbers = items.iter().map(|item| number(text, item.marker)).collect();
        let lines = std::iter::once(0)
            .chain(text.match_indices('\n').map(|(at, _)| at + 1))
            .collect();
        Self {
            text,
            items,
            numbers,
            lines,
        }
    }

    fn value(&self, at: usize) -> Option<u64> {
        self.numbers[at].map(|(value, ..)| value)
    }

    /// The sibling right after `at` in its list.
    fn next(&self, at: usize) -> Option<usize> {
        (at + 1..self.items.len()).find(|&next| self.items[next].list == self.items[at].list)
    }

    /// The item after `at`'s block at its depth, in its quote, in no list of `at`'s parent's other
    /// than one beside it: the next item a reader sees at that level.
    fn beside(&self, at: usize) -> Option<usize> {
        let depth = self.items[at].depth;
        let next = (at + 1..self.items.len()).find(|&next| self.items[next].depth <= depth)?;
        (self.items[next].depth == depth && self.items[next].quote == self.items[at].quote)
            .then_some(next)
    }

    /// The text of the line starting at `start`, past its blanks and `>`s.
    fn rest(&self, start: usize) -> &str {
        self.text[start..line_end(self.text, start)].trim_start_matches([' ', '\t', '>'])
    }

    /// Whether an item opens on the line starting at `start`.
    fn opens(&self, start: usize) -> bool {
        self.items
            .iter()
            .any(|item| line_start(self.text, item.marker) == start)
    }

    /// Whether any item holds the line starting at `start`.
    fn held(&self, start: usize) -> bool {
        self.items
            .iter()
            .any(|item| line_start(self.text, item.marker) <= start && start < item.end)
    }

    /// The starts of the lines strictly between the marker lines of `from` and `to`.
    fn between(&self, from: usize, to: usize) -> impl Iterator<Item = usize> + '_ {
        let (from, to) = (self.items[from].marker, self.items[to].marker);
        self.lines
            .iter()
            .copied()
            .filter(move |&start| start > from && start < line_start(self.text, to))
    }

    /// The forms of ordered lists the note shows.
    fn forms(&self) -> Vec<&'static str> {
        let mut out = Vec::new();
        for at in 0..self.items.len() {
            out.extend(self.item_forms(at));
            if let Some(next) = self.next(at) {
                out.extend(self.sibling_forms(at, next));
            }
            if let Some(next) = self.beside(at).filter(|&next| self.next(at) != Some(next)) {
                out.extend(self.split_forms(at, next));
            }
        }
        out.extend(self.refused_line());
        out.sort_unstable();
        out.dedup();
        out
    }

    fn item_forms(&self, at: usize) -> Vec<&'static str> {
        let Some((value, digits, delimiter)) = self.numbers[at] else {
            return Vec::new();
        };
        let item = &self.items[at];
        let parent = parent(&self.items, at).map(|parent| self.numbers[parent].is_some());
        let mut out = vec![if delimiter == b'.' { "dot" } else { "paren" }];
        out.extend((value == 0).then_some("start 0"));
        out.extend((value == 999_999_998).then_some("999999998"));
        out.extend((value == 999_999_999).then_some("999999999"));
        out.extend((digits > 1 && self.text.as_bytes()[item.marker] == b'0').then_some("padded"));
        out.extend((parent == Some(true)).then_some("ordered in ordered"));
        out.extend((parent == Some(false)).then_some("ordered in bullet"));
        out.extend(item.quote.is_some().then_some("ordered in quote"));
        out
    }

    fn sibling_forms(&self, at: usize, next: usize) -> Vec<&'static str> {
        let (Some((a, a_digits, _)), Some((b, b_digits, _))) =
            (self.numbers[at], self.numbers[next])
        else {
            return Vec::new();
        };
        let first = previous_sibling(&self.items, at).is_none();
        let mut out = Vec::new();
        out.extend((first && a == 1 && b == 2).then_some("run from 1"));
        out.extend((first && a > 1 && b == a + 1).then_some("run past 1"));
        out.extend((a == 9 && b == 10 && (a_digits, b_digits) == (1, 2)).then_some("9 to 10"));
        out.extend((a == 99 && b == 100 && (a_digits, b_digits) == (2, 3)).then_some("99 to 100"));
        let padded = |at: usize| self.text.as_bytes()[self.items[at].marker] == b'0';
        out.extend((b == a + 1 && padded(at) && padded(next)).then_some("padded run"));
        let third = self.next(next).and_then(|third| self.value(third));
        out.extend((a == b && third == Some(b)).then_some("1. 1. 1."));
        out.extend((b > a + 1 && third.is_some_and(|c| c > b + 1)).then_some("1. 5. 9."));
        let fourth = self.next(next).and_then(|third| self.next(third));
        let gap = third.zip(fourth.and_then(|fourth| self.value(fourth)));
        out.extend(
            gap.is_some_and(|(c, d)| b == a + 1 && c > b + 1 && d == c + 1)
                .then_some("gap mid-run"),
        );
        out.extend(self.under(at, next));
        out
    }

    /// What ordered item `at` holds above its ordered sibling `next`.
    fn under(&self, at: usize, next: usize) -> Vec<&'static str> {
        let mut out = Vec::new();
        let marker = self.items[at].marker;
        let delimiter = marker + self.numbers[at].map_or(0, |(_, digits, _)| digits);
        out.extend(
            (self.text.as_bytes().get(delimiter + 1) == Some(&b'\t')).then_some("tab after marker"),
        );
        let child = (at + 1..next).any(|child| parent(&self.items, child) == Some(at));
        out.extend(child.then_some("child"));
        for start in self.between(at, next).filter(|&start| !self.opens(start)) {
            let rest = self.rest(start);
            if rest.starts_with("```") {
                out.push("code");
            } else if self.text[start..].starts_with(char::is_alphabetic) {
                out.push("lazy line");
            } else if !rest.is_empty() {
                out.push("held line");
            }
        }
        out
    }

    /// How a list at `at` ends before the item `next` at its level opens another.
    fn split_forms(&self, at: usize, next: usize) -> Vec<&'static str> {
        if self.numbers[at].is_none() || self.numbers[next].is_none() {
            return self.kind_change(at, next);
        }
        let (_, _, a) = self.numbers[at].unwrap_or_default();
        let (_, _, b) = self.numbers[next].unwrap_or_default();
        let mut out = Vec::new();
        out.extend((a != b).then_some("delimiter change"));
        let free: Vec<&str> = self
            .between(at, next)
            .filter(|&start| !self.held(start))
            .map(|start| self.rest(start))
            .collect();
        let blank = free.iter().any(|rest| rest.is_empty());
        let text = free
            .iter()
            .any(|rest| rest.starts_with(char::is_alphabetic));
        out.extend((blank && text).then_some("split by a paragraph"));
        let blocks = ["#", "```", "~~~", "***", "<div>", "|", "[a]:"];
        let block = free
            .iter()
            .any(|rest| blocks.iter().any(|open| rest.starts_with(open)));
        out.extend(block.then_some("split by a block"));
        out
    }

    /// An ordered list, a bullet beside it, then an ordered list again.
    fn kind_change(&self, at: usize, bullet: usize) -> Vec<&'static str> {
        let after = self
            .beside(bullet)
            .filter(|&after| self.next(bullet) != Some(after));
        let change = self.numbers[at].is_some()
            && self.numbers[bullet].is_none()
            && after.is_some_and(|after| self.numbers[after].is_some());
        change
            .then_some("split by a kind change")
            .into_iter()
            .collect()
    }

    /// An ordered marker line, a held heading, then an ordered marker line: `10. a\n\t# h\n\t9. a`.
    fn refused_line(&self) -> Option<&'static str> {
        let ordered = |start: usize| {
            (0..self.items.len()).any(|at| {
                line_start(self.text, self.items[at].marker) == start && self.numbers[at].is_some()
            })
        };
        self.lines
            .windows(3)
            .any(|three| {
                ordered(three[0])
                    && !self.opens(three[1])
                    && self.held(three[1])
                    && self.rest(three[1]).starts_with("# ")
                    && ordered(three[2])
            })
            .then_some("split by a refused line")
    }
}

/// Every form of ordered list the generators write, and the generators that need block forms to
/// write it.
const FORMS: [(&str, Needs); 22] = [
    ("run from 1", Needs::Nothing),
    ("run past 1", Needs::Nothing),
    ("9 to 10", Needs::Nothing),
    ("99 to 100", Needs::Nothing),
    ("dot", Needs::Nothing),
    ("paren", Needs::Nothing),
    ("delimiter change", Needs::Nothing),
    ("1. 1. 1.", Needs::Nothing),
    ("1. 5. 9.", Needs::Nothing),
    ("gap mid-run", Needs::Nothing),
    ("start 0", Needs::Nothing),
    ("ordered in ordered", Needs::Nothing),
    ("ordered in bullet", Needs::Nothing),
    ("ordered in quote", Needs::Nothing),
    ("split by a paragraph", Needs::Nothing),
    ("split by a block", Needs::Blocks),
    ("split by a kind change", Needs::Nothing),
    ("split by a refused line", Needs::Headings),
    ("held line", Needs::Nothing),
    ("lazy line", Needs::Nothing),
    ("child", Needs::Nothing),
    ("code", Needs::Nothing),
];

/// The forms of ordered list each deferred form writes.
const DEFERRED: [(&str, Deferred); 5] = [
    ("padded", Deferred::Padded),
    ("padded run", Deferred::Padded),
    ("999999998", Deferred::NineDigits),
    ("999999999", Deferred::NineDigits),
    ("tab after marker", Deferred::TabAfter),
];

/// A generator of notes with ordered markers, by name, and what it writes.
type Generator = (&'static str, BoxedStrategy<(String, usize)>, Needs);

/// What a generator must write for a form to be asked of it.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Needs {
    Nothing,
    /// Blocks at no indent.
    Blocks,
    /// Held headings, besides.
    Headings,
}

/// The notes the census draws from each generator.
const NOTES: usize = 15000;

/// The notes that must show each form asked.
const AT_LEAST: usize = 10;

/// The census: over `NOTES` notes of each generator with ordered markers, every form above and
/// every deferred form written shows in `AT_LEAST` notes, and no deferred form unwritten shows.
#[test]
fn the_generators_write_every_form_of_ordered_list() {
    let generators: [Generator; 6] = [
        ("case", super::case().boxed(), Needs::Nothing),
        ("fallback", super::fallback_case().boxed(), Needs::Nothing),
        (
            "code",
            super::fallback_case_with_code().boxed(),
            Needs::Blocks,
        ),
        (
            "varied_fallback",
            super::varied_fallback_case().boxed(),
            Needs::Nothing,
        ),
        ("blocks", super::case_with_blocks().boxed(), Needs::Headings),
        (
            "varied",
            super::varied_case_with_blocks().boxed(),
            Needs::Headings,
        ),
    ];
    let (mut rare, mut leaked) = (Vec::new(), Vec::new());
    for (name, strategy, writes) in generators {
        let mut runner = TestRunner::new_with_rng(
            Config::default(),
            TestRng::from_seed(RngAlgorithm::ChaCha, &[11; 32]),
        );
        let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
        for _ in 0..NOTES {
            let tree = strategy.new_tree(&mut runner).expect("a note");
            let (text, _) = tree.current();
            for form in Census::new(&text).forms() {
                *counts.entry(form).or_default() += 1;
            }
        }
        println!("{name}: {counts:?}");
        let count = |form: &str| counts.get(form).copied().unwrap_or(0);
        let (written, unwritten): (Vec<_>, Vec<_>) = DEFERRED
            .iter()
            .partition(|(_, deferred)| WRITTEN.contains(deferred));
        let asked = FORMS
            .iter()
            .filter(|&&(_, needs)| needs <= writes)
            .map(|&(form, _)| form)
            .chain(written.iter().map(|&&(form, _)| form));
        rare.extend(
            asked
                .filter(|&form| count(form) < AT_LEAST)
                .map(|form| format!("{name}: {form} {}", count(form))),
        );
        leaked.extend(
            unwritten
                .iter()
                .filter(|&&&(form, _)| count(form) > 0)
                .map(|&&(form, _)| format!("{name}: {form} {}", count(form))),
        );
    }
    assert!(rare.is_empty(), "forms too few notes show: {rare:?}");
    assert!(leaked.is_empty(), "deferred forms written: {leaked:?}");
}
