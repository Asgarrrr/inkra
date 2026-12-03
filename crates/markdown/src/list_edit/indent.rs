//! `⇥` and `⇧⇥`: indent and outdent the items a selection touches, each with its block (list
//! editing spec, D4, D7, D8).

use std::iter;
use std::ops::Range;

use inkra_text::ByteOffset;

use super::check::spliced;
use super::shift::Moves;
use super::{Doc, Empty, Kind, Line, ListEdit};
use crate::cycle::cycled_lines;
use crate::gutters::Indent;
use crate::spans::line_start;
use crate::{Markdown, parse};

/// The edit `⇥` makes on the items `selection` touches, or `None` when it touches none; with no
/// hunks, none can move. Its caret is the selection's end: the app maps the selection (D9).
#[must_use]
pub fn indent_items(
    text: &str,
    markdown: &Markdown,
    selection: Range<ByteOffset>,
) -> Option<ListEdit> {
    // An empty fallback item's marker already sits where a child's parses once text arrives (D8).
    edit(Doc { text, markdown }, selection, |doc, touched, moves| {
        for run in touched.runs(doc) {
            indent_run(doc, run, moves);
        }
    })
}

/// The edit `⇧⇥` makes on the items `selection` touches, as `indent_items` returns it.
#[must_use]
pub fn outdent_items(
    text: &str,
    markdown: &Markdown,
    selection: Range<ByteOffset>,
) -> Option<ListEdit> {
    edit(Doc { text, markdown }, selection, |doc, touched, moves| {
        let mut counted = None;
        for run in touched.runs(doc) {
            counted = outdent_run(doc, run, &touched.items, counted, moves);
        }
        for (line, empty) in &touched.fallbacks {
            outdent_fallback(line, empty, moves);
        }
    })
}

/// The moves `command` makes on what `selection` touches, as one edit.
fn edit<'a>(
    doc: Doc<'a>,
    selection: Range<ByteOffset>,
    command: impl FnOnce(Doc<'a>, &Touched<'a>, &mut Moves),
) -> Option<ListEdit> {
    let touched = Touched::read(doc, &selection)?;
    let mut moves = Moves::default();
    command(doc, &touched, &mut moves);
    let hunks = moves.hunks(doc);
    // Until J2 judges them, `⇥` and `⇧⇥` parse their result unchecked, so the app seeds it.
    let parsed = if hunks.is_empty() {
        Markdown::default()
    } else {
        parse(&spliced(doc.text, &hunks).0)
    };
    Some(ListEdit {
        hunks,
        caret: selection.end,
        parsed,
    })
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
fn indent_run(doc: Doc<'_>, run: &[usize], moves: &mut Moves) {
    let Some(parent) = doc
        .previous_sibling(run[0])
        .filter(|&above| !ends_at_blank(doc, above))
    else {
        return;
    };
    let target = doc.content_indent(parent);
    let items = &doc.markdown.structure.items;
    let joined = doc
        .last_child(parent)
        // A list inside a quote the run is not in is no list it can join.
        .filter(|&child| doc.is_gutter_item(child) && ends_block(doc, child, parent))
        .map(|child| Kind::at(doc.text, items[child].marker.get()));
    for (step, &at) in (0..).zip(run) {
        let marker = match (joined, Kind::at(doc.text, items[at].marker.get())) {
            (Some(kind), _) => kind.nth(step + 1),
            // A list that starts past 1 cannot interrupt its new parent's paragraph.
            (None, Kind::Number { delimiter, .. }) => Kind::first(delimiter).nth(step),
            (None, kind @ Kind::Bullet(_)) => kind.nth(0),
        };
        shift_item(doc, at, target, marker, moves);
    }
}

/// Whether item `at` is empty and a blank line follows its marker line: its block ends there.
fn ends_at_blank(doc: Doc<'_>, at: usize) -> bool {
    let line = doc.line_at(doc.markdown.structure.items[at].marker.get());
    line.item() == Some(at)
        && line.is_blank_past(line.text_start())
        && line.below().next().is_some_and(|below| below.is_blank())
}

/// Whether only blank lines follow `child`'s block in `parent`'s, so a run placed after it joins
/// `child`'s list.
fn ends_block(doc: Doc<'_>, child: usize, parent: usize) -> bool {
    let items = &doc.markdown.structure.items;
    let end = items[parent].end.get();
    doc.line_at(items[child].end.get())
        .below()
        .take_while(|line| line.range.start < end)
        .all(|line| line.is_blank())
}

/// `⇧⇥` on a run: its items become siblings of their parent in place, with its kind. The rest of
/// the parent's block follows the last one at its content column, and the siblings there become
/// its children (D4). A later touched sibling moves on its own, so the rest stops at its block.
/// `counted` is the parent the run before outdented beside and the step it reached; returns this
/// run's.
pub(super) fn outdent_run(
    doc: Doc<'_>,
    run: &[usize],
    touched: &[usize],
    counted: Option<(usize, u64)>,
    moves: &mut Moves,
) -> Option<(usize, u64)> {
    let items = &doc.markdown.structure.items;
    let parent = items[run[0]].parent()?;
    let marker = |at: usize| items[at].marker.get();
    // On its parent's marker line, an item has no blanks of its own to cut (amendment 1).
    if line_start(doc.text, marker(run[0])) == line_start(doc.text, marker(parent)) {
        return counted;
    }
    let target = doc.marker_indent(parent);
    let kind = Kind::at(doc.text, marker(parent));
    let mut step = counted
        .filter(|&(at, _)| at == parent)
        .map_or(1, |(_, step)| step);
    let mut content = target;
    for &at in run {
        content = shift_item(doc, at, target, kind.nth(step), moves);
        step += 1;
    }
    let last = run[run.len() - 1];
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
    moves.lines(rest, by);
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
        adopt(doc, below..next.unwrap_or(items.len()), content, by, moves);
    }
    Some((parent, step))
}

/// The list from `siblings.start` on, before `siblings.end`, which the rest of its old parent's
/// block moved by `by`, its markers now meant at `target`: it keeps its kind, and an ordered run
/// renumbers from 1 while its numbers ran in sequence, since a list that starts past 1 cannot
/// interrupt the paragraph of the item now above it (D4, D6).
fn adopt(doc: Doc<'_>, siblings: Range<usize>, target: Indent, by: isize, moves: &mut Moves) {
    let items = &doc.markdown.structure.items;
    let mut sibling = Some(siblings.start);
    let mut next = None;
    for step in 0.. {
        let Some(at) = sibling.filter(|at| siblings.contains(at)) else {
            return;
        };
        let Kind::Number {
            value, delimiter, ..
        } = Kind::at(doc.text, items[at].marker.get())
        else {
            return;
        };
        if next.is_some_and(|next| value != next) {
            return;
        }
        next = Some(value + 1);
        let start = line_start(doc.text, items[at].marker.get());
        moves.line(start, (target - doc.marker_indent(at)) - by);
        let (_, shift) = rewrite(doc, at, target, Kind::first(delimiter).nth(step), moves);
        moves.lines(doc.line_at(start).held(at), shift - by);
        sibling = doc.next_sibling(at);
    }
}

/// `⇧⇥` on an empty fallback item: it outdents to its holder's marker indent, with its holder's
/// kind, and the rest of its holder's block takes the move of its content; with no holder, it
/// stays (D7, D8).
pub(super) fn outdent_fallback(line: &Line<'_>, empty: &Empty, moves: &mut Moves) {
    let doc = line.doc;
    let Some(holder) = line.holder() else {
        return;
    };
    let target = doc.marker_indent(holder);
    moves.line(
        line.range.start,
        -(line.indent(empty.marker) - target).max(0),
    );
    let end = doc.markdown.structure.items[holder].end.get();
    let marker = Kind::at(doc.text, doc.markdown.structure.items[holder].marker.get()).nth(1);
    // An empty marker line's content starts one past its marker (`CommonMark` 5.2).
    let mut written = line.reopened();
    written.pad_to(target);
    let content = written.push_marker(&marker, " ");
    let rest = line.below().take_while(|below| below.range.start < end);
    moves.lines(rest, content - doc.content_indent(holder));
    moves.marker(doc.text, empty.marker, marker);
}

/// Item `at` moved with its block to `target`, its marker rewritten as `marker`; its other lines
/// take the move of its content (D7). Returns its new content indent.
fn shift_item(
    doc: Doc<'_>,
    at: usize,
    target: Indent,
    marker: String,
    moves: &mut Moves,
) -> Indent {
    let (content, shift) = rewrite(doc, at, target, marker, moves);
    let line = doc.line_at(doc.markdown.structure.items[at].marker.get());
    moves.line(line.range.start, target - doc.marker_indent(at));
    moves.lines(line.held(at), shift);
    content
}

/// Item `at`'s marker rewritten as `marker` on its line moved to `target`: its new content indent,
/// and how far that moved. The blanks after it count from its new end, so a tab there reads anew.
fn rewrite(
    doc: Doc<'_>,
    at: usize,
    target: Indent,
    marker: String,
    moves: &mut Moves,
) -> (Indent, isize) {
    let at_marker = doc.markdown.structure.items[at].marker.get();
    let mut written = doc.line_at(at_marker).reopened();
    written.pad_to(target);
    let content = written.push_marker(&marker, &doc.text[doc.marker(at).blanks]);
    moves.marker(doc.text, at_marker, marker);
    (content, content - doc.content_indent(at))
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod properties;

#[cfg(test)]
mod selections;
