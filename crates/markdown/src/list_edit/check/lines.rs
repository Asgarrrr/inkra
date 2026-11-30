//! Condition 3: every kept line keeps its leaf kind, the quotes that hold it and its intended
//! holder; the D8 exemption reads a leaf a fallback line ends as a paragraph (list editing spec,
//! D10). A line a hunk splits past its text start keeps its head, so the head is checked as a kept
//! line (J1 amendment 4).

use std::ops::Range;

use inkra_text::{ByteOffset, Hunk};

use super::cursors::{Below, Leaves};
use super::{Check, Map, Plan, Who};
use crate::list_edit::{Doc, Empty, Line, blanks};
use crate::spans::{line_end, line_ranges, line_start};
use crate::{Gutter, Item, Leaf, LeafKind};

impl Check<'_> {
    pub(super) fn lines(&self) -> bool {
        let (old, new) = (self.old, self.new);
        let window = &self.window;
        let mut map = Map::new(self.hunks);
        let mut hunks = self.hunks.iter().peekable();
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
            while hunks
                .next_if(|hunk| hunk.range.end.get() <= start)
                .is_some()
            {}
            if replaces(hunks.peek().copied(), start) {
                continue;
            }
            let to = map.at(start);
            let moved = line_start(new.text, to);
            let (moved, is_before) = new_lines.line(moved..line_end(new.text, moved));
            let head = hunks
                .peek()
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
            let kept = quotes(&line, was_before) == quotes(&moved, is_before)
                && self.holder_kept((&line, was_before), (&moved, is_before))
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
        (line, was_before): (&Line<'_>, usize),
        (moved, is_before): (&Line<'_>, usize),
    ) -> bool {
        if opener(moved, is_before).is_some() {
            return true;
        }
        // The lines of a removed item's marker line go where its other lines go.
        let old = opener(line, was_before)
            .or_else(|| line.holder_from(was_before.checked_sub(1)))
            .map(Who::Old);
        let holder = moved
            .holder_from(is_before.checked_sub(1))
            .map(|at| self.who(at));
        holder == self.intended(old, moved.range.start)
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

/// Whether `hunk`, the first that ends past a line's text start `start`, replaces it.
fn replaces(hunk: Option<&Hunk>, start: usize) -> bool {
    hunk.is_some_and(|hunk| hunk.range.start.get() <= start)
}

/// The first byte of a line's text, past its quote part, its item part, the `>`s of the quotes
/// inside its holder, and its blanks.
fn text_start(line: &Line<'_>) -> usize {
    let start = line.quoted_start();
    start + blanks(&line.doc.text[start..line.range.end])
}

/// The byte that places a non-blank line in the result: its text start, or on an empty marker line
/// its last container byte, a marker or an inner `>`.
fn anchor(line: &Line<'_>) -> usize {
    let start = text_start(line);
    if start < line.range.end {
        return start;
    }
    let head = &line.doc.text[line.range.start..start];
    line.range.start + head.trim_end_matches([' ', '\t']).len() - 1
}

/// How many quotes hold `line`, `before` items opening above it: those its gutter counts, and
/// those inside its holder. A marker line is never lazy, so the item a fallback line reads sits in
/// the quotes it shows.
fn quotes(line: &Line<'_>, before: usize) -> usize {
    let (shown, held) = line
        .gutter
        .map_or((0, 0), |gutter| (gutter.quotes.len(), gutter.depth));
    let inner = line.inner_quotes();
    let (shown, held) = (
        shown + line.inner_markers().count().min(inner),
        held + inner,
    );
    // Only a lazy line shows fewer, and a one-line pass reads its fallback.
    if shown < held && fallback(line, before).is_some() {
        shown
    } else {
        held
    }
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
/// text start, or a fallback item.
fn empty_marker(line: &Line<'_>, before: usize) -> bool {
    text_start(line) == line.range.end || fallback(line, before).is_some()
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
        let line = Line {
            doc: self.doc,
            range,
            gutter,
        };
        (line, self.items.at(start))
    }
}
