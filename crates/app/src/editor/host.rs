//! `EditorView` as the host of its `TextInput`: the hooks around every edit and move.

use std::ops::Range;
use std::rc::Rc;

use gpui::{Context, Window};
use inkra_markdown::touched;
use inkra_text::{Bias, ByteOffset};

use super::viewport::Reveal;
use super::{EditorView, parses};
use crate::text_input::{InputHost, TextInput};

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
        self.reveal_cursor(Reveal::Minimal, cx);
        parses::unseed(self.input.buffer(), cx);
    }

    /// Reshapes when the move reveals or hides an element, so the layout is never stale (spec D7).
    fn after_move(&mut self, old: Range<ByteOffset>, window: &mut Window, cx: &mut Context<Self>) {
        let new = self.input.state().selection().range();
        let conceals = &self.markdown.conceals;
        if !touched(conceals, &old).eq(touched(conceals, &new)) {
            self.reshape(window, cx);
        }
        self.reveal_cursor(Reveal::Minimal, cx);
    }

    fn snap(&self) -> impl Fn(ByteOffset, Bias) -> ByteOffset + 'static {
        let markdown = Rc::clone(&self.markdown);
        move |offset, bias| markdown.snap(offset, bias)
    }
}
