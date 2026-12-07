//! `⌫` at a marker line's text start: one step of list markup goes, and the item's lines go where
//! its text goes (list editing spec, D5, D7, D8).

use inkra_text::ByteOffset;

use super::check::{Candidate, Place, Plan, Who, first_holding};
use super::indent::{block_end, empty_line, joined_list, mark_empty};
use super::plans::Batch;
use super::renumber::{Pad, Start, walk};
use super::{Doc, Kind, Line, ListEdit, hunk};
use crate::Markdown;
use crate::items::columns::{Indent, Written};
use crate::spans::line_start;

/// The edit `⌫` makes at `caret`, or `None` for the plain key: no rule applies, or no candidate
/// holds (D5, D10). A selection and marked text take the plain key from the caller.
#[must_use]
pub fn remove_markup(text: &str, markdown: &Markdown, caret: ByteOffset) -> Option<ListEdit> {
    let caret = caret.get();
    let doc = Doc { text, markdown };
    let line = doc.line_at(caret);
    let Some(item) = line.item() else {
        // An empty fallback item's line goes, as rule 1's first candidate (D8).
        if line.in_code() {
            return None;
        }
        let empty = line.empty_fallback()?;
        if caret != empty.text_start {
            return None;
        }
        let mut batch = Batch::default();
        // The item right below may turn into an underline or text, or stay an item (D8).
        if let Some(below) = line.below().next().and_then(|below| below.item()) {
            mark_empty(doc, below..below + 1, &mut batch);
        }
        return first_holding(doc, [line_goes(&line, batch)]);
    };
    if caret != line.text_start() {
        return None;
    }
    if line.is_blank_past(caret) {
        return empty_marker_line(&line, item);
    }
    let marker = markdown.structure.items[item].marker.get();
    if let Some(task) = markdown.task_at(ByteOffset::new(line.range.start)) {
        // Text follows the box, so a blank does too (rule 2).
        let gone = task.checkbox.start.get()..task.checkbox.end.get() + 1;
        let hunks = vec![hunk(gone, String::new())];
        return first_holding(doc, [Candidate::new(hunks, caret, Plan::default())]);
    }
    // Rule 3: the text joins the previous sibling at its content column, or with none stays at
    // the marker's column, under the parent.
    let heir = heir(doc, item);
    let to = match heir {
        Some(Heir::Sibling(above)) => doc.content_indent(above),
        Some(Heir::Parent(_)) | None => doc.marker_indent(item),
    };
    let mut spaces = Written::past_lead(line.gutter, text, marker);
    spaces.pad_to(to);
    let mut batch = hand_over(&line, item, (heir, to));
    restart_child_list(&line, item, (heir, to), &mut batch);
    batch.hunk(hunk(marker..caret, spaces.into_string()));
    let (hunks, plan) = batch.written(doc);
    first_holding(doc, [Candidate::new(hunks, caret, plan)])
}

/// Rule 1: an empty marker line goes, its held lines to the item above. On its parent's marker
/// line, its marker alone goes, its lines to the parent (L2 amendment 1).
fn empty_marker_line(line: &Line<'_>, item: usize) -> Option<ListEdit> {
    let doc = line.doc;
    let items = &doc.markdown.structure.items;
    let marker = items[item].marker.get();
    let parent = items[item].parent();
    if let Some(parent) = parent
        .filter(|&parent| line_start(doc.text, items[parent].marker.get()) == line.range.start)
    {
        // The parent's marker line is left blank past its marker, so its content starts one past.
        let kind = (Kind::at(doc.text, items[parent].marker.get()), 0);
        let to = line.content_at(doc.marker_indent(parent), kind, " ");
        let mut batch = hand_over(line, item, (Some(Heir::Parent(parent)), to));
        batch.hunk(hunk(marker..line.range.end, String::new()));
        let (hunks, plan) = batch.written(doc);
        return first_holding(doc, [Candidate::new(hunks, marker, plan)]);
    }
    let heir = heir(doc, item);
    let to = heir.map_or_else(
        || doc.marker_indent(item),
        |heir| doc.content_indent(heir.item()),
    );
    let first = line.range.start == 0;
    let goes = std::iter::once_with(|| {
        // On a note's first line its held lines take no shift.
        let to = if first { doc.content_indent(item) } else { to };
        let mut batch = hand_over(line, item, (heir, to));
        if !line_above_is_blank(line) {
            restart_child_list(line, item, (heir, to), &mut batch);
        }
        line_goes(line, batch)
    });
    // The line stays blank, so a lazy line below cannot continue the paragraph above.
    let blank = std::iter::once_with(|| {
        let mut batch = hand_over(line, item, (heir, to));
        let start = line.quote_end();
        batch.hunk(hunk(start..line.range.end, String::new()));
        let (hunks, plan) = batch.written(doc);
        Candidate::new(hunks, start, plan)
    });
    first_holding(doc, goes.chain(blank))
}

/// `line` deleted with the `\n` before it, so the caret lands at the line above's end; on a note's
/// first line, its item part alone, past its quote part.
fn line_goes(line: &Line<'_>, mut batch: Batch) -> Candidate {
    let gone = match line.range.start.checked_sub(1) {
        Some(newline) => newline..line.range.end,
        None => line.quote_end()..line.range.end,
    };
    let caret = gone.start;
    batch.hunk(hunk(gone, String::new()));
    let (hunks, plan) = batch.written(line.doc);
    Candidate::new(hunks, caret, plan)
}

/// Whether the line above `line` holds nothing past its quote part, or `line` is the first.
fn line_above_is_blank(line: &Line<'_>) -> bool {
    line.range
        .start
        .checked_sub(1)
        .is_none_or(|end| line.doc.line_at(end).is_blank())
}

/// Who takes a removed item's lines (D5).
#[derive(Clone, Copy)]
enum Heir {
    Sibling(usize),
    Parent(usize),
}

impl Heir {
    fn item(self) -> usize {
        match self {
            Self::Sibling(at) | Self::Parent(at) => at,
        }
    }
}

/// `item`'s previous sibling, else its parent.
fn heir(doc: Doc<'_>, item: usize) -> Option<Heir> {
    let parent = || {
        doc.markdown.structure.items[item]
            .parent()
            .map(Heir::Parent)
    };
    doc.previous_sibling(item)
        .map(Heir::Sibling)
        .or_else(parent)
}

/// Item `item` removed, `heir` taking its held lines at the indent `to`, its empty descendants
/// transient (D5, D7, D8).
fn hand_over(line: &Line<'_>, item: usize, (heir, to): (Option<Heir>, Indent)) -> Batch {
    let doc = line.doc;
    let items = &doc.markdown.structure.items;
    let mut batch = Batch::default();
    batch.remove(item, heir.map(Heir::item));
    batch.lines(line.held(item), to - doc.content_indent(item));
    let block = block_end(doc, items[item].end.get());
    mark_empty(doc, item + 1..block, &mut batch);
    batch
}

/// A child list right below `item`'s marker line that does not go on a list of the heir's
/// restarts at `1`: it now follows text, which a list past `1` cannot interrupt. An empty first
/// child keeps its number: it reads as text there anyway (D5, D8).
fn restart_child_list(
    line: &Line<'_>,
    item: usize,
    (heir, to): (Option<Heir>, Indent),
    batch: &mut Batch,
) {
    let doc = line.doc;
    let items = &doc.markdown.structure.items;
    let below = line.below().next().map(|below| below.range.start);
    let child = item + 1;
    let right_below = items.get(child).is_some_and(|first| {
        first.parent() == Some(item)
            && Some(line_start(doc.text, first.marker.get())) == below
            && doc.is_gutter_item(child)
            && empty_line(doc, child).is_none()
    });
    if right_below && !joins_heirs_list(doc, heir, item, child) {
        let block = block_end(doc, items[item].end.get());
        let by = to - doc.content_indent(item);
        let start = Start {
            first: child,
            marker: Kind::at(doc.text, items[child].marker.get()).moved(None, 0),
            place: Place {
                parent: heir.map(|heir| Who::Old(heir.item())),
                previous: None,
            },
            after: None,
            pad: Pad::Run,
        };
        walk(doc, start, block, Some((to, by)), batch);
    }
}

/// Whether the child list starting at `child` goes on the list the heir's block ends with: the
/// previous sibling's last child list, of one kind, with only blank lines between.
fn joins_heirs_list(doc: Doc<'_>, heir: Option<Heir>, item: usize, child: usize) -> bool {
    let Some(Heir::Sibling(heir)) = heir else {
        return false;
    };
    let until = line_start(doc.text, doc.markdown.structure.items[item].marker.get());
    joined_list(doc, heir, until, child).is_some()
}

#[cfg(test)]
mod properties;
#[cfg(test)]
mod refusals;
#[cfg(test)]
pub(super) mod tests;
