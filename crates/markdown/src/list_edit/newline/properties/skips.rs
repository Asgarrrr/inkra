//! The Known limits where `↩` refuses (P0b), and the code line P5 skips (list editing spec,
//! Tests).

use inkra_text::ByteOffset;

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

/// Whether `↩` would leave a blank line or an empty fallback item right above a fallback line: no
/// text past the caret goes to the new line, so no paragraph is left for the fallback marker to
/// continue. It opens as an item the plan does not name, and the judge refuses (Known limits).
/// Below rule 6's empty new item, the plan names it.
pub(super) fn fallback_below(text: &str, markdown: &Markdown, caret: usize) -> bool {
    let line = Doc { text, markdown }.line_at(caret);
    line.item().is_none()
        && line.is_blank_past(caret)
        && line.below().next().is_some_and(|below| {
            !below.is_blank() && below.item().is_none() && below.empty_fallback().is_some()
        })
}

/// Whether `↩` rule 6 would leave its empty new item right above a fallback line whose paragraph
/// goes on below it, or whose next line, past blank lines, starts at or past the fallback marker's
/// column. The fallback child opens there, so a line that continued the paragraph leaves it, or
/// the child holds that line or lists with it; its plan names none of these, and the judge refuses
/// (Known limits).
pub(super) fn fallback_child_holds_below(text: &str, markdown: &Markdown, caret: usize) -> bool {
    let line = Doc { text, markdown }.line_at(caret);
    let rule_6 = line.item().is_some() && line.is_blank_past(caret);
    let Some(below) = line.below().next().filter(|_| rule_6) else {
        return false;
    };
    let Some(empty) = below.empty_fallback().filter(|_| below.item().is_none()) else {
        return false;
    };
    let goes_on = markdown.structure.leaves.iter().any(|leaf| {
        leaf.range.start.get() <= empty.marker && below.range.end < leaf.range.end.get()
    });
    let column = below.column(empty.marker);
    goes_on
        || below
            .below()
            .find(|next| !next.is_blank())
            .is_some_and(|next| next.column(next.lead_end()) >= column)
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
    let column = line
        .item()
        .or_else(|| line.holder())
        .map_or(0, |at| doc.content_column(at));
    let continued = markdown.structure.leaves.iter().any(|leaf| {
        leaf.range.start.get() < line.range.end && below.range.start < leaf.range.end.get()
    });
    continued && !below.is_blank() && below.column(below.lead_end()) >= column + 4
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
