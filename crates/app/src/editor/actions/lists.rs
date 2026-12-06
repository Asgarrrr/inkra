//! The list commands' handlers: each asks `inkra-markdown` for a `ListEdit` on the cached parse
//! and applies it as one step (list editing spec, D9).

use std::mem;
use std::ops::Range;

use gpui::{App, Context, Window};
use inkra_markdown::{ItemEdit, ListEdit, Markdown};
use inkra_text::{Bias, ByteOffset, Diff, Hunk, Version};

use super::{IndentItem, Newline, OutdentItem};
use crate::editor::{EditorView, parses};
use crate::text_input::InputHost;

impl EditorView {
    /// A selection, marked text or no list rule takes the plain `\n`; a stale parse edits nothing,
    /// since its offsets may not fit the text.
    pub(in crate::editor) fn newline(
        &mut self,
        _: &Newline,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let state = self.input.state();
        let buffer = self.input.buffer().read(cx);
        let edit = if state.selection().is_empty() && state.marked_range().is_none() {
            let Some(parsed_at) = self.parsed_at.filter(|&at| at == buffer.version()) else {
                return;
            };
            inkra_markdown::continue_list(buffer.text(), self.markdown(), state.cursor())
                .map(|edit| (parsed_at, edit))
        } else {
            None
        };
        let edit = edit.map(|(parsed_at, edit)| {
            let caret = edit.caret;
            (self.seeded(parsed_at, edit, cx), caret)
        });
        self.edit_buffer(window, cx, |state, buffer, now| match edit {
            Some((diff, caret)) => {
                if state.apply_diff(buffer, &diff) {
                    let caret = diff.map(caret, Bias::Right);
                    state.move_to(buffer, caret, false);
                }
            }
            None => state.insert(buffer, now, "\n"),
        });
    }

    /// Off a list, a caret takes the plain `\t`, so code keeps its tab; a selection takes nothing
    /// (D4).
    pub(in crate::editor) fn indent_item(
        &mut self,
        _: &IndentItem,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.move_items(inkra_markdown::indent_items, true, window, cx);
    }

    /// Off a list, nothing: `⇧⇥` never writes a byte (D4).
    pub(in crate::editor) fn outdent_item(
        &mut self,
        _: &OutdentItem,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.move_items(inkra_markdown::outdent_items, false, window, cx);
    }

    /// `apply_diff` maps the selection, its head included (D9); `Nothing` takes no lease, as
    /// `toggle_task`'s edit with no hunks does.
    fn move_items(
        &mut self,
        command: fn(&str, &Markdown, Range<ByteOffset>) -> Option<ItemEdit>,
        tab: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let state = self.input.state();
        let buffer = self.input.buffer().read(cx);
        let plain = tab && state.selection().is_empty();
        let edit = if state.marked_range().is_none() {
            let Some(parsed_at) = self.parsed_at.filter(|&at| at == buffer.version()) else {
                return;
            };
            command(buffer.text(), self.markdown(), state.selection().range())
                .map(|edit| (parsed_at, edit))
        } else {
            None
        };
        match edit {
            Some((parsed_at, ItemEdit::Edit(edit))) => {
                let diff = self.seeded(parsed_at, edit, cx);
                self.edit_buffer(window, cx, |state, buffer, _| {
                    state.apply_diff(buffer, &diff)
                });
            }
            None if plain => {
                self.edit_buffer(window, cx, |state, buffer, now| {
                    state.insert(buffer, now, "\t");
                });
            }
            Some((_, ItemEdit::Nothing)) | None => {}
        }
    }

    /// `edit`'s diff at `parsed_at`, its parse seeded for the version the diff lands at (D10).
    pub(super) fn seeded(&self, parsed_at: Version, mut edit: ListEdit, cx: &mut App) -> Diff {
        self.seed(parsed_at, &mut edit, cx);
        Diff::new(parsed_at, edit.hunks)
    }

    /// Moves `edit`'s parse into the seed for the version its hunks land at (D10).
    pub(in crate::editor) fn seed(&self, parsed_at: Version, edit: &mut ListEdit, cx: &mut App) {
        let buffer = self.input.buffer();
        let grown: isize = edit.hunks.iter().map(Hunk::growth).sum();
        let len = buffer.read(cx).text().len().saturating_add_signed(grown);
        // No hunks, no lease: `after_edit` would never drop the seed.
        if !edit.hunks.is_empty() {
            parses::seed(buffer, parsed_at, (mem::take(&mut edit.parsed), len), cx);
        }
    }
}
