//! The list commands' handlers: each asks `inkra-markdown` for a `ListEdit` on the cached parse
//! and applies it as one step (list editing spec, D9).

use std::ops::Range;
use std::time::Instant;

use gpui::{App, Context, Window};
use inkra_markdown::{ListEdit, Markdown};
use inkra_text::{Bias, ByteOffset, Diff, Version};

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
        let now = Instant::now();
        self.edit_buffer(window, cx, |state, buffer| match edit {
            Some((diff, caret)) => {
                // The new parse snaps the caret in `refresh`; the old one would read old atoms.
                if state.apply_diff(buffer, &diff) {
                    let caret = diff.map(caret, Bias::Right);
                    state.move_to(buffer, caret, false, inkra_editor::no_snap);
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

    /// `apply_diff` maps the selection, its head included (D9); an edit with no hunks takes no
    /// lease, as `toggle_task`'s does.
    fn move_items(
        &mut self,
        command: fn(&str, &Markdown, Range<ByteOffset>) -> Option<ListEdit>,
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
        let edit = edit.map(|(parsed_at, edit)| self.seeded(parsed_at, edit, cx));
        match edit {
            Some(diff) if diff.hunks().is_empty() => {}
            Some(diff) => {
                self.edit_buffer(window, cx, |state, buffer| state.apply_diff(buffer, &diff));
            }
            None if plain => {
                let now = Instant::now();
                self.edit_buffer(window, cx, |state, buffer| state.insert(buffer, now, "\t"));
            }
            None => {}
        }
    }

    /// `edit`'s diff at `parsed_at`, its parse seeded for the version the diff lands at (D10).
    fn seeded(&self, parsed_at: Version, edit: ListEdit, cx: &mut App) -> Diff {
        let buffer = self.input.buffer();
        let grown: isize = edit
            .hunks
            .iter()
            .map(|hunk| {
                hunk.text.len().cast_signed() - (hunk.range.end - hunk.range.start).cast_signed()
            })
            .sum();
        let len = buffer.read(cx).text().len().saturating_add_signed(grown);
        // No hunks, no lease: `after_edit` would never drop the seed.
        if !edit.hunks.is_empty() {
            parses::seed(buffer, parsed_at, (edit.parsed, len), cx);
        }
        Diff::new(parsed_at, edit.hunks)
    }
}
