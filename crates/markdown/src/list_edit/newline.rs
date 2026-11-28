//! `↩`: continue a list, a quote or an item's code, or leave an empty item (list editing spec, D2,
//! D3, D8).

use std::iter;
use std::num::NonZeroUsize;
use std::ops::Range;

use inkra_text::{ByteOffset, Hunk};

use super::check::{Candidate, Plan, first_holding};
use super::indent::{outdent_fallback, outdent_run};
use super::shift::{Moves, shifted};
use super::{Doc, Kind, Line, ListEdit, blanks, hunk, plans};
use crate::Markdown;
use crate::items::{Content, Marker, column_after};
use crate::spans::{line_start, touches};

/// The edit `↩` makes at `caret`, or `None` for the plain `\n`: no rule applies, or no candidate
/// holds (D2, D10). A selection and marked text take the plain key from the caller (rule 1).
#[must_use]
pub fn continue_list(text: &str, markdown: &Markdown, caret: ByteOffset) -> Option<ListEdit> {
    let caret = caret.get();
    let doc = Doc { text, markdown };
    let line = doc.line_at(caret);
    if opens_past(&line) || caret < line.text_start() {
        return None;
    }
    if let Some(item) = line.item() {
        return on_marker_line(&line, item, caret);
    }
    let holder = line.holder();
    let candidate = if line.in_code() {
        // A code line keeps its blanks before its leaf text start.
        let gutter = line.gutter?;
        let held = holder.map_or(0, |at| doc.content_column(at));
        let column = held.max(line.column(gutter.range.end.get()));
        split(&line, caret, column)
    } else if let Some(empty) = line.empty_fallback() {
        // Its line is a marker line: before its text start, the plain key (rule 9).
        if caret < empty.text_start {
            return None;
        }
        // Nested under a holder, it outdents as `⇧⇥` does (D3, D8).
        let Some(holder) = holder else {
            return first_holding(doc, [leave(&line, Plan::default())]);
        };
        let mut moves = Moves::default();
        outdent_fallback(&line, &empty, &mut moves);
        let hunks = moves.hunks(doc);
        let marker = plans::landing(&hunks, empty.marker);
        let plan = plans::outdented_fallback(doc, holder, line.range.start, marker);
        candidate(hunks, empty.text_start, plan)
    } else if let Some(at) = holder {
        split(&line, caret, doc.content_column(at))
    } else {
        let gutter = line.gutter?;
        match gutter.quotes.last() {
            // An empty quote line leaves its innermost quote; a lazy line is never empty.
            Some(&last) if gutter.quotes.len() == gutter.depth && line.is_blank() => {
                let hunks = vec![hunk(last.get()..line.range.end, String::new())];
                let plan = plans::exited(&line, &hunks);
                candidate(hunks, line.range.end, plan)
            }
            _ => split(&line, caret, 0),
        }
    };
    first_holding(doc, [candidate])
}

fn candidate(hunks: Vec<Hunk>, caret: usize, plan: Plan) -> Candidate {
    Candidate {
        hunks,
        caret: ByteOffset::new(caret),
        plan,
    }
}

/// Whether an item or a quote opens on the line at or past its text start (D2, rule 10).
fn opens_past(line: &Line<'_>) -> bool {
    let structure = &line.doc.markdown.structure;
    let past = line.text_start()..=line.range.end;
    touches(&structure.items, past.clone(), |item| {
        item.marker.get()..item.marker.get()
    }) || touches(&structure.quotes, past, |quote| quote.get()..quote.get())
}

/// Whether a code block opens on the line at or past its text start (D2, rule 3).
fn opens_code(line: &Line<'_>) -> bool {
    touches(
        &line.doc.markdown.code_blocks,
        line.text_start()..=line.range.end,
        |block| block.range.start.get()..block.range.start.get(),
    )
}

/// `↩` on a marker line at or past its text start (D2, rules 3, 5, 6 and 7).
fn on_marker_line(line: &Line<'_>, item: usize, caret: usize) -> Option<ListEdit> {
    let doc = line.doc;
    let typed_end = line.typed_end(caret);
    let candidate = if opens_code(line) {
        let prefix = line.container_prefix(doc.content_column(item));
        let hunks = vec![hunk(typed_end..caret, format!("\n{prefix}"))];
        candidate(hunks, caret, Plan::default())
    } else if typed_end > line.text_start()
        || line.is_blank_past(caret) && line.held(item).next().is_some()
    {
        // Past an item's text, or on an empty marker line that holds lines, the next sibling
        // (rule 6).
        continued(line, item, typed_end..caret)
    } else if !line.is_blank_past(caret) {
        // At the text start of an item with text, a sibling or a blank line goes above it (rule 7).
        let sibling = iter::once_with(|| sibling_above(line, item, caret));
        return first_holding(
            doc,
            sibling.chain(iter::once_with(|| blank_above(line, caret))),
        );
    } else {
        exit(line, item)
    };
    first_holding(doc, [candidate])
}

/// `↩` on an empty item that holds no line: it leaves its list at the top level, and outdents one
/// level when nested (D3).
fn exit(line: &Line<'_>, item: usize) -> Candidate {
    let doc = line.doc;
    let Some(parent) = doc.markdown.structure.items[item].parent() else {
        return leave(line, plans::removed(doc, item));
    };
    let marker = doc.markdown.structure.items[item].marker.get();
    // On its parent's marker line, it cannot outdent in place: its marker goes (amendment 1).
    if line_start(doc.text, doc.markdown.structure.items[parent].marker.get()) == line.range.start {
        let hunks = vec![hunk(marker..line.range.end, String::new())];
        return candidate(hunks, line.range.end, plans::removed(doc, item));
    }
    let mut moves = Moves::default();
    outdent_run(doc, &[item], &[item], None, &mut moves);
    let hunks = moves.hunks(doc);
    let plan = plans::outdented(doc, item, &hunks);
    candidate(hunks, line.text_start(), plan)
}

/// The next sibling, in place of `cut` and the blanks after it (D2, rule 6, D7).
fn continued(line: &Line<'_>, item: usize, cut: Range<usize>) -> Candidate {
    let doc = line.doc;
    let empty = line.is_blank_past(cut.end);
    let cut = cut.start..cut.end + blanks(&doc.text[cut.end..line.range.end]);
    let sibling = continuation(line, item, 1);
    let column = sibling.content_column;
    let shift = NonZeroUsize::new(column.saturating_sub(doc.content_column(item)));
    let mut held = line.held(item);
    let first = held.next();
    // An item begins with one blank line at most, so an empty new one goes past them.
    let landing = first
        .as_ref()
        .filter(|_| empty)
        .map_or(cut.end, |held| held.range.start - 1);
    let gone = (!cut.is_empty()).then(|| hunk(cut, String::new()));
    let written = usize::from(gone.is_some());
    let inserted = hunk(landing..landing, format!("\n{}", sibling.line));
    let mut hunks: Vec<_> = gone.into_iter().chain([inserted]).collect();
    // An empty new line opens no paragraph for a lazy line right below to continue.
    let lazy = |held: &Line<'_>| held.lazy_prefix(column).filter(|_| empty);
    // Nor a paragraph for a fallback marker right below to continue, so it opens (D8).
    let child = first.as_ref().filter(|_| empty).and_then(fallback_marker);
    let moved = first.and_then(|held| lazy(&held).or_else(|| shift.map(|by| shifted(&held, by))));
    hunks.extend(moved);
    // Only a shift moves the lines past the first, so only a shift reads them (D7).
    if let Some(by) = shift {
        hunks.extend(held.map(|held| shifted(&held, by)));
    }
    let marker = plans::written_at(&hunks, written) + 1 + sibling.marker;
    let child = child.map(|at| plans::landing(&hunks, at));
    candidate(hunks, landing, plans::continued(doc, item, marker, child))
}

/// The marker of the empty item the fallback reads on `line`, where no item opens (D8).
fn fallback_marker(line: &Line<'_>) -> Option<usize> {
    let opens = line.item().is_some() || opens_past(line);
    let empty = (!opens).then(|| line.empty_fallback()).flatten();
    empty.map(|empty| empty.marker)
}

/// An empty sibling above an item with text, taking its number (D2, rule 7, first candidate).
fn sibling_above(line: &Line<'_>, item: usize, caret: usize) -> Candidate {
    let start = line.range.start;
    let sibling = continuation(line, item, 0);
    let plan = plans::before(line.doc, item, start + sibling.marker);
    candidate(
        vec![above(line, &format!("{}\n", sibling.line))],
        caret,
        plan,
    )
}

/// A blank line above an item with text, keeping its quote part (D2, rule 7, second candidate).
fn blank_above(line: &Line<'_>, caret: usize) -> Candidate {
    let start = line.range.start;
    let quote = &line.doc.text[start..line.trimmed_quote_end()];
    candidate(
        vec![above(line, &format!("{quote}\n"))],
        caret,
        Plan::default(),
    )
}

/// `written` inserted at `line`'s start, as the hunk that writes it past the bytes of the line's
/// quote part it begins with: the quote's opener stays, so it maps (D10, J1 amendment 2).
fn above(line: &Line<'_>, written: &str) -> Hunk {
    let start = line.range.start;
    let same = common_prefix(written, &line.doc.text[start..line.quote_end()]);
    let at = start + same;
    hunk(at..at, format!("{}{}", &written[same..], &written[..same]))
}

/// A sibling's marker line: its text, where its marker starts in it, and the column its content
/// starts at.
struct Continuation {
    line: String,
    marker: usize,
    content_column: usize,
}

/// The marker line of a sibling of item `item`, numbered `step` past it (D2, rule 6).
fn continuation(line: &Line<'_>, item: usize, step: u64) -> Continuation {
    let Doc { text, markdown } = line.doc;
    let at = markdown.structure.items[item].marker.get();
    let mut out = line.container_prefix(line.column(at));
    let written = out.len();
    let marker = Marker::at(text, line.range.start, at);
    out.push_str(&Kind::at(text, at).nth(step));
    let blanks = match &marker.content {
        Content::Blanks(blanks) => &text[blanks.clone()],
        Content::Empty | Content::Indented => " ",
    };
    let content_column = Content::column(column_after(0, out.as_bytes()), blanks.as_bytes());
    out.push_str(blanks);
    let task = line
        .gutter
        .and_then(|gutter| gutter.item.as_ref())
        .and_then(|item| item.task.as_ref());
    if task.is_some() {
        out.push_str("[ ] ");
    }
    Continuation {
        line: out,
        marker: written,
        content_column,
    }
}

/// `\n` and the container prefix to `column`, in place of the blanks before `caret` (D2, rules 2
/// and 8). It changes no item.
fn split(line: &Line<'_>, caret: usize, column: usize) -> Candidate {
    let typed_end = line.typed_end(caret);
    let prefix = line.container_prefix(column);
    // Not the line's own quote part, as `blank_above` copies: a lazy line shows fewer `>` than it
    // is in.
    let (start, left) = if typed_end == line.text_start() {
        let quote = line.container_prefix(0);
        (line.range.start, quote.trim_end().to_owned())
    } else {
        (typed_end, String::new())
    };
    let lazy = line
        .below()
        .next()
        .filter(|_| line.is_blank_past(caret))
        .and_then(|below| below.lazy_prefix(column));
    let written = format!("{left}\n{prefix}");
    // The quote part it writes back stays: a rewritten opener would be a lost quote (D10).
    let same = common_prefix(&line.doc.text[start..caret], &written);
    let hunks = iter::once(hunk(start + same..caret, written[same..].to_owned()));
    candidate(hunks.chain(lazy).collect(), caret, Plan::default())
}

/// The length of the bytes `a` and `b` start with alike.
fn common_prefix(a: &str, b: &str) -> usize {
    a.bytes().zip(b.bytes()).take_while(|(a, b)| a == b).count()
}

/// The empty item's line past its quote part, deleted: the list ends there (D3).
fn leave(line: &Line<'_>, plan: Plan) -> Candidate {
    let hunks = vec![hunk(line.quote_end()..line.range.end, String::new())];
    candidate(hunks, line.range.end, plan)
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod exits;

#[cfg(test)]
mod splits;

#[cfg(test)]
mod refusals;

#[cfg(test)]
mod properties;
