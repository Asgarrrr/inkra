//! One line's layout, relative to its start, and where one layout places it (incremental layout
//! spec, D3).

use std::cell::OnceCell;
use std::cmp::Ordering;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    App, Bounds, DecorationRun, Font, Hsla, Pixels, ShapedLine, ShapedRun, SharedString, TextAlign,
    TextRun, Window, WrapBoundary, WrappedLineLayout, point, size,
};
use inkra_markdown::DisplayLine;
use inkra_text::ByteOffset;

use super::prefix::{self, Paint, Prefix};
use crate::theme::TASK_BOX_SIZE;

#[cfg(test)]
thread_local! {
    static LINES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub(super) static PAINTED_ROWS: std::cell::RefCell<Vec<Pixels>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Lines handed to `shape_text` so far on this thread.
#[cfg(test)]
pub(crate) fn line_shape_count() -> usize {
    LINES.with(std::cell::Cell::get)
}

/// The window y of each text row the last paint on this thread drew.
#[cfg(test)]
pub(crate) fn painted_rows() -> Vec<Pixels> {
    PAINTED_ROWS.with(|painted| painted.borrow().clone())
}

/// One font over `len` bytes: all of a run's style its glyphs depend on.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct FontRun {
    pub(super) len: usize,
    pub(super) font: Font,
}

/// One line's glyphs and wraps, and every `shape_text` argument they came from; a later layout reuses
/// it only when all match. It holds no colour, so a recolour reuses it (incremental layout spec, D13).
pub(super) struct LineShape {
    pub(super) layout: Arc<WrappedLineLayout>,
    pub(super) text: SharedString,
    pub(super) font_size: Pixels,
    pub(super) fonts: Vec<FontRun>,
    wrap: Option<Pixels>,
    /// The glyphs of each row, cut at the first paint.
    rows: OnceCell<Box<[Arc<gpui::LineLayout>]>>,
}

impl LineShape {
    fn new(
        text: &str,
        font_size: Pixels,
        fonts: Vec<FontRun>,
        wrap: Option<Pixels>,
        start: ByteOffset,
        window: &mut Window,
    ) -> Self {
        #[cfg(test)]
        LINES.with(|lines| lines.set(lines.get() + 1));
        let text = SharedString::from(text.to_owned());
        // gpui cuts a font run wherever the colour changes, so every run gets the same one.
        let runs: Vec<_> = fonts
            .iter()
            .map(|run| TextRun {
                len: run.len,
                font: run.font.clone(),
                color: Hsla::default(),
                background_color: None,
                underline: None,
                strikethrough: None,
            })
            .collect();
        let layout = window
            .text_system()
            .shape_text(text.clone(), font_size, &runs, wrap, None)
            .map_err(|err| log::warn!("failed to shape line at {start}: {err}"))
            .ok()
            .and_then(|mut shaped| shaped.pop())
            .map(|wrapped| Arc::clone(&wrapped))
            .unwrap_or_default();
        Self {
            layout,
            text,
            font_size,
            fonts,
            wrap,
            rows: OnceCell::new(),
        }
    }

    /// The first candidate's shape that took exactly these `shape_text` arguments, else a new one.
    pub(super) fn carried<'p>(
        candidates: impl Iterator<Item = &'p LineLayout>,
        text: &str,
        font_size: Pixels,
        fonts: Vec<FontRun>,
        wrap: Option<Pixels>,
        start: ByteOffset,
        window: &mut Window,
    ) -> Rc<Self> {
        let mut shapes = candidates.map(|line| &line.shape);
        match shapes.find(|shape| shape.shaped_from(text, font_size, &fonts, wrap)) {
            Some(shape) => Rc::clone(shape),
            None => Rc::new(Self::new(text, font_size, fonts, wrap, start, window)),
        }
    }

    fn shaped_from(
        &self,
        text: &str,
        font_size: Pixels,
        fonts: &[FontRun],
        wrap: Option<Pixels>,
    ) -> bool {
        self.font_size == font_size
            && self.wrap == wrap
            && self.text.as_ref() == text
            && self.fonts == fonts
    }

    #[cfg(test)]
    pub(super) fn same_args(&self, other: &Self) -> bool {
        other.shaped_from(&self.text, self.font_size, &self.fonts, self.wrap)
    }

    /// Each row one `line_height` below the last, as gpui paints a wrapped line; `paint` covers the
    /// whole text, and gpui skips the runs before a row's first glyph.
    pub(super) fn paint(
        &self,
        origin: gpui::Point<Pixels>,
        line_height: Pixels,
        paint: &[DecorationRun],
        window: &mut Window,
        cx: &mut App,
    ) -> gpui::Result<()> {
        let mut origin = origin;
        for row in self.rows() {
            #[cfg(test)]
            PAINTED_ROWS.with(|painted| painted.borrow_mut().push(origin.y));
            row.paint(
                origin,
                line_height,
                TextAlign::Left,
                None,
                paint,
                window,
                cx,
            )?;
            origin.y += line_height;
        }
        Ok(())
    }

    pub(super) fn rows(&self) -> &[Arc<gpui::LineLayout>] {
        self.rows.get_or_init(|| cut_rows(&self.layout))
    }
}

/// The glyphs between two wraps, each row's from its own left edge, as `WrappedLine::paint` places
/// them. Byte indices stay the line's, so the line's decoration runs colour every row.
fn cut_rows(wrapped: &WrappedLineLayout) -> Box<[Arc<gpui::LineLayout>]> {
    let line = &wrapped.unwrapped_layout;
    if wrapped.wrap_boundaries.is_empty() {
        return Box::new([Arc::clone(line)]);
    }
    let x_at = |at: WrapBoundary| line.runs[at.run_ix].glyphs[at.glyph_ix].position.x;
    // Row 0 keeps its glyphs' own x, as gpui paints it.
    let first = WrapBoundary {
        run_ix: 0,
        glyph_ix: 0,
    };
    let wraps = wrapped.wrap_boundaries.iter().copied();
    let starts =
        std::iter::once((first, Pixels::ZERO)).chain(wraps.clone().map(|at| (at, x_at(at))));
    let ends = wraps.map(Some).chain([None]);
    starts
        .zip(ends)
        .map(|((start, left), end)| {
            let runs = line.runs.iter().enumerate().filter_map(|(run_ix, run)| {
                let len = run.glyphs.len();
                let from = split_in(start, run_ix, len);
                let to = end.map_or(len, |end| split_in(end, run_ix, len));
                let glyphs = &run.glyphs[from..to];
                (!glyphs.is_empty()).then(|| ShapedRun {
                    font_id: run.font_id,
                    glyphs: glyphs
                        .iter()
                        .map(|glyph| gpui::ShapedGlyph {
                            position: point(glyph.position.x - left, glyph.position.y),
                            ..glyph.clone()
                        })
                        .collect(),
                })
            });
            let right = end.map_or(line.width, x_at);
            Arc::new(gpui::LineLayout {
                font_size: line.font_size,
                width: right - left,
                ascent: line.ascent,
                descent: line.descent,
                runs: runs.collect(),
                len: line.len,
            })
        })
        .collect()
}

/// Where, in run `run_ix` of `len` glyphs, the glyphs at or past `at` begin.
fn split_in(at: WrapBoundary, run_ix: usize, len: usize) -> usize {
    match run_ix.cmp(&at.run_ix) {
        Ordering::Less => len,
        Ordering::Equal => at.glyph_ix,
        Ordering::Greater => 0,
    }
}

/// Holds nothing an edit above the line can move, so a later layout carries it whole.
pub(super) struct LineLayout {
    pub(super) shape: Rc<LineShape>,
    /// What paints over the shape's glyphs: colour, underline, strikethrough. Shaping never reads it.
    pub(super) paint: Box<[DecorationRun]>,
    /// Bytes, without the `\n`.
    pub(super) len: usize,
    /// Over `0..len`.
    pub(super) display: DisplayLine,
    pub(super) rows: Vec<Row>,
    pub(super) row_height: Pixels,
    /// Kept out of the shaped text in both states; an item part's reveal can widen it, so the line
    /// rewraps.
    pub(super) prefix: Option<Prefix>,
    /// The language a block's opening line shows at its right.
    pub(super) label: Option<Rc<ShapedLine>>,
}

// Every keystroke collects one per line, so an inline prefix shape cost milliseconds (incremental layout spec, D4).
const _: () = assert!(size_of::<LineLayout>() < 256);

impl LineLayout {
    pub(super) fn indent(&self) -> Pixels {
        prefix::indent(self.prefix.as_ref())
    }

    /// The square a concealed box paints and a click hits, from the line's origin: from its slot's
    /// left, centred on row 0 (task boxes spec, D4).
    pub(super) fn task_box(&self) -> Option<Bounds<Pixels>> {
        let mark = self.prefix.as_ref()?.marks().last()?;
        matches!(mark.paint, Paint::Box { .. }).then(|| self.box_square(mark.x))
    }

    /// The text's ascent, descent and x-height: the largest of its runs' fonts at its size, as
    /// `gpui_apple` lays a line out (`text_system.rs:567-570`). An empty line keeps one run, and
    /// its shape, with no glyph, reports none (task boxes spec, D4).
    pub(super) fn text_metrics(&self, window: &Window) -> TextMetrics {
        let text_system = window.text_system();
        let size = self.shape.font_size;
        self.shape
            .fonts
            .iter()
            .fold(TextMetrics::default(), |metrics, run| {
                let font = text_system.resolve_font(&run.font);
                TextMetrics {
                    ascent: metrics.ascent.max(text_system.ascent(font, size)),
                    // A font's descent lies below the baseline, so it is negative.
                    descent: metrics.descent.max(-text_system.descent(font, size)),
                    x_height: metrics.x_height.max(text_system.x_height(font, size)),
                }
            })
    }

    /// The box's square at `x`, centred on row 0.
    pub(super) fn box_square(&self, x: Pixels) -> Bounds<Pixels> {
        let top = (self.row_height - TASK_BOX_SIZE) / 2.;
        Bounds::new(point(x, top), size(TASK_BOX_SIZE, TASK_BOX_SIZE))
    }
}

/// A line's vertical font metrics, each positive.
#[derive(Clone, Copy, Default)]
pub(super) struct TextMetrics {
    pub(super) ascent: Pixels,
    pub(super) descent: Pixels,
    pub(super) x_height: Pixels,
}

/// Where a line lands in one layout: what an edit above it moves.
pub(super) struct Placed {
    pub(super) start: ByteOffset,
    pub(super) top: Pixels,
    pub(super) first_row: usize,
    /// The index in `code_blocks` of the block holding this line.
    pub(super) block: Option<usize>,
    pub(super) line: Rc<LineLayout>,
}

impl Placed {
    pub(super) fn end(&self) -> ByteOffset {
        self.start + self.line.len
    }

    /// `offset` from the line's start, clamped to the line.
    pub(super) fn within(&self, offset: ByteOffset) -> usize {
        offset.clamp(self.start, self.end()) - self.start
    }
}

/// A wrap offset belongs to the next row, never the earlier one's `caret_end`
/// (Zed's rule, `wrap_map.rs:969-981`) — this is what lets the caret skip affinity.
/// Its offsets count from the line's start.
pub(super) struct Row {
    /// On a grapheme boundary, even where gpui broke inside a cluster.
    pub(super) start: usize,
    pub(super) caret_end: usize,
    pub(super) start_x: Pixels,
}
