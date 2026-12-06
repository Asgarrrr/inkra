//! Condition 3: every kept line keeps its leaf kind, the quotes that hold it and its intended
//! holder; the D8 exemption reads a leaf a fallback line ends as a paragraph (list editing spec,
//! D10). A line a hunk splits past its text start keeps its head, so the head is checked as a kept
//! line (J1 amendment 4).

use std::ops::Range;

use inkra_text::{ByteOffset, Hunk};

use super::cursors::{Below, Leaves};
use super::items::Assignment;
use super::{Check, Map, Plan, Who};
use crate::list_edit::{Doc, Empty, Line};
use crate::spans::{line_end, line_ranges, line_start};
use crate::{Gutter, Item, Leaf, LeafKind};

impl Check<'_> {
    /// Condition 3, reading each result item's item in the plan as condition 1 assigned it.
    pub(super) fn lines(&self, assignment: &Assignment) -> bool {
        let (old, new) = (self.old, self.new);
        let window = &self.window;
        let mut map = Map::new(self.hunks);
        let mut old_leaves = Leaves::new(old, window.old.start);
        let mut new_leaves = Leaves::new(new, window.new.start);
        let (mut old_lines, mut new_lines) = (
            Walk::new(old, window.old.start),
            Walk::new(new, window.new.start),
        );
        let (mut old_transient, mut new_transient) = (Transient::default(), Transient::default());
        let lines = line_ranges(old.text, window.old.start);
        for range in lines.take_while(|range| range.start < window.old.end) {
            let (line, was_before) = old_lines.line(range);
            // A blank line holds nothing a parse keeps (D1).
            if line.is_blank() {
                continue;
            }
            let start = anchor(&line);
            if map.replaces(start) {
                continue;
            }
            let to = map.at(start);
            let moved = line_start(new.text, to);
            let (moved, is_before) = new_lines.line(moved..line_end(new.text, moved));
            let head = map
                .ahead(start)
                .map_or(line.range.end, |hunk| hunk.range.start.get());
            let head = head.min(line.range.end);
            let (was, is) = (
                old_leaves.at(start, head),
                new_leaves.at(to, moved.range.end),
            );
            // A fallback line is an empty marker line, whose leaf kind is exempt where the result
            // reads one too (D8).
            let kind = old_transient.kind(old, was) == new_transient.kind(new, is)
                || empty_marker(&line, was_before) && empty_marker(&moved, is_before);
            let kept = quotes(&line) == quotes(&moved)
                && self.holder_kept(assignment, (&line, was_before), (&moved, is_before))
                && kind;
            if !kept {
                return false;
            }
        }
        true
    }

    /// Whether `moved`, the result's line, has the holder the plan means for `line`; each comes
    /// with the count of items before it. A line where a result item opens is that item's, whose
    /// parent condition 1 checks.
    fn holder_kept(
        &self,
        assignment: &Assignment,
        (line, was_before): (&Line<'_>, usize),
        (moved, is_before): (&Line<'_>, usize),
    ) -> bool {
        if opener(moved, is_before).is_some() {
            return true;
        }
        let holder = moved
            .holder_from(is_before.checked_sub(1))
            .map(|at| assignment.who(at));
        let start = moved.range.start;
        let old = self.chain_holder(line, was_before);
        holder == self.past_transient(assignment, self.intended(old, start), start)
    }

    /// The gutter item meant to hold `line`, `before` items opening above it. Its old chain, the
    /// items that hold it or open on it and the quotes between them, outermost first, is read with
    /// each removed item replaced by its heir, or dropped when it has none. An item is in the
    /// gutter while no quote stands below a kept item above it (D1, D5).
    fn chain_holder(&self, line: &Line<'_>, before: usize) -> Option<Who> {
        let old = self.old.markdown;
        let items = &old.structure.items;
        let start = line.range.start;
        // The lines of a removed item's marker line go where its other lines go.
        let innermost = opener(line, before).or_else(|| {
            let mut at = before.checked_sub(1)?;
            while items[at].end.get() <= start {
                at = items[at].parent()?;
            }
            Some(at)
        })?;
        let marker = items[innermost].marker;
        let mut chain: Vec<usize> =
            std::iter::successors(Some(innermost), |&at| items[at].parent()).collect();
        chain.reverse();
        let mut quotes = (old.structure.quotes.iter())
            .filter(|quote| quote.contains(&marker))
            .peekable();
        let (mut gutter, mut kept, mut deepest) = (true, false, None);
        for at in chain {
            let item_marker = items[at].marker;
            while quotes
                .next_if(|quote| quote.contains(&item_marker))
                .is_some()
            {
                gutter &= !kept;
            }
            let mut who = Some(Who::Old(at));
            while let Some(Who::Old(removed)) = who
                && let Some(removal) = self.plan.removal(removed)
            {
                who = removal.heir;
            }
            if let Some(who) = who {
                kept = true;
                if gutter {
                    deepest = Some(who);
                }
            }
        }
        deepest
    }

    /// The holder the plan means for a line starting at `start` in the result, once held by
    /// `old`: past each removed item to its heir, then to the lowest item that takes it above the
    /// line.
    pub(super) fn intended(&self, old: Option<Who>, start: usize) -> Option<Who> {
        let mut holder = old;
        while let Some(Who::Old(at)) = holder
            && let Some(removed) = self.plan.removal(at)
        {
            holder = removed.heir;
        }
        let holder = holder?;
        let taker = self
            .takers
            .iter()
            .filter(|taker| taker.takes == holder && taker.marker < start)
            .max_by_key(|taker| taker.marker);
        Some(taker.map_or(holder, |taker| taker.who))
    }
}

/// The items `plan` has take another's lines, with their markers in the result.
pub(super) fn takers(old: Doc<'_>, hunks: &[Hunk], plan: &Plan) -> Vec<Taker> {
    let mut map = Map::new(hunks);
    let items = &old.markdown.structure.items;
    let changed = plan.changed.iter().filter_map(|changed| {
        let marker = changed
            .marker
            .map_or_else(|| map.at(items[changed.item].marker.get()), ByteOffset::get);
        Some(Taker {
            marker,
            who: Who::Old(changed.item),
            takes: changed.takes?,
        })
    });
    let added = plan.added.iter().enumerate().filter_map(|(at, added)| {
        Some(Taker {
            marker: added.marker.get(),
            who: Who::New(at),
            takes: added.takes?,
        })
    });
    changed.chain(added).collect()
}

/// An item that takes `takes`'s lines below its marker.
pub(super) struct Taker {
    marker: usize,
    who: Who,
    takes: Who,
}

/// The leaf kinds of one parse, as the D8 exemption reads them: a leaf whose last line reads a
/// fallback item is a paragraph, as it reads once the item gets text and opens. A fallback line
/// continues a paragraph, so only a setext heading's kind can change: its last line is read once
/// (J1 amendment 5).
#[derive(Default)]
struct Transient {
    /// The last heading asked about, by its start, and its kind.
    heading: Option<(usize, LeafKind)>,
}

impl Transient {
    fn kind(&mut self, doc: Doc<'_>, leaf: Option<&Leaf>) -> Option<LeafKind> {
        let leaf = leaf?;
        let range = leaf.range.start.get()..leaf.range.end.get();
        if leaf.kind != LeafKind::Heading || !doc.text[range.clone()].contains('\n') {
            return Some(leaf.kind);
        }
        if let Some((cached, kind)) = self.heading
            && cached == range.start
        {
            return Some(kind);
        }
        let last = line_start(doc.text, range.end);
        let items = &doc.markdown.structure.items;
        let before = items.partition_point(|item| item.marker.get() < last);
        let kind = if fallback(&doc.line(last..line_end(doc.text, last)), before).is_some() {
            LeafKind::Paragraph
        } else {
            leaf.kind
        };
        self.heading = Some((range.start, kind));
        Some(kind)
    }
}

/// The byte that places a non-blank line in the result: its typed start, or on an empty marker line
/// its last container byte, a marker or an inner `>`.
fn anchor(line: &Line<'_>) -> usize {
    let start = line.typed_start();
    if start < line.range.end {
        return start;
    }
    let head = &line.doc.text[line.range.start..start];
    line.range.start + head.trim_end_matches([' ', '\t']).len() - 1
}

/// How many quotes hold `line`'s text: those its gutter counts, and those inside its innermost
/// item, the one its own text opens included.
pub(super) fn quotes(line: &Line<'_>) -> usize {
    line.gutter.map_or(0, |gutter| gutter.depth) + line.text_quotes()
}

/// The first item whose marker lies on `line`, `before` items opening above it.
fn opener(line: &Line<'_>, before: usize) -> Option<usize> {
    let items = &line.doc.markdown.structure.items;
    items
        .get(before)
        .filter(|item| item.marker.get() <= line.range.end)
        .map(|_| before)
}

/// Whether `line`, `before` items opening above it, is an empty marker line: no text past its
/// typed start, or a fallback item.
fn empty_marker(line: &Line<'_>, before: usize) -> bool {
    line.typed_start() == line.range.end || fallback(line, before).is_some()
}

/// The empty item the fallback reads on `line`, `before` items opening above it, where no item
/// opens.
pub(super) fn fallback(line: &Line<'_>, before: usize) -> Option<Empty> {
    if line.is_blank() || opener(line, before).is_some() {
        return None;
    }
    line.empty_fallback()
}

/// The leaf that holds `at`.
pub(super) fn leaf_at(leaves: &[Leaf], at: usize) -> Option<&Leaf> {
    let next = leaves.partition_point(|leaf| leaf.range.end.get() <= at);
    leaves.get(next).filter(|leaf| leaf.range.start.get() <= at)
}

/// A parse's lines at ascending starts, each with its gutter and the count of items that open
/// above it.
struct Walk<'a> {
    doc: Doc<'a>,
    gutters: Below<'a, Gutter>,
    items: Below<'a, Item>,
}

impl<'a> Walk<'a> {
    fn new(doc: Doc<'a>, from: usize) -> Self {
        let markdown = doc.markdown;
        Self {
            doc,
            gutters: Below::new(&markdown.gutters, |gutter| gutter.range.start.get(), from),
            items: Below::new(&markdown.structure.items, |item| item.marker.get(), from),
        }
    }

    fn line(&mut self, range: Range<usize>) -> (Line<'a>, usize) {
        let start = range.start;
        let gutter = self
            .gutters
            .first_from(start)
            .filter(|gutter| gutter.range.start.get() == start);
        (Line::new(self.doc, range, gutter), self.items.at(start))
    }
}
