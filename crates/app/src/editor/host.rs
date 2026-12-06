//! `EditorView` as the host of its `TextInput`: the hooks around every edit and move, and what
//! `⌫` removes in a list.

use std::ops::Range;

use gpui::{App, Context, Window};
use inkra_text::ByteOffset;

use super::viewport::Reveal;
use super::{EditorView, parses};
use crate::text_input::{InputHost, Markup, TextInput};

impl InputHost for EditorView {
    fn input(&self) -> &TextInput {
        &self.input
    }

    fn input_mut(&mut self) -> &mut TextInput {
        &mut self.input
    }

    /// Reshapes with the style stored in the layout: outside a draw, `window.text_style()` is gpui's default.
    /// Then drops the seed no parse took: a list command's diff that did not land (D10).
    fn after_edit(&mut self, _: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.reshape(window, cx);
        self.reveal_cursor(Reveal::Minimal);
        parses::unseed(self.input.buffer(), cx);
    }

    /// Reshapes when the move reveals or hides an element, so the layout is never stale (spec D7).
    fn after_move(&mut self, old: Range<ByteOffset>, window: &mut Window, cx: &mut Context<Self>) {
        let new = self.input.state().selection().range();
        let conceals = &self.markdown.conceals;
        if !conceals.touched(&old).eq(conceals.touched(&new)) {
            self.reshape(window, cx);
        }
        self.reveal_cursor(Reveal::Minimal);
    }

    /// A selection and marked text take the plain key (list editing spec, D5).
    fn backspace_markup(&self, cx: &mut App) -> Markup {
        let state = self.input.state();
        if !state.selection().is_empty() || state.marked_range().is_some() {
            return Markup::Plain;
        }
        let buffer = self.input.buffer().read(cx);
        let Some(parsed_at) = self.parsed_at.filter(|&at| at == buffer.version()) else {
            return Markup::Stale;
        };
        let edit = inkra_markdown::remove_markup(buffer.text(), self.markdown(), state.cursor());
        let Some(edit) = edit else {
            return Markup::Plain;
        };
        let caret = edit.caret;
        Markup::Edit {
            diff: self.seeded(parsed_at, edit, cx),
            caret,
        }
    }
}
