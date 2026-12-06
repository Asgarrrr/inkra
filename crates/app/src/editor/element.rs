//! `TextElement`: the gpui element that scrolls, paints and hit-tests the editor.

use std::rc::Rc;

use gpui::{
    App, Bounds, DispatchPhase, ElementId, Entity, GlobalElementId, Hitbox, HitboxBehavior,
    LayoutId, MouseMoveEvent, PaintQuad, Pixels, ScrollEvent, Style, TextStyle, Window, fill,
    point, prelude::*, px, relative, size,
};
use inkra_markdown::{HEADING_LEVELS, Styles};
use inkra_text::ByteOffset;

use super::EditorView;
use super::block_scroll::BAR_LINGER;
use crate::text_input::{self, Prepainted, Quads};
use crate::theme::{self, Theme};

#[cfg(test)]
thread_local! {
    static PAINTED_BARS: std::cell::RefCell<Vec<Bounds<Pixels>>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// The bars the last paint on this thread drew, in window coordinates.
#[cfg(test)]
pub(crate) fn painted_bars() -> Vec<Bounds<Pixels>> {
    PAINTED_BARS.with(|painted| painted.borrow().clone())
}

pub(super) struct TextElement {
    pub(super) editor: Entity<EditorView>,
}

impl Element for TextElement {
    type RequestLayoutState = Inset;
    type PrepaintState = EditorPrepaint;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let text_style = window.text_style();
        let inset = Inset {
            column: column_width(&text_style, window),
            margin: margin_width(&text_style, theme::current(cx), window),
        };
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        // D12's markers hang in the left margin; the right one mirrors it so the text stays centred.
        style.max_size.width = (inset.column + inset.margin * 2.).into();
        // The viewport itself: the element scrolls its text inside its own bounds (first-frame spec, D2).
        style.size.height = relative(1.).into();
        (window.request_layout(style, [], cx), inset)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        inset: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let place = inset.place(bounds.size.width);
        let style = window.text_style();
        let (layout, y) = self.editor.update(cx, |editor, cx| {
            editor.margin = Some(place.margin);
            let layout = editor.layout_at(&style, Some(place.width), place.margin, window, cx);
            let cursor = editor.cursor();
            let buffer = editor.input.buffer().clone();
            let resolution = buffer.update(cx, |buffer, _| {
                editor
                    .viewport
                    .resolve(&layout, bounds.size.height, cursor, buffer)
            });
            // Before the hitboxes and the quads, so this frame paints the caret it revealed.
            if resolution.revealed {
                editor.reveal_block(&layout, cx);
            }
            (layout, resolution.y)
        });
        // `layout_bounds` snaps the element's origin; the scroll is snapped the same way.
        let text = place.bounds(bounds, window.pixel_snap(y), layout.height());

        // The `div`'s bounds: a wheel anywhere on the editor scrolls it.
        let mask = window.content_mask().bounds;
        let page_hitbox = window.insert_hitbox(mask, HitboxBehavior::Normal);
        let top = mask.top() - text.origin.y;
        let blocks = layout
            .scrollable_blocks(top, top + mask.size.height)
            .map(|(index, start, max, background)| BlockHitbox {
                hitbox: window.insert_hitbox(background + text.origin, HitboxBehavior::Normal),
                index,
                start,
                max,
            })
            .collect();

        let selection = self.editor.read(cx).input.state().selection().range();
        let quads = Quads::new(
            &layout,
            &selection,
            text.origin,
            &(top..top + mask.size.height),
        );
        EditorPrepaint {
            painted: Some((layout, quads)),
            text,
            page_hitbox,
            blocks,
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some((layout, quads)) = prepaint.painted.take() else {
            return;
        };
        EditorView::track_drag(&self.editor, window);
        let blocks = Rc::new(std::mem::take(&mut prepaint.blocks));
        let page_hitbox = prepaint.page_hitbox.clone();
        let line_height = window.line_height();
        let editor = self.editor.clone();
        let wheel_blocks = Rc::clone(&blocks);
        window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
            if phase != DispatchPhase::Bubble || !page_hitbox.should_handle_scroll(window) {
                return;
            }
            let over = wheel_blocks
                .iter()
                .find(|block| block.hitbox.should_handle_scroll(window))
                .map(|block| (block.start, block.max));
            if editor.update(cx, |editor, cx| {
                editor.on_wheel(event, over, line_height, cx)
            }) {
                cx.stop_propagation();
            }
        });
        let hovered = hovered_block(&blocks, window);
        let now = cx.background_executor().now();
        let scrolls = &self.editor.read(cx).scrolls;
        let bars: Vec<PaintQuad> = blocks
            .iter()
            .filter(|block| {
                hovered == Some(block.index)
                    || scrolls
                        .scrolled_at(block.start)
                        .is_some_and(|at| now.duration_since(at) < BAR_LINGER)
            })
            .filter_map(|block| layout.scroll_bar(block.index))
            .map(|bar| {
                fill(
                    bar + prepaint.text.origin,
                    layout.theme().colors.text_placeholder,
                )
                .corner_radii(theme::CODE_BLOCK_BAR_RADIUS)
            })
            .collect();
        #[cfg(test)]
        PAINTED_BARS.with(|painted| {
            *painted.borrow_mut() = bars.iter().map(|bar| bar.bounds).collect();
        });
        let entity = self.editor.entity_id();
        // The hover has no event of its own: `is_hovered` is read at paint (div.rs:2689 does the same).
        if !blocks.is_empty() {
            window.on_mouse_event(move |_: &MouseMoveEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture && hovered_block(&blocks, window) != hovered {
                    cx.notify(entity);
                }
            });
        }
        let quads = quads.with_bars(bars);
        text_input::paint(&self.editor, layout, quads, prepaint.text, window, cx);
    }
}

pub(super) struct EditorPrepaint {
    painted: Prepainted,
    /// The text's box, scrolled by the live top: paint, hit tests and the IME read it until the next paint.
    text: Bounds<Pixels>,
    /// Every wheel event over the editor feeds the gesture filter, prose included.
    page_hitbox: Hitbox,
    blocks: Vec<BlockHitbox>,
}

/// A scrollable block on screen, with what `on_wheel` needs to scroll it.
struct BlockHitbox {
    hitbox: Hitbox,
    index: usize,
    start: ByteOffset,
    max: Pixels,
}

/// The scrollable block under the pointer, by its index in the layout.
fn hovered_block(blocks: &[BlockHitbox], window: &Window) -> Option<usize> {
    blocks
        .iter()
        .find(|block| block.hitbox.is_hovered(window))
        .map(|block| block.index)
}
pub(super) fn column_width(style: &TextStyle, window: &mut Window) -> Pixels {
    let font_size = style.font_size.to_pixels(window.rem_size());
    let font = window.text_system().resolve_font(&style.font());
    let ch = window
        .text_system()
        .ch_advance(font, font_size)
        .unwrap_or(font_size / 2.);
    ch * theme::BODY_COLUMN_CHARS
}

/// The widest opening heading marker, `#` × n and a space, over every heading level.
pub(super) fn margin_width(style: &TextStyle, theme: &Theme, window: &mut Window) -> Pixels {
    HEADING_LEVELS
        .into_iter()
        .map(|level| {
            let marker = format!("{} ", "#".repeat(level as usize));
            let run = theme::markdown_style(style, Styles::heading(level) | Styles::MARKER, theme)
                .to_run(marker.len());
            let size = theme::heading_metrics(level).size;
            window
                .text_system()
                .shape_line(marker.into(), size, &[run], None)
                .width()
        })
        .fold(px(0.), Pixels::max)
        // Whole pixels: the element's origin is snapped, so the text keeps the column's old x.
        .ceil()
}

/// Where the text sits in the element (live-preview spec, D12, D13).
#[derive(Clone, Copy)]
pub(super) struct Inset {
    column: Pixels,
    /// The widest heading marker: the margin of a pane wide enough for it.
    margin: Pixels,
}

impl Inset {
    /// The parent centres the element, capped at `column + 2 × margin`; narrower, both margins
    /// shrink together to `EDITOR_MARGIN_MIN`, then the text narrows between them.
    fn place(self, element: Pixels) -> Place {
        let margin = ((element - self.column) / 2.)
            .floor()
            .max(theme::EDITOR_MARGIN_MIN)
            .min(self.margin);
        Place {
            margin,
            width: self.column.min(element - margin * 2.).max(px(0.)),
        }
    }
}

/// The text's offset in the element and its width; a whole-pixel margin keeps the text's
/// origin where the element's is snapped.
#[derive(Clone, Copy, Debug)]
pub(super) struct Place {
    pub(super) margin: Pixels,
    pub(super) width: Pixels,
}

impl Place {
    /// The text's column in the element, `height` tall, its origin scrolled up by `y`.
    fn bounds(self, element: Bounds<Pixels>, y: Pixels, height: Pixels) -> Bounds<Pixels> {
        Bounds::new(
            point(element.origin.x + self.margin, element.origin.y - y),
            size(self.width, height),
        )
    }
}
