//! `⇥` and `⇧⇥`: indent and outdent the items a selection touches, each with its block (list
//! editing spec, D4, D7, D8).

use std::iter;
use std::ops::Range;

use inkra_text::ByteOffset;

use super::check::{Candidate, Place, Who, first_holding};
use super::plans::Batch;
use super::{Doc, Empty, ItemEdit, Kind, Line};
use crate::Markdown;
use crate::cycle::cycled_lines;
use crate::items::columns::Indent;
use crate::spans::line_start;

/// What `⇥` does on the items `selection` touches, or `None` when it touches none. Its caret is the
/// selection's end: the app maps the selection (D9).
#[must_use]
pub fn indent_items(
    text: &str,
    markdown: &Markdown,
    selection: Range<ByteOffset>,
) -> Option<ItemEdit> {
    judged(Doc { text, markdown }, selection, |doc, touched, batch| {
        // An empty fallback item's marker already sits where a child's parses once text arrives (D8).
        for run in touched.runs(doc) {
            indent_run(doc, run, batch);
        }
    })
}

/// What `⇧⇥` does on the items `selection` touches, as `indent_items` returns it.
#[must_use]
pub fn outdent_items(
    text: &str,
    markdown: &Markdown,
    selection: Range<ByteOffset>,
) -> Option<ItemEdit> {
    judged(Doc { text, markdown }, selection, |doc, touched, batch| {
        let mut beside = None;
        for run in touched.runs(doc) {
            let (next, moved) = outdent_run(doc, run, &touched.items, beside, batch);
            // `↩`'s exit shares the run and marks none (D10, condition 1).
            mark_empty(doc, moved, batch);
            beside = next;
        }
        for (line, empty) in &touched.fallbacks {
            outdent_fallback(line, empty, batch);
        }
    })
}

/// The batch `write` builds on what `selection` touches, as one candidate: nothing when no item
/// moves, which parses nothing, or when the judge refuses it, so no run moves alone (D4, D10).
fn judged<'a>(
    doc: Doc<'a>,
    selection: Range<ByteOffset>,
    write: impl FnOnce(Doc<'a>, &Touched<'a>, &mut Batch),
) -> Option<ItemEdit> {
    let touched = Touched::read(doc, &selection)?;
    let mut batch = Batch::default();
    write(doc, &touched, &mut batch);
    let (hunks, plan) = batch.written(doc);
    if hunks.is_empty() {
        return Some(ItemEdit::Nothing);
    }
    let caret = selection.end;
    let candidate = Candidate { hunks, caret, plan };
    Some(first_holding(doc, [candidate]).map_or(ItemEdit::Nothing, ItemEdit::Edit))
}

/// What the lines a selection touches give, by `⌘L`'s rule: each its caret item, or an empty
/// fallback item; none on a code line. An item moves with a touched ancestor only (D4, D8).
struct Touched<'a> {
    /// In document order.
    items: Vec<usize>,
    fallbacks: Vec<(Line<'a>, Empty)>,
}

impl<'a> Touched<'a> {
    fn read(doc: Doc<'a>, selection: &Range<ByteOffset>) -> Option<Self> {
        let mut items = Vec::new();
        let mut fallbacks = Vec::new();
        for range in cycled_lines(doc.text, &doc.markdown.structure.skipped, selection) {
            let line = doc.line(range);
            if let Some(item) = line.item() {
                items.push(item);
                continue;
            }
            if line.in_code() {
                continue;
            }
            match line.empty_fallback() {
                Some(empty) => fallbacks.push((line, empty)),
                None => items.extend(line.holder()),
            }
        }
        if items.is_empty() && fallbacks.is_empty() {
            return None;
        }
        items.sort_unstable();
        items.dedup();
        let structure = &doc.markdown.structure;
        let touched = items.clone();
        let moves_with = |at: Option<usize>| {
            iter::successors(at, |&at| structure.items[at].parent())
                .any(|at| touched.binary_search(&at).is_ok())
        };
        items.retain(|&at| !moves_with(structure.items[at].parent()));
        fallbacks.retain(|(line, _)| !moves_with(line.holder()));
        Some(Self { items, fallbacks })
    }

    /// Its items in runs of consecutive siblings.
    fn runs(&self, doc: Doc<'_>) -> impl Iterator<Item = &[usize]> {
        self.items
            .chunk_by(move |&above, &below| doc.next_sibling(above) == Some(below))
    }
}

/// `⇥` on a run: its first item's previous sibling becomes its parent. Its markers land on that
/// sibling's content indent, and join the list its last child ends its block with (D4). An empty
/// sibling above a blank line ends there and holds no child, so nothing moves (owner decision).
/// An empty item may read as no item under its new parent until text arrives (D8).
fn indent_run(doc: Doc<'_>, run: &[usize], batch: &mut Batch) {
    let Some(parent) = doc
        .previous_sibling(run[0])
        .filter(|&above| !ends_at_blank(doc, above))
    else {
        return;
    };
    let target = doc.content_indent(parent);
    let items = &doc.markdown.structure.items;
    let joined = joined_child(doc, parent, items[parent].end.get());
    let kind = joined.map(|child| Kind::at(doc.text, items[child].marker.get()));
    // The run follows the child it joins, or the item an earlier run moved that child under.
    let mut previous = joined.map(|child| batch.parent_of(child).unwrap_or(Who::Old(child)));
    let parent = Some(Who::Old(parent));
    for (step, &at) in (0..).zip(run) {
        let marker = Kind::at(doc.text, items[at].marker.get()).moved(kind, step);
        shift_item(doc, at, target, marker, batch);
        batch.place(at, Place { parent, previous }, None);
        mark_empty(doc, at..block_end(doc, items[at].end.get()), batch);
        previous = Some(Who::Old(at));
    }
}

/// The index past the items whose markers stand before byte `end`.
pub(super) fn block_end(doc: Doc<'_>, end: usize) -> usize {
    let items = &doc.markdown.structure.items;
    items.partition_point(|item| item.marker.get() < end)
}

/// Marks each empty item of `items`, which the batch moves or whose ancestor it removes, transient:
/// the edit can leave it under a paragraph, where it reads as no item until text arrives (D8).
pub(super) fn mark_empty(doc: Doc<'_>, items: Range<usize>, batch: &mut Batch) {
    for at in items.filter(|&at| empty_line(doc, at).is_some()) {
        batch.transient(at);
    }
}

/// Item `at`'s marker line, when it holds no text past its item part.
pub(super) fn empty_line(doc: Doc<'_>, at: usize) -> Option<Line<'_>> {
    let line = doc.line_at(doc.markdown.structure.items[at].marker.get());
    (line.item() == Some(at) && line.is_blank_past(line.text_start())).then_some(line)
}

/// Whether item `at` is empty and a blank line follows its marker line: its block ends there.
fn ends_at_blank(doc: Doc<'_>, at: usize) -> bool {
    empty_line(doc, at)
        .is_some_and(|line| line.below().next().is_some_and(|below| below.is_blank()))
}

/// The child `holder`'s block ends with, when only blank lines follow its block up to `until`, so
/// items placed there join its list (R1). A list inside a quote they are not in is none they join.
fn joined_child(doc: Doc<'_>, holder: usize, until: usize) -> Option<usize> {
    let child = doc.last_child(holder)?;
    let end = doc.markdown.structure.items[child].end.get();
    let blank_after = || {
        doc.line_at(end)
            .below()
            .take_while(|line| line.range.start < until)
            .all(|line| line.is_blank())
    };
    (doc.is_gutter_item(child) && blank_after()).then_some(child)
}

/// `joined_child` when it shares `first`'s kind: the list `first` opens goes on into its list
/// (R1).
pub(super) fn joined_list(
    doc: Doc<'_>,
    holder: usize,
    until: usize,
    first: usize,
) -> Option<usize> {
    let kind = |at: usize| Kind::at(doc.text, doc.markdown.structure.items[at].marker.get()).byte();
    joined_child(doc, holder, until).filter(|&child| kind(child) == kind(first))
}

/// Where a run outdented: beside which parent, its last item, and the step its numbers reached.
#[derive(Clone, Copy)]
pub(super) struct Beside {
    parent: usize,
    last: usize,
    step: u64,
}

/// `⇧⇥` on a run: its items become siblings of their parent in place, with its kind. The rest of
/// the parent's block follows the last one at its content column, and the siblings there become
/// its children (D4). A later touched sibling moves on its own, so the rest stops at its block.
/// `before` is where the run before outdented, which this run follows beside the same parent;
/// returns where this one did, and the items it moves, the rest of the block's included.
pub(super) fn outdent_run(
    doc: Doc<'_>,
    run: &[usize],
    touched: &[usize],
    before: Option<Beside>,
    batch: &mut Batch,
) -> (Option<Beside>, Range<usize>) {
    let items = &doc.markdown.structure.items;
    let Some(parent) = items[run[0]].parent() else {
        return (None, 0..0);
    };
    let marker = |at: usize| items[at].marker.get();
    // On its parent's marker line, an item has no blanks of its own to cut (amendment 1).
    if line_start(doc.text, marker(run[0])) == line_start(doc.text, marker(parent)) {
        return (before, 0..0);
    }
    let target = doc.marker_indent(parent);
    let kind = Kind::at(doc.text, marker(parent));
    let before = before.filter(|before| before.parent == parent);
    let mut step = before.map_or(1, |before| before.step);
    let mut previous = Who::Old(before.map_or(parent, |before| before.last));
    let grandparent = items[parent].parent().map(Who::Old);
    let last = run[run.len() - 1];
    let mut content = target;
    for &at in run {
        content = shift_item(doc, at, target, (kind, step), batch);
        let place = Place {
            parent: grandparent,
            previous: Some(previous),
        };
        batch.place(at, place, (at == last).then_some(Who::Old(parent)));
        previous = Who::Old(at);
        step += 1;
    }
    let by = content - doc.content_indent(parent);
    let next = touched
        .iter()
        .copied()
        .find(|&at| at > last && items[at].parent() == Some(parent));
    let end = next.map_or(items[parent].end.get(), |at| {
        line_start(doc.text, marker(at))
    });
    let rest = doc
        .line_at(items[last].end.get())
        .below()
        .take_while(|line| line.range.start < end);
    batch.lines(rest, by);
    // Its siblings below, or a child list of the parent right below it (amendment 3); a list
    // inside a quote that opens in the parent moves with the rest, as its lines do.
    let below = items.partition_point(|item| item.marker.get() < items[last].end.get());
    let adopted = items.get(below).is_some_and(|item| {
        let line = line_start(doc.text, item.marker.get());
        item.parent() == Some(parent)
            && doc.is_gutter_item(below)
            && (item.list() == items[last].list() || !doc.line_at(line - 1).is_blank())
    });
    if adopted {
        let siblings = below..next.unwrap_or(items.len());
        let until = line_start(doc.text, items[below].marker.get());
        let joined = joined_list(doc, last, until, below);
        adopt(doc, siblings, (Some(last), joined), (content, by), batch);
    }
    (
        Some(Beside { parent, last, step }),
        run[0]..block_end(doc, end),
    )
}

/// The list from `siblings.start` on, before `siblings.end`, which the rest of its old block moved
/// by `by`, its markers now meant at `target` under `parent`, after `joined` when it goes on that
/// child's list: it keeps its kind, and an ordered run renumbers while its numbers ran in sequence,
/// as `Kind::moved` gives them (D4, D5, D6).
pub(super) fn adopt(
    doc: Doc<'_>,
    siblings: Range<usize>,
    (parent, joined): (Option<usize>, Option<usize>),
    (target, by): (Indent, isize),
    batch: &mut Batch,
) {
    let items = &doc.markdown.structure.items;
    let mut sibling = Some(siblings.start);
    let mut next = None;
    let kind = |at: usize| Kind::at(doc.text, items[at].marker.get());
    let mut previous = joined.map(Who::Old);
    for step in 0.. {
        let Some(at) = sibling.filter(|at| siblings.contains(at)) else {
            return;
        };
        let Kind::Number { value, .. } = kind(at) else {
            return;
        };
        if next.is_some_and(|next| value != next) {
            return;
        }
        next = Some(value + 1);
        let start = line_start(doc.text, items[at].marker.get());
        batch.line(start, (target - doc.marker_indent(at)) - by);
        let marker = kind(at).moved(joined.map(kind), step);
        let (_, shift) = rewrite(doc, at, target, marker, batch);
        batch.lines(doc.line_at(start).held(at), shift - by);
        let parent = parent.map(Who::Old);
        batch.renumber(at, Place { parent, previous });
        previous = Some(Who::Old(at));
        sibling = doc.next_sibling(at);
    }
}

/// `⇧⇥` on an empty fallback item: it outdents to its holder's marker indent, with its holder's
/// kind, and the rest of its holder's block takes the move of its content; with no holder, it
/// stays (D7, D8).
pub(super) fn outdent_fallback(line: &Line<'_>, empty: &Empty, batch: &mut Batch) {
    let doc = line.doc;
    let Some(holder) = line.holder() else {
        return;
    };
    let target = doc.marker_indent(holder);
    batch.line(
        line.range.start,
        -(line.indent(empty.marker) - target).max(0),
    );
    let end = doc.markdown.structure.items[holder].end.get();
    let marker = (
        Kind::at(doc.text, doc.markdown.structure.items[holder].marker.get()),
        1,
    );
    // An empty marker line's content starts one past its marker (`CommonMark` 5.2).
    let content = line.content_at(target, marker, " ");
    let rest = line.below().take_while(|below| below.range.start < end);
    batch.lines(rest, content - doc.content_indent(holder));
    batch.marker(doc.text, empty.marker, marker.0.nth(marker.1));
    batch.fallback(holder, empty.marker);
}

/// Item `at` moved with its block to `target`, its marker rewritten as `marker`; its other lines
/// take the move of its content (D7). Returns its new content indent.
fn shift_item(
    doc: Doc<'_>,
    at: usize,
    target: Indent,
    marker: (Kind, u64),
    batch: &mut Batch,
) -> Indent {
    let (content, shift) = rewrite(doc, at, target, marker, batch);
    let line = doc.line_at(doc.markdown.structure.items[at].marker.get());
    batch.line(line.range.start, target - doc.marker_indent(at));
    batch.lines(line.held(at), shift);
    content
}

/// Item `at`'s marker rewritten as `marker` on its line moved to `target`: its new content indent,
/// and how far that moved. The blanks after it count from its new end, so a tab there reads anew.
fn rewrite(
    doc: Doc<'_>,
    at: usize,
    target: Indent,
    marker: (Kind, u64),
    batch: &mut Batch,
) -> (Indent, isize) {
    let at_marker = doc.markdown.structure.items[at].marker.get();
    let blanks = &doc.text[doc.marker(at).blanks];
    let content = doc.line_at(at_marker).content_at(target, marker, blanks);
    batch.marker(doc.text, at_marker, marker.0.nth(marker.1));
    (content, content - doc.content_indent(at))
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod refusals;

#[cfg(test)]
mod properties;

#[cfg(test)]
mod selections;
