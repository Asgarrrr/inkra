//! What tests read of an `EditorView`: its state and the last drawn layout.

use std::rc::Rc;

use gpui::{App, Bounds, Context, Entity, Pixels, Window};
use inkra_text::{Buffer, ByteOffset, Version};

use crate::editor::{EditorView, layout};

impl EditorView {
    pub(crate) fn buffer(&self) -> &Entity<Buffer> {
        self.input.buffer()
    }

    pub(crate) fn parsed_at(&self) -> Option<Version> {
        self.parsed_at
    }

    pub(crate) fn selected(&self) -> std::ops::Range<ByteOffset> {
        self.input.state().selection().range()
    }

    pub(in crate::editor) fn spans(&self) -> &[inkra_markdown::Span] {
        &self.markdown.spans
    }

    pub(crate) fn text_bounds(&self) -> Option<Bounds<Pixels>> {
        self.input.last_bounds()
    }

    pub(in crate::editor) fn drawn_layout(&self) -> &layout::DocumentLayout {
        self.drawn_layout_rc()
    }

    pub(in crate::editor) fn drawn_layout_rc(&self) -> &Rc<layout::DocumentLayout> {
        let Some(layout) = self.input.last_layout() else {
            panic!("the editor has not been drawn");
        };
        layout
    }

    /// Scrolls so the row holding `offset` starts at the viewport's top, over any waiting request;
    /// takes effect at the next draw.
    pub(crate) fn scroll_to_top(&mut self, offset: ByteOffset, cx: &mut Context<Self>) {
        let layout = Rc::clone(self.drawn_layout_rc());
        let buffer = self.input.buffer().clone();
        buffer.update(cx, |buffer, _| {
            self.viewport.scroll_row_to_top(&layout, offset, buffer);
        });
        cx.notify();
    }

    /// The live top's `y` in the last layout: `geometry`'s `top`.
    pub(crate) fn top_y(&self, cx: &App) -> Pixels {
        self.viewport
            .top_y(self.drawn_layout(), self.input.buffer().read(cx))
    }

    /// The offset at the viewport's top-left, read from the last layout.
    pub(crate) fn offset_at_top(&self, cx: &App) -> ByteOffset {
        self.viewport
            .offset_at_top(self.drawn_layout(), self.input.buffer().read(cx))
    }

    pub(crate) fn row_count(&self) -> usize {
        self.drawn_layout().row_count()
    }

    /// Whether the caret's whole row lies inside the viewport, read from the last layout. Every
    /// test window ends with the editor, so its viewport ends at the window's bottom.
    pub(crate) fn caret_in_view(&self, window: &Window, cx: &App) -> bool {
        let Some(bounds) = self.input.last_bounds() else {
            panic!("the editor has not been drawn");
        };
        let viewport_top = bounds.top() + self.top_y(cx);
        self.viewport.shows_row(
            self.drawn_layout(),
            self.input.buffer().read(cx),
            self.cursor(),
            window.viewport_size().height - viewport_top,
        )
    }
}
