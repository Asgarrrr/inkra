//! The window the judge's conditions read (list editing spec, D10, the narrowing): from the leaf
//! the first hunk's line can re-read to the first line past the plan's reach where both parses
//! hold the same containers and start the same leaf. Past it the result's parse is the old one
//! shifted.

use std::ops::Range;

use inkra_text::{ByteOffset, Hunk};

use super::cursors::{Below, Leaves};
use super::{Plan, Who, mapped};
use crate::items::column_after;
use crate::list_edit::{Doc, Kind, blanks, is_blank};
use crate::spans::{line_end, line_ranges, line_start};
use crate::{Gutter, Item, LeafKind};

/// A span of the old text and the same span of the result, each from a line start to a line
/// start or the text's end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Window {
    pub(super) old: Range<usize>,
    pub(super) new: Range<usize>,
}

impl Window {
    /// Both texts whole.
    pub(super) fn whole(old: Doc<'_>, new: Doc<'_>) -> Self {
        Self {
            old: 0..old.text.len(),
            new: 0..new.text.len(),
        }
    }

    pub(super) fn narrowed(old: Doc<'_>, new: Doc<'_>, hunks: &[Hunk], plan: &Plan) -> Self {
        let (Some(first), Some(last)) = (hunks.first(), hunks.last()) else {
            return Self::whole(old, new);
        };
        let by: isize = hunks.iter().map(Hunk::growth).sum();
        let reach = Reach::of(old, new, plan, (last.range.end.get(), by));
        let at = first.range.start.get();
        let start = above(old, at)
            .min(above(new, at))
            .min(opened_apart(old, new, line_start(old.text, at)))
            .min(reach.start);
        let mut sync = Sync {
            hunks,
            plan,
            old: Side::new(old, start),
            new: Side::new(new, start),
            by,
        };
        // The search starts past the line that holds the last hunk's end or the last offset reached.
        let reached = reach.last.max(last.range.end.get());
        let mut lines = line_ranges(old.text, line_start(old.text, reached)).skip(1);
        let end = lines
            .find(|line| sync.holds_at(line))
            .map_or(old.text.len(), |line| (line.end + 1).min(old.text.len()));
        let window = Self {
            old: start..end,
            new: start..end.saturating_add_signed(by),
        };
        // A definition there makes or unmakes a label that one below repeats.
        if defines(old, &window.old) || defines(new, &window.new) {
            return Self {
                old: start..old.text.len(),
                new: start..new.text.len(),
            };
        }
        window
    }
}

/// The start of the first line the hunk at `at` can re-read in `doc`: its own, or that of the leaf
/// above it, which a setext underline, a table's delimiter row or a definition's next line
/// re-reads. The leaves before that one are closed.
fn above(doc: Doc<'_>, at: usize) -> usize {
    let line = line_start(doc.text, at);
    let leaves = &doc.markdown.structure.leaves;
    let before = leaves.partition_point(|leaf| leaf.range.start.get() < line);
    before.checked_sub(1).map_or(line, |leaf| {
        line_start(doc.text, leaves[leaf].range.start.get())
    })
}

/// The start of the line of the first front matter that one parse opens before `line` and the
/// other does not, or `usize::MAX`. Whether a front matter opens rests on a closing line anywhere
/// below it, which the edit can write or unmake; above the first such one, both parses read alike.
fn opened_apart(old: Doc<'_>, new: Doc<'_>, line: usize) -> usize {
    let (mut was, mut is) = (opened(old, line).iter(), opened(new, line).iter());
    loop {
        match (was.next(), is.next()) {
            (Some(was), Some(is)) if was == is => {}
            (was, is) => {
                let first = was.into_iter().chain(is).min();
                return first.map_or(usize::MAX, |start| line_start(old.text, start.get()));
            }
        }
    }
}

/// The starts of the front matter `doc` opens before `line`.
fn opened(doc: Doc<'_>, line: usize) -> &[ByteOffset] {
    let starts = &doc.markdown.structure.front_matter;
    &starts[..starts.partition_point(|start| start.get() < line)]
}

/// What the plan names, in the old text: the start of the first line it reaches, and the last
/// offset.
struct Reach {
    start: usize,
    last: usize,
}

impl Reach {
    /// `last` is the end of the last hunk in the old text; `by`, the hunks' growth.
    fn of(old: Doc<'_>, new: Doc<'_>, plan: &Plan, (last, by): (usize, isize)) -> Self {
        let items = &old.markdown.structure.items;
        let named = (plan.removed.iter().map(|removed| removed.item))
            .chain(plan.changed.iter().map(|changed| changed.item))
            .map(|at| items[at].marker.get());
        // An item another takes lines from gives up its block's lines.
        let taken = (plan.added.iter().filter_map(|added| added.takes))
            .chain(plan.changed.iter().filter_map(|changed| changed.takes))
            .filter_map(|who| match who {
                Who::Old(at) => Some(items[at].end.get()),
                Who::New(_) => None,
            });
        let written = (plan.added.iter().map(|added| added.marker))
            .chain(plan.changed.iter().filter_map(|changed| changed.marker))
            .chain(plan.opened.iter().copied())
            .map(ByteOffset::get);
        // A result offset past the hunks lies `by` past its old one; the hunks' lines are read anyway.
        let back = |at: usize| {
            at.checked_sub(last.saturating_add_signed(by))
                .map(|past| last + past)
        };
        let reached = named
            .clone()
            .chain(taken)
            .chain(written.clone().filter_map(back));
        let starts = named
            .map(|at| line_start(old.text, at))
            .chain(written.map(|at| line_start(new.text, at)));
        Self {
            start: starts.min().unwrap_or(usize::MAX),
            last: reached.max().unwrap_or(0),
        }
    }
}

/// Whether a definition starts in `span`.
fn defines(doc: Doc<'_>, span: &Range<usize>) -> bool {
    let leaves = &doc.markdown.structure.leaves;
    let from = leaves.partition_point(|leaf| leaf.range.start.get() < span.start);
    leaves[from..]
        .iter()
        .take_while(|leaf| leaf.range.start.get() < span.end)
        .any(|leaf| leaf.kind == LeafKind::Definition)
}

/// One parse's entries, read at the lines where the window's end is sought.
struct Side<'a> {
    doc: Doc<'a>,
    leaves: Leaves<'a>,
    gutters: Below<'a, Gutter>,
    items: Below<'a, Item>,
    quotes: Below<'a, ByteOffset>,
}

impl<'a> Side<'a> {
    fn new(doc: Doc<'a>, from: usize) -> Self {
        let markdown = doc.markdown;
        Self {
            doc,
            leaves: Leaves::new(doc, from),
            gutters: Below::new(&markdown.gutters, |gutter| gutter.range.start.get(), from),
            items: Below::new(&markdown.structure.items, |item| item.marker.get(), from),
            quotes: Below::new(&markdown.structure.quotes, |quote| quote.get(), from),
        }
    }

    /// Where on `line` the leaf that holds its text starts, and its kind; `None` when a leaf from
    /// above runs into the line, or none reaches it.
    fn leaf(&mut self, line: &Range<usize>) -> Option<(usize, LeafKind)> {
        let leaf = self.leaves.at(line.start, line.end)?;
        let at = leaf.range.start.get().checked_sub(line.start)?;
        Some((at, leaf.kind))
    }

    /// The leading quotes that hold the line starting at `line`.
    fn depth(&mut self, line: usize) -> usize {
        let gutter = self.gutters.first_from(line);
        gutter
            .filter(|gutter| gutter.range.start.get() == line)
            .map_or(0, |gutter| gutter.depth)
    }

    /// The innermost item that holds the line starting at `line`; its ancestors hold it too.
    fn holding(&mut self, line: usize) -> Option<usize> {
        let items = &self.doc.markdown.structure.items;
        let mut at = self.items.at(line).checked_sub(1)?;
        while items[at].end.get() <= line {
            at = items[at].parent()?;
        }
        Some(at)
    }

    /// Whether no quote opens inside `outer`, the outermost item that holds the line starting at
    /// `line`, before that line: such a quote may hold the line, and no gutter counts it.
    fn unquoted(&mut self, line: usize, outer: Option<usize>) -> bool {
        let structure = &self.doc.markdown.structure;
        let before = self.quotes.at(line);
        let last = before.checked_sub(1).map(|at| structure.quotes[at].get());
        outer.is_none_or(|outer| last.is_none_or(|last| last < structure.items[outer].marker.get()))
    }

    fn item(&self, at: usize) -> &'a Item {
        &self.doc.markdown.structure.items[at]
    }
}

/// The search for the window's end: the first line past which both parses read alike.
struct Sync<'a> {
    hunks: &'a [Hunk],
    plan: &'a Plan,
    old: Side<'a>,
    new: Side<'a>,
    by: isize,
}

impl Sync<'_> {
    /// Whether both parses start the same leaf on the old line `line`, past every hunk, in the
    /// same containers: past it, the same text then reads the same (D10, the narrowing).
    fn holds_at(&mut self, line: &Range<usize>) -> bool {
        let moved =
            line.start.saturating_add_signed(self.by)..line.end.saturating_add_signed(self.by);
        let leaf = self.old.leaf(line);
        leaf.is_some()
            && leaf == self.new.leaf(&moved)
            && self.old.depth(line.start) == self.new.depth(moved.start)
            && self.containers(line.start, moved.start)
    }

    /// Whether the items that hold the old line starting at `line` are, by the plan, those that
    /// hold the result's starting at `moved`, each as wide and of its list's kind, and in no
    /// quote of their own.
    fn containers(&mut self, line: usize, moved: usize) -> bool {
        let (mut was, mut is) = (self.old.holding(line), self.new.holding(moved));
        let mut outer = (None, None);
        while was.is_some() || is.is_some() {
            let (Some(old), Some(new)) = (was, is) else {
                return false;
            };
            if !self.same(old, new) {
                return false;
            }
            outer = (Some(old), Some(new));
            (was, is) = (self.old.item(old).parent(), self.new.item(new).parent());
        }
        self.old.unquoted(line, outer.0) && self.new.unquoted(moved, outer.1)
    }

    /// Whether result item `new` opens where the plan means old item `old` to, with its content
    /// column past its quote part and its list's kind.
    fn same(&self, old: usize, new: usize) -> bool {
        let (was, is) = (self.old.doc, self.new.doc);
        let marker = self.old.item(old).marker.get();
        let planned = self
            .plan
            .marker_of(self.hunks, old, marker, |at| mapped(self.hunks, at));
        let kind = |doc: Doc<'_>, item: &Item| Kind::at(doc.text, item.marker.get()).byte();
        self.plan.removal(old).is_none()
            && planned == Some(self.new.item(new).marker.get())
            && past_quotes(was, old) == past_quotes(is, new)
            && kind(was, self.old.item(old)) == kind(is, self.new.item(new))
    }
}

/// Item `at`'s content column on its marker line, counted from the end of that line's quote part.
/// pulldown-cmark holds a line in an item by the item's indent past its parent's content, so two
/// chains of items hold the same lines below when each item's column past its quote part is the
/// same (D10, the narrowing).
fn past_quotes(doc: Doc<'_>, at: usize) -> usize {
    let (text, bytes) = (doc.text, doc.text.as_bytes());
    let marker = doc.markdown.structure.items[at].marker.get();
    let line = line_start(text, marker);
    let read = doc.marker(at);
    let rest = &text[read.end..line_end(text, marker)];
    // Past a marker and blanks alone, the content starts one column past it (`CommonMark` 5.2).
    let content = if blanks(rest) == rest.len() {
        column_after(0, &bytes[line..read.end]) + 1
    } else {
        read.content_column
    };
    content - quote_part_end(bytes, line..marker)
}

/// The column where pulldown-cmark's scan of the quote markers in `prefix`, a line's start to an
/// item's marker, ends. Each `>` takes one column of the blank past it, a tab's included. A
/// continued quote's three columns before its `>` can end inside a tab: the `>` still matches, and
/// the rest of that tab stands for the column it takes.
fn quote_part_end(bytes: &[u8], prefix: Range<usize>) -> usize {
    let quotes = bytes[prefix.clone()].iter().enumerate();
    let quotes = quotes.filter_map(|(at, &byte)| (byte == b'>').then_some(prefix.start + at));
    let (end, ..) = quotes.fold((0, 0, prefix.start), |(end, column, from), quote| {
        let column = column_after(column, &bytes[from..quote]);
        let end = match (column - end).checked_sub(3) {
            Some(left @ 1..) => column + 2 - left,
            _ => column + 1 + usize::from(is_blank(bytes[quote + 1])),
        };
        (end, column, quote)
    });
    end
}

#[cfg(test)]
mod tests;
