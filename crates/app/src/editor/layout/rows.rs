use std::cmp::Ordering;
use std::sync::Arc;

use gpui::{
    LineLayout, Pixels, ShapedGlyph, ShapedRun, WrapBoundary, WrappedLineLayout, point, px,
};
use inkra_markdown::{DisplayLine, DisplayOffset};
use inkra_text::{Bias, clip_grapheme, previous_grapheme};

use super::line::Row;

/// The glyphs between two wraps, each row's from its own left edge, as `WrappedLine::paint` places
/// them. Byte indices stay the line's, so the line's paint runs colour every row.
pub(super) fn cut(wrapped: &WrappedLineLayout) -> Box<[Arc<LineLayout>]> {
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
                        .map(|glyph| ShapedGlyph {
                            position: point(glyph.position.x - left, glyph.position.y),
                            ..glyph.clone()
                        })
                        .collect(),
                })
            });
            let right = end.map_or(line.width, x_at);
            Arc::new(LineLayout {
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

/// One row per gpui row. Each wrap point snaps forward to the next grapheme
/// boundary of `shown`, so no caret lands inside a cluster (the glyphs before the snap still paint on the new row).
/// `len` is the line's, and `display` is over `0..len`.
pub(super) fn rows(
    shown: &str,
    wrapped: &WrappedLineLayout,
    len: usize,
    display: &DisplayLine,
) -> Vec<Row> {
    let layout = &wrapped.unwrapped_layout;
    let at = |index: usize| {
        display
            .to_buffer(DisplayOffset::new(index), Bias::Left)
            .get()
    };

    let mut starts = vec![(0, px(0.))];
    for boundary in wrapped.wrap_boundaries() {
        let glyph = &layout.runs[boundary.run_ix].glyphs[boundary.glyph_ix];
        let snapped = clip_grapheme(shown, glyph.index, Bias::Right);
        // Monotonic: two wraps snapping to one cluster end must not collide.
        let previous = starts.last().map_or(0, |(start, _)| *start);
        starts.push((snapped.max(previous), glyph.position.x));
    }

    let ends = starts
        .iter()
        .skip(1)
        .map(|(next, _)| Some(*next))
        .chain([None]);
    starts
        .iter()
        .zip(ends)
        .map(|(&(start, start_x), next)| Row {
            start: at(start),
            // The last row ends at the line's true end, past any hidden suffix (live-preview spec, D5).
            caret_end: next.map_or(len, |next| at(previous_grapheme(shown, next).max(start))),
            start_x,
        })
        .collect()
}
