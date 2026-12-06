//! What tests read of a `Viewport`, and the one scroll they set directly.

use gpui::{Pixels, px};
use inkra_text::{Anchor, Bias, Buffer, ByteOffset};

use super::Viewport;
use crate::editor::layout::DocumentLayout;

impl Viewport {
    /// Puts the row holding `offset` at the top, over any waiting request.
    pub(in crate::editor) fn scroll_row_to_top(
        &mut self,
        layout: &DocumentLayout,
        offset: ByteOffset,
        buffer: &mut Buffer,
    ) {
        let start = *layout.row_bounds(layout.row_for_offset(offset)).start();
        buffer.move_anchor(self.top.offset, start, Bias::Left);
        self.top.below = px(0.);
        self.pending = None;
    }

    pub(in crate::editor) fn anchor(&self) -> Anchor {
        self.top.offset
    }

    /// How far the viewport's top sits below the text's.
    pub(in crate::editor) fn top_y(&self, layout: &DocumentLayout, buffer: &Buffer) -> Pixels {
        self.y(layout, buffer)
    }

    /// The offset at the viewport's top-left.
    pub(in crate::editor) fn offset_at_top(
        &self,
        layout: &DocumentLayout,
        buffer: &Buffer,
    ) -> ByteOffset {
        layout.offset_for_position(gpui::point(px(0.), self.y(layout, buffer)))
    }

    /// Whether the whole row holding `offset` lies inside a viewport `height` tall.
    pub(in crate::editor) fn shows_row(
        &self,
        layout: &DocumentLayout,
        buffer: &Buffer,
        offset: ByteOffset,
        height: Pixels,
    ) -> bool {
        let top = self.y(layout, buffer);
        let row = layout.row_for_offset(offset);
        let row_top = layout.top_for_row(row);
        top <= row_top && row_top + layout.row_height(row) <= top + height
    }
}
