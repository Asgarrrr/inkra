//! The Known limits where `↩` refuses (P0b), and the code line P5 skips (list editing spec,
//! Tests).

use inkra_text::ByteOffset;

use crate::Markdown;
use crate::list_edit::Doc;
use crate::spans::{line_end, line_start};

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

/// Whether the text after the caret starts with a byte that can open a block, or the caret splits
/// its line's leading blanks, a code indent among them: the split changes the structure, so the
/// judge refuses it (Known limits).
pub(super) fn splits_opener(text: &str, caret: usize) -> bool {
    let tail = &text[caret..line_end(text, caret)];
    let rest = tail.trim_start_matches([' ', '\t']);
    let lead = text[line_start(text, caret)..caret]
        .trim_matches([' ', '\t', '>'])
        .is_empty();
    rest.starts_with(|byte: char| byte.is_ascii_digit() || "-*+>#`~".contains(byte))
        || (lead && rest.len() < tail.len() && !rest.is_empty())
}

/// Whether the caret is on a code line that no item holds, in a quote: its gutter records no leaf
/// text start outside a list (task boxes spec, D11), so rule 2 cannot copy its code indent and the
/// judge refuses the split; P5 skips it (J1 amendment 5).
pub(super) fn unheld_quoted_code(text: &str, markdown: &Markdown, caret: usize) -> bool {
    let line = line_start(text, caret);
    let coded = markdown.code_blocks.iter().any(|block| {
        line_start(text, block.range.start.get()) <= line && line <= block.range.end.get()
    });
    coded
        && Doc { text, markdown }.line_at(line).holder().is_none()
        && markdown.gutter_on(ByteOffset::new(line)).is_some()
}
