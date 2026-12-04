//! The judge: each candidate a list command proposes commits only when a parse of the text it
//! makes reads as the command's plan (list editing spec, D10).

use inkra_text::{ByteOffset, Hunk};

use super::{Doc, ListEdit};
use crate::splice::{self, Map};
use crate::{Markdown, parse};
use window::Window;

mod bounds;
mod cursors;
mod items;
mod lines;
mod quotes;
mod window;

/// An edit a command proposes; the judge decides whether it commits.
pub(super) struct Candidate {
    /// In order and disjoint, in the text before the edit, as `ListEdit::hunks`.
    pub(super) hunks: Vec<Hunk>,
    /// Where the caret lands, as `ListEdit::caret`.
    pub(super) caret: ByteOffset,
    pub(super) plan: Plan,
}

/// The parse the command means the result to have, as changes to the old parse. What the plan
/// does not name keeps its place.
#[derive(Debug, Default)]
pub(super) struct Plan {
    /// Old items the edit removes, sorted by index.
    pub(super) removed: Vec<Removed>,
    /// Old items the edit keeps but changes, sorted by index.
    pub(super) changed: Vec<Changed>,
    /// Items that open in the result, in document order: the ones the hunks write, and a fallback
    /// marker that opens once no paragraph is left for it to continue (D8).
    pub(super) added: Vec<Added>,
    /// Quote openers in the result that no old quote maps to: an exit's quote opening again on
    /// the lines below it (J1 amendment 1).
    pub(super) opened: Vec<ByteOffset>,
}

#[derive(Debug)]
pub(super) struct Removed {
    /// An index in the old `Structure::items`.
    pub(super) item: usize,
    /// The item that receives the lines it held; `None` when they leave every item.
    pub(super) heir: Option<Who>,
}

/// An old item the edit keeps: its marker, its place or its lines change.
#[derive(Debug)]
pub(super) struct Changed {
    /// An index in the old `Structure::items`.
    pub(super) item: usize,
    /// Its marker's first byte in the result, when a hunk rewrites the marker; else it maps.
    pub(super) marker: Option<ByteOffset>,
    /// Its new place; `None` keeps the old one.
    pub(super) place: Option<Place>,
    /// An item whose held lines below this item's marker this item now holds.
    pub(super) takes: Option<Who>,
}

impl Changed {
    /// Item `item`, moved to `place` with its marker unwritten.
    pub(super) fn placed(item: usize, place: Place) -> Self {
        Self {
            item,
            marker: None,
            place: Some(place),
            takes: None,
        }
    }
}

/// Where an item sits in the parse of the result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Place {
    pub(super) parent: Option<Who>,
    /// `None` for its list's first item.
    pub(super) previous: Option<Who>,
}

/// An item of the plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Who {
    /// An index in the old `Structure::items`.
    Old(usize),
    /// An index in `Plan::added`.
    New(usize),
    /// A result item the plan does not name, which opens on the old fallback line starting at
    /// this offset (R2); the judge's alone, never a plan's.
    Fallback(usize),
}

#[derive(Debug)]
pub(super) struct Added {
    /// Its marker's first byte, in the result.
    pub(super) marker: ByteOffset,
    pub(super) place: Place,
    /// An item whose held lines below this item's marker this item now holds.
    pub(super) takes: Option<Who>,
}

impl Plan {
    fn removal(&self, item: usize) -> Option<&Removed> {
        let at = self
            .removed
            .binary_search_by_key(&item, |removed| removed.item);
        at.ok().map(|at| &self.removed[at])
    }

    fn change(&self, item: usize) -> Option<&Changed> {
        let at = self
            .changed
            .binary_search_by_key(&item, |changed| changed.item);
        at.ok().map(|at| &self.changed[at])
    }

    /// Where old item `item`, its marker at `marker`, opens in the result: at its planned marker,
    /// else at `map` of its own; `None` when a hunk rewrites it and the plan gives no place.
    fn marker_of(
        &self,
        hunks: &[Hunk],
        item: usize,
        marker: usize,
        map: impl FnOnce(usize) -> usize,
    ) -> Option<usize> {
        match self.change(item).and_then(|changed| changed.marker) {
            Some(planned) => Some(planned.get()),
            // A rewritten marker's place comes from the plan alone.
            None => (!replaced(hunks, marker)).then(|| map(marker)),
        }
    }
}

/// Parses of a copy per key at most (decision 4 of 2026-11-27).
pub(super) const PARSES: usize = 3;

/// The parse of the result `candidate` makes, when it holds.
pub(super) fn judge(doc: Doc<'_>, candidate: &Candidate) -> Option<Markdown> {
    let (copy, len) = spliced(doc.text, &candidate.hunks);
    #[cfg(test)]
    COPIES.set(COPIES.get() + 1);
    let parsed = parse(&copy);
    let new = Doc {
        text: &copy[..len],
        markdown: &parsed,
    };
    #[cfg(test)]
    if DIFFERENTIAL.get() {
        differential::same_verdict(doc, new, candidate);
    }
    let window = Window::narrowed(doc, new, &candidate.hunks, &candidate.plan);
    #[cfg(test)]
    WINDOWS.with_borrow_mut(|windows| windows.push(window.old.clone()));
    let holds = Check::within(doc, new, candidate, window).holds();
    holds.then_some(parsed)
}

/// The first of `candidates` that holds, as a `ListEdit`; `None` when none of the first `PARSES`
/// does.
pub(super) fn first_holding(
    doc: Doc<'_>,
    candidates: impl IntoIterator<Item = Candidate>,
) -> Option<ListEdit> {
    candidates.into_iter().take(PARSES).find_map(|candidate| {
        let parsed = judge(doc, &candidate)?;
        Some(ListEdit {
            hunks: candidate.hunks,
            caret: candidate.caret,
            parsed,
        })
    })
}

/// `text` with `hunks` applied, then a `\n` when it lacks one, so `parse` reads it as the result
/// and copies it no second time; and the result's length.
pub(super) fn spliced(text: &str, hunks: &[Hunk]) -> (String, usize) {
    let mut copy = splice::spliced(text, hunks);
    let len = copy.len();
    if !copy.ends_with('\n') {
        copy.push('\n');
    }
    (copy, len)
}

/// Where the old offset `at` lands in the result, by the map.
pub(super) fn mapped(hunks: &[Hunk], at: usize) -> usize {
    Map::new(hunks).at(at)
}

/// Where the result offset `at` lies in the old text; `None` when a hunk writes it.
pub(super) fn unmapped(hunks: &[Hunk], at: usize) -> Option<usize> {
    let mut growth = 0isize;
    for hunk in hunks {
        let start = hunk.range.start.get().saturating_add_signed(growth);
        if at < start {
            break;
        }
        if at < start + hunk.text.len() {
            return None;
        }
        growth += hunk.growth();
    }
    Some(at.saturating_add_signed(-growth))
}

/// Whether a hunk replaces the byte at `at`, which the map then cannot place.
pub(super) fn replaced(hunks: &[Hunk], at: usize) -> bool {
    let next = hunks.partition_point(|hunk| hunk.range.end.get() <= at);
    hunks
        .get(next)
        .is_some_and(|hunk| hunk.range.start.get() <= at)
}

/// Whether each entry's item is past the one before it.
fn sorted<T>(entries: &[T], item: impl Fn(&T) -> usize) -> bool {
    entries
        .windows(2)
        .all(|pair| item(&pair[0]) < item(&pair[1]))
}

/// One candidate's check: the old parse, the result's, the window the conditions read, and what
/// each result item is in the plan.
struct Check<'a> {
    old: Doc<'a>,
    new: Doc<'a>,
    hunks: &'a [Hunk],
    plan: &'a Plan,
    window: Window,
    /// The result items above the window, each its old item.
    above: usize,
    /// Each result item's item in the plan from `above` on, by index; filled by condition 1.
    who: Vec<Who>,
    takers: Vec<lines::Taker>,
}

impl<'a> Check<'a> {
    #[cfg(test)]
    fn new(old: Doc<'a>, new: Doc<'a>, candidate: &'a Candidate) -> Self {
        let window = Window::narrowed(old, new, &candidate.hunks, &candidate.plan);
        Self::within(old, new, candidate, window)
    }

    fn within(old: Doc<'a>, new: Doc<'a>, candidate: &'a Candidate, window: Window) -> Self {
        let plan = &candidate.plan;
        debug_assert!(
            sorted(&plan.removed, |removed| removed.item),
            "removals not sorted: {:?}",
            plan.removed
        );
        debug_assert!(
            sorted(&plan.changed, |changed| changed.item),
            "changes not sorted: {:?}",
            plan.changed
        );
        Self {
            old,
            new,
            hunks: &candidate.hunks,
            plan,
            window,
            above: 0,
            who: Vec::new(),
            takers: lines::takers(old, &candidate.hunks, plan),
        }
    }

    fn holds(mut self) -> bool {
        self.items() && self.quotes() && self.lines() && self.bounds()
    }
}

/// The conditions `candidate` fails, by number; condition 3 runs only once condition 1 holds.
#[cfg(test)]
pub(super) fn failed(doc: Doc<'_>, candidate: &Candidate) -> Vec<u8> {
    let (copy, len) = spliced(doc.text, &candidate.hunks);
    let parsed = parse(&copy);
    let new = Doc {
        text: &copy[..len],
        markdown: &parsed,
    };
    failing(Check::new(doc, new, candidate))
}

/// The conditions `candidate` fails when they read both notes whole, as J1's judge read them: the
/// reference the narrowing must agree with.
#[cfg(test)]
pub(super) fn failed_whole(doc: Doc<'_>, candidate: &Candidate) -> Vec<u8> {
    let (copy, len) = spliced(doc.text, &candidate.hunks);
    let parsed = parse(&copy);
    let new = Doc {
        text: &copy[..len],
        markdown: &parsed,
    };
    failing(Check::within(doc, new, candidate, Window::whole(doc, new)))
}

#[cfg(test)]
fn failing(mut check: Check<'_>) -> Vec<u8> {
    let mut failed = Vec::new();
    if !check.items() {
        failed.push(1);
    }
    if !check.quotes() {
        failed.push(2);
    }
    if !failed.contains(&1) && !check.lines() {
        failed.push(3);
    }
    if !check.bounds() {
        failed.push(4);
    }
    failed
}

#[cfg(test)]
thread_local! {
    /// The copies the judge parsed, for the tests that bound them per key.
    pub(super) static COPIES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Whether the judge checks each candidate whole too, and panics where the verdicts differ.
    pub(super) static DIFFERENTIAL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The old span of each window the judge read, for the tests that bound it.
    pub(super) static WINDOWS: std::cell::RefCell<Vec<std::ops::Range<usize>>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

#[cfg(test)]
mod differential;
#[cfg(test)]
mod tests;
