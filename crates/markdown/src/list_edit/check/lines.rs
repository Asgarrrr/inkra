//! Condition 3: every kept line keeps its leaf kind, its quote depth and its intended holder; the
//! D8 exemption reads a leaf a fallback line ends as a paragraph (list editing spec, D10). A line a
//! hunk splits past its text start keeps its head, so the head is checked as a kept line (J1
//! amendment 4).

use inkra_text::{ByteOffset, Hunk};

use super::{Check, Map, Who};
use crate::list_edit::{Doc, Line, blanks};
use crate::spans::{line_end, line_ranges, line_start};
use crate::{Leaf, LeafKind};

impl Check<'_> {
    pub(super) fn lines(&self) -> bool {
        let (old, new) = (self.old, self.new);
        let mut map = Map::new(self.hunks);
        let mut hunks = self.hunks.iter().peekable();
        let (mut old_leaves, mut new_leaves) = (Leaves::new(old), Leaves::new(new));
        let takers = self.takers();
        let (mut old_transient, mut new_transient) = (Transient::default(), Transient::default());
        for range in line_ranges(old.text, 0) {
            let line = old.line(range);
            let start = text_start(&line);
            // A blank line or an empty marker line has no text to keep.
            if start == line.range.end {
                continue;
            }
            while hunks
                .next_if(|hunk| hunk.range.end.get() <= start)
                .is_some()
            {}
            if replaces(hunks.peek().copied(), start) {
                continue;
            }
            let to = map.at(start);
            let moved = new.line_at(to);
            let head = hunks
                .peek()
                .map_or(line.range.end, |hunk| hunk.range.start.get());
            let head = head.min(line.range.end);
            let (was, is) = (
                old_leaves.at(start, head),
                new_leaves.at(to, moved.range.end),
            );
            let kept = depth(&line) == depth(&moved)
                && self.holder_kept(&line, &moved, &takers)
                && old_transient.kind(old, was) == new_transient.kind(new, is);
            // A fallback line is an empty marker line, skipped where the result reads one too (D8).
            if !(kept || empty_marker(&line) && empty_marker(&moved)) {
                return false;
            }
        }
        true
    }

    /// Whether `moved`, the result's line, has the holder the plan means for `line`. A line where
    /// a result item opens is that item's, whose parent condition 1 checks.
    fn holder_kept(&self, line: &Line<'_>, moved: &Line<'_>, takers: &[Taker]) -> bool {
        if opener(moved).is_some() {
            return true;
        }
        // The lines of a removed item's marker line go where its other lines go.
        let old = opener(line).or_else(|| line.holder()).map(Who::Old);
        let holder = moved.holder().map(|at| self.who[at]);
        holder == self.intended(old, moved.range.start, takers)
    }

    /// The holder the plan means for a line starting at `start` in the result, once held by
    /// `old`: past each removed item to its heir, then to the lowest item that takes it above the
    /// line.
    fn intended(&self, old: Option<Who>, start: usize, takers: &[Taker]) -> Option<Who> {
        let mut holder = old;
        while let Some(Who::Old(at)) = holder
            && let Some(removed) = self.plan.removal(at)
        {
            holder = removed.heir;
        }
        let holder = holder?;
        let taker = takers
            .iter()
            .filter(|taker| taker.takes == holder && taker.marker < start)
            .max_by_key(|taker| taker.marker);
        Some(taker.map_or(holder, |taker| taker.who))
    }

    /// The items that take another's lines, with their markers in the result.
    fn takers(&self) -> Vec<Taker> {
        let mut map = Map::new(self.hunks);
        let items = &self.old.markdown.structure.items;
        let changed = self.plan.changed.iter().filter_map(|changed| {
            let marker = changed
                .marker
                .map_or_else(|| map.at(items[changed.item].marker.get()), ByteOffset::get);
            Some(Taker {
                marker,
                who: Who::Old(changed.item),
                takes: changed.takes?,
            })
        });
        let added = self
            .plan
            .added
            .iter()
            .enumerate()
            .filter_map(|(at, added)| {
                Some(Taker {
                    marker: added.marker.get(),
                    who: Who::New(at),
                    takes: added.takes?,
                })
            });
        changed.chain(added).collect()
    }
}

/// An item that takes `takes`'s lines below its marker.
struct Taker {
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
        let kind = if reads_fallback(&doc.line(last..line_end(doc.text, last))) {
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

/// The first byte of a line's text, past its quote part, its item part and its blanks.
fn text_start(line: &Line<'_>) -> usize {
    let start = line.text_start();
    start + blanks(&line.doc.text[start..line.range.end])
}

fn depth(line: &Line<'_>) -> usize {
    line.gutter.map_or(0, |gutter| gutter.depth)
}

/// The first item whose marker lies on `line`.
fn opener(line: &Line<'_>) -> Option<usize> {
    let items = &line.doc.markdown.structure.items;
    let at = items.partition_point(|item| item.marker.get() < line.range.start);
    items
        .get(at)
        .filter(|item| item.marker.get() <= line.range.end)
        .map(|_| at)
}

/// Whether `line` is an empty marker line: no text past its text start, or a fallback item.
fn empty_marker(line: &Line<'_>) -> bool {
    text_start(line) == line.range.end || reads_fallback(line)
}

/// Whether the fallback reads an empty item on `line`, where no item opens.
fn reads_fallback(line: &Line<'_>) -> bool {
    !line.is_blank() && opener(line).is_none() && line.empty_fallback().is_some()
}

/// The leaf that holds `at`.
pub(super) fn leaf_at(leaves: &[Leaf], at: usize) -> Option<&Leaf> {
    let next = leaves.partition_point(|leaf| leaf.range.end.get() <= at);
    leaves.get(next).filter(|leaf| leaf.range.start.get() <= at)
}

/// A parse's leaves, read at ascending offsets.
struct Leaves<'a> {
    leaves: &'a [Leaf],
}

impl<'a> Leaves<'a> {
    fn new(doc: Doc<'a>) -> Self {
        Self {
            leaves: &doc.markdown.structure.leaves,
        }
    }

    /// The first leaf that reaches `at..=end`, a line's text from its text start: a task box the
    /// gutter does not read may come first (J1 amendment 4). `None` past every leaf.
    fn at(&mut self, at: usize, end: usize) -> Option<&'a Leaf> {
        let passed = self
            .leaves
            .iter()
            .take_while(|leaf| leaf.range.end.get() <= at)
            .count();
        self.leaves = &self.leaves[passed..];
        self.leaves
            .first()
            .filter(|leaf| leaf.range.start.get() <= end)
    }
}
