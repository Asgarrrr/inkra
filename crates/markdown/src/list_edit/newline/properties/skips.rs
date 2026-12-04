//! The Known limits where `↩` refuses (P0b), and the code line P5 skips (list editing spec,
//! Tests).

use inkra_text::ByteOffset;

use crate::items::columns::Indent;
use crate::items::marker_end;
use crate::list_edit::Doc;
use crate::spans::{line_end, line_start};
use crate::{Markdown, parse};

/// Whether `↩` would leave a blank line right under an empty marker line, which then ends that item
/// before the lines it held: rule 7's blank line, or the line rule 2 leaves at a text start (Known
/// limits).
pub(super) fn blank_under_empty_marker(text: &str, markdown: &Markdown, caret: usize) -> bool {
    let line = line_start(text, caret);
    let Some(above) = line.checked_sub(1).map(|end| line_start(text, end)) else {
        return false;
    };
    let empty = markdown
        .gutter_on(ByteOffset::new(above))
        .filter(|gutter| gutter.item.as_ref().is_some_and(|item| item.marked))
        .is_some_and(|gutter| {
            text[gutter.range.end.get().min(line - 1)..line - 1]
                .trim()
                .is_empty()
        });
    let text_start = markdown
        .gutter_on(ByteOffset::new(line))
        .map_or(line, |gutter| gutter.range.end.get());
    let at_start = text[text_start.min(caret)..caret].trim().is_empty();
    empty && at_start && !text[caret..line_end(text, caret)].trim().is_empty()
}

/// Whether the rest of the line past the caret, read alone, opens an item or a quote, or the caret
/// splits its line's leading blanks, a code indent among them: the split changes the structure, so
/// the judge refuses it (Known limits).
pub(super) fn splits_opener(text: &str, caret: usize) -> bool {
    let tail = &text[caret..line_end(text, caret)];
    let rest = tail.trim_start_matches([' ', '\t']);
    let lead = text[line_start(text, caret)..caret]
        .trim_matches([' ', '\t', '>'])
        .is_empty();
    let alone = parse(rest).structure;
    !alone.items.is_empty()
        || !alone.quotes.is_empty()
        || (lead && rest.len() < tail.len() && !rest.is_empty())
}

/// Whether the caret is on a code line that no item holds, in a quote: its gutter records no leaf
/// text start outside a list (task boxes spec, D11), so rule 2 cannot copy its code indent and the
/// judge refuses the split; P5 skips it (J1 amendment 6).
pub(super) fn unheld_quoted_code(text: &str, markdown: &Markdown, caret: usize) -> bool {
    let line = line_start(text, caret);
    let coded = markdown.code_blocks.iter().any(|block| {
        line_start(text, block.range.start.get()) <= line && line <= block.range.end.get()
    });
    coded
        && Doc { text, markdown }.line_at(line).holder().is_none()
        && markdown.gutter_on(ByteOffset::new(line)).is_some()
}

/// Whether `↩` would leave no text on its new line right above a fallback line: no paragraph is
/// left for the marker to continue, so it opens (D10, R2), and so does each fallback line below it.
/// A lazy line its paragraph went on with past them then leaves its holder, or the last item they
/// open holds the next line past blank lines, and the judge refuses (Known limits).
pub(super) fn fallback_opens_above_held(text: &str, markdown: &Markdown, caret: usize) -> bool {
    let line = Doc { text, markdown }.line_at(caret);
    let Some(below) = line.below().next().filter(|_| line.is_blank_past(caret)) else {
        return false;
    };
    let Some(empty) = below.empty_fallback().filter(|_| below.item().is_none()) else {
        return false;
    };
    let goes_on = markdown.structure.leaves.iter().any(|leaf| {
        leaf.range.start.get() <= empty.marker && below.range.end < leaf.range.end.get()
    });
    // An empty item's content starts one past its marker (`CommonMark` 5.2), so past its end.
    let mut end = below.indent(marker_end(text, empty.marker));
    // Each fallback line of a run below opens once the first does, and holds what follows it.
    for next in below.below().filter(|next| !next.is_blank()) {
        if goes_on && next.is_lazy() || next.indent(next.lead_end()) > end {
            return true;
        }
        let Some(more) = next.empty_fallback().filter(|_| next.item().is_none()) else {
            return false;
        };
        end = next.indent(marker_end(text, more.marker));
    }
    false
}

/// Whether the caret is on a fallback item whose paragraph goes on below its line: `↩` ends that
/// paragraph there, so a line below that continued it can turn into code or leave its holder, and
/// the judge refuses (Known limits).
pub(super) fn paragraph_below_fallback(text: &str, markdown: &Markdown, caret: usize) -> bool {
    let line = Doc { text, markdown }.line_at(caret);
    let Some(empty) = line.empty_fallback().filter(|_| line.item().is_none()) else {
        return false;
    };
    markdown
        .structure
        .leaves
        .iter()
        .any(|leaf| leaf.range.start.get() <= empty.marker && line.range.end < leaf.range.end.get())
}

/// Whether `↩` would leave no text on its new line above a line that continues the caret line's
/// paragraph, indented four columns or more past the content column that holds it: the paragraph
/// ends, so that line turns into indented code, and the judge refuses (Known limits).
pub(super) fn code_below(text: &str, markdown: &Markdown, caret: usize) -> bool {
    let doc = Doc { text, markdown };
    let line = doc.line_at(caret);
    let Some(below) = line.below().next().filter(|_| line.is_blank_past(caret)) else {
        return false;
    };
    // With no item, the content starts at the quote part's end, indent 0.
    let content = line
        .item()
        .or_else(|| line.holder())
        .map_or(Indent::ORIGIN, |at| doc.content_indent(at));
    let continued = markdown.structure.leaves.iter().any(|leaf| {
        leaf.range.start.get() < line.range.end && below.range.start < leaf.range.end.get()
    });
    continued && !below.is_blank() && below.indent(below.lead_end()) - content >= 4
}

/// Whether the caret lies inside a task box the parse does not read, as before the text of a
/// heading a fallback line makes: the split leaves `[` alone as a paragraph, and the judge refuses
/// (Known limits).
pub(super) fn splits_unread_box(text: &str, markdown: &Markdown, caret: usize) -> bool {
    let line = Doc { text, markdown }.line_at(caret);
    let start = line.text_start();
    let unread = markdown
        .task_at(ByteOffset::new(line.range.start))
        .is_none();
    let boxed = ["[ ]", "[x]", "[X]"]
        .iter()
        .any(|task| text[start..line.range.end].starts_with(task));
    unread && boxed && (start + 1..start + 3).contains(&caret)
}

/// Whether the caret splits the run of backticks or tildes that opens or closes a fence, or the
/// rest of the line past it, read alone, opens one: the fence breaks or opens on the new line, so
/// the lines below it change their blocks, and the judge refuses (Known limits).
pub(super) fn splits_fence(text: &str, markdown: &Markdown, caret: usize) -> bool {
    let line = Doc { text, markdown }.line_at(caret);
    let on = |at: ByteOffset| line.range.start <= at.get() && at.get() <= line.range.end;
    let fence = markdown
        .code_blocks
        .iter()
        .any(|block| on(block.range.start) || on(block.range.end));
    let lead = line.lead_end();
    let run = text[lead..line.range.end]
        .bytes()
        .take_while(|&byte| byte == b'`' || byte == b'~')
        .count();
    let rest = text[caret..line.range.end].trim_start_matches([' ', '\t']);
    fence && lead < caret && caret < lead + run || !parse(rest).code_blocks.is_empty()
}
