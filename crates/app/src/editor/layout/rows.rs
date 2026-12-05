use gpui::{WrappedLineLayout, px};
use inkra_markdown::{DisplayLine, DisplayOffset};
use inkra_text::{Bias, clip_grapheme, previous_grapheme};

use super::line::Row;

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
