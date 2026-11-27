//! The judge: each candidate a list command proposes commits only when a parse of the text it
//! makes reads as the command's plan (list editing spec, D10).

use inkra_text::{ByteOffset, Hunk};

use super::{Doc, ListEdit};
use crate::{Markdown, parse};

mod bounds;
mod lines;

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
    /// Items the hunks write, in document order.
    pub(super) added: Vec<Added>,
    /// Planned items that may read as no item until text arrives (D8, the exemption).
    pub(super) transient: Vec<Who>,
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
    fn removed(&self, item: usize) -> Option<&Removed> {
        let at = self
            .removed
            .binary_search_by_key(&item, |removed| removed.item);
        at.ok().map(|at| &self.removed[at])
    }

    fn changed(&self, item: usize) -> Option<&Changed> {
        let at = self
            .changed
            .binary_search_by_key(&item, |changed| changed.item);
        at.ok().map(|at| &self.changed[at])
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
    let holds = Check::new(doc, new, candidate).holds();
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
    let written: usize = hunks.iter().map(|hunk| hunk.text.len()).sum();
    let mut copy = String::with_capacity(text.len() + written + 1);
    let mut copied = 0;
    for hunk in hunks {
        copy.push_str(&text[copied..hunk.range.start.get()]);
        copy.push_str(&hunk.text);
        copied = hunk.range.end.get();
    }
    copy.push_str(&text[copied..]);
    let len = copy.len();
    if !copy.ends_with('\n') {
        copy.push('\n');
    }
    (copy, len)
}

/// How many bytes `hunk` adds.
pub(super) fn growth(hunk: &Hunk) -> isize {
    hunk.text.len().cast_signed() - (hunk.range.end - hunk.range.start).cast_signed()
}

/// The map: an old offset lands past the growth of every hunk that ends at or before it, as
/// `cycle.rs`'s `moved` maps it. Asked in ascending order.
struct Map<'a> {
    hunks: &'a [Hunk],
    passed: usize,
    growth: isize,
}

impl<'a> Map<'a> {
    fn new(hunks: &'a [Hunk]) -> Self {
        Self {
            hunks,
            passed: 0,
            growth: 0,
        }
    }

    fn at(&mut self, at: usize) -> usize {
        while let Some(hunk) = self
            .hunks
            .get(self.passed)
            .filter(|hunk| hunk.range.end.get() <= at)
        {
            self.growth += growth(hunk);
            self.passed += 1;
        }
        at.saturating_add_signed(self.growth)
    }
}

/// Where the old offset `at` lands in the result, by the map.
pub(super) fn mapped(hunks: &[Hunk], at: usize) -> usize {
    Map::new(hunks).at(at)
}

/// Whether a hunk replaces the byte at `at`, which the map then cannot place.
pub(super) fn replaced(hunks: &[Hunk], at: usize) -> bool {
    let next = hunks.partition_point(|hunk| hunk.range.end.get() <= at);
    hunks
        .get(next)
        .is_some_and(|hunk| hunk.range.start.get() <= at)
}

/// One candidate's check: the old parse, the result's, and what each result item is in the plan.
struct Check<'a> {
    old: Doc<'a>,
    new: Doc<'a>,
    hunks: &'a [Hunk],
    plan: &'a Plan,
    /// Each result item's item in the plan, by index; filled by condition 1.
    who: Vec<Who>,
}

impl<'a> Check<'a> {
    fn new(old: Doc<'a>, new: Doc<'a>, candidate: &'a Candidate) -> Self {
        Self {
            old,
            new,
            hunks: &candidate.hunks,
            plan: &candidate.plan,
            who: Vec::new(),
        }
    }

    fn holds(mut self) -> bool {
        self.items() && self.quotes() && self.lines() && self.bounds()
    }

    /// Condition 1: the result's items are the old ones the plan keeps, at their mapped or planned
    /// markers, and the added ones, each with its intended parent and previous sibling.
    fn items(&mut self) -> bool {
        let (plan, hunks) = (self.plan, self.hunks);
        let old = &self.old.markdown.structure.items;
        let mut map = Map::new(hunks);
        let mut expected = Vec::with_capacity(old.len() + plan.added.len());
        for (at, item) in old.iter().enumerate() {
            if plan.removed(at).is_some() {
                continue;
            }
            let marker = match plan.changed(at).and_then(|changed| changed.marker) {
                Some(marker) => marker.get(),
                // A rewritten marker's place comes from the plan alone.
                None if replaced(hunks, item.marker.get()) => return false,
                None => map.at(item.marker.get()),
            };
            expected.push((marker, Who::Old(at)));
        }
        let added = plan.added.iter().enumerate();
        expected.extend(added.map(|(at, added)| (added.marker.get(), Who::New(at))));
        expected.sort_by_key(|&(marker, _)| marker);
        let new = &self.new.markdown.structure.items;
        let mut next = 0;
        for (marker, who) in expected {
            if new
                .get(next)
                .is_some_and(|item| item.marker.get() == marker)
            {
                self.who.push(who);
                next += 1;
            } else if !(plan.transient.contains(&who)
                && self.new.line_at(marker).empty_fallback().is_some())
            {
                return false;
            }
        }
        next == new.len() && (0..new.len()).all(|at| self.placed(at) == self.place(self.who[at]))
    }

    /// Where result item `at` sits, in the plan's items.
    fn placed(&self, at: usize) -> Place {
        let item = &self.new.markdown.structure.items[at];
        Place {
            parent: item.parent().map(|parent| self.who[parent]),
            previous: self.new.previous_sibling(at).map(|above| self.who[above]),
        }
    }

    /// Where the plan means `who` to sit.
    fn place(&self, who: Who) -> Place {
        let at = match who {
            Who::New(at) => return self.plan.added[at].place,
            Who::Old(at) => at,
        };
        if let Some(place) = self.plan.changed(at).and_then(|changed| changed.place) {
            return place;
        }
        let parent = self.old.markdown.structure.items[at].parent();
        let previous = self.old.previous_sibling(at);
        debug_assert!(
            [parent, previous]
                .into_iter()
                .flatten()
                .all(|kept| self.plan.removed(kept).is_none()),
            "the plan keeps item {at} beside a removed item"
        );
        Place {
            parent: parent.map(Who::Old),
            previous: previous.map(Who::Old),
        }
    }

    /// Condition 2: the result's quote openers are the old ones mapped, less those a hunk
    /// replaces, each nested as deep as before, and the ones the plan opens.
    fn quotes(&self) -> bool {
        let mut map = Map::new(self.hunks);
        let old = self
            .old
            .markdown
            .structure
            .quotes
            .iter()
            .map(|quote| quote.get());
        let mut expected: Vec<(usize, Option<usize>)> = old
            .filter(|&quote| !replaced(self.hunks, quote))
            .map(|quote| (map.at(quote), Some(nesting(self.old, quote))))
            .collect();
        expected.extend(self.plan.opened.iter().map(|quote| (quote.get(), None)));
        expected.sort_by_key(|&(quote, _)| quote);
        let new = &self.new.markdown.structure.quotes;
        new.len() == expected.len()
            && new.iter().zip(expected).all(|(quote, (want, nested))| {
                quote.get() == want && nested.is_none_or(|nested| nesting(self.new, want) == nested)
            })
    }
}

/// A quote's nesting: its `>`'s place among its line's leading `>`s, counted from 1; 0 for a
/// quote that is no leading one.
fn nesting(doc: Doc<'_>, quote: usize) -> usize {
    let line = doc.line_at(quote);
    line.gutter
        .and_then(|gutter| gutter.quotes.iter().position(|&at| at.get() == quote))
        .map_or(0, |at| at + 1)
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
    let mut check = Check::new(doc, new, candidate);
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
}

#[cfg(test)]
mod tests;
