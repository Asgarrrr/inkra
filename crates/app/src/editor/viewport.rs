//! The live top: the text at the viewport's top, kept as one anchor, and the scroll waiting for a layout.

use std::ops::Range;

use gpui::{Pixels, px};
use inkra_text::{Anchor, Bias, Buffer, ByteOffset, Diff};

use super::layout::DocumentLayout;
use crate::theme::{EDITOR_PADDING, EDITOR_PADDING_F32};

const MARGIN_LINES: f32 = 3.;

/// How far a reveal scrolls: just enough, as a caret move does, or to the middle, as a search hit does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Reveal {
    Minimal,
    Center,
}

impl Reveal {
    fn offset(
        self,
        line: Range<Pixels>,
        viewport: Range<Pixels>,
        offset: Pixels,
        line_height: Pixels,
    ) -> Option<Pixels> {
        match self {
            Self::Minimal => minimal(line, viewport, offset, line_height),
            Self::Center => center(line, viewport, offset),
        }
    }
}

/// A scroll decided before the geometry it needs; `request` merges it into the `Pending`.
#[derive(Debug, PartialEq)]
pub(super) enum ScrollTo {
    /// A restored view's top line, back at the top once the text is laid out.
    Top(TopLine),
    Cursor(Reveal),
    /// A wheel's page delta, from the live top.
    By(Pixels),
}

/// What waits for the next frame. A top line is absolute, so it holds no delta and a wheel behind
/// it is lost; a wheel's delta and a reveal compose, the reveal running from the scrolled top.
#[derive(Debug, PartialEq)]
pub(super) enum Pending {
    Top(TopLine),
    Scroll { by: Pixels, reveal: Option<Reveal> },
}

impl Pending {
    /// The caret needs no mapping here: `map_through` already moved it.
    fn mapped(self, diff: &Diff) -> Self {
        match self {
            Self::Top(top) => Self::Top(top.mapped(diff)),
            scroll @ Self::Scroll { .. } => scroll,
        }
    }
}

/// The text at the viewport's top, as a plain value: sessions, view states, tests.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct TopLine {
    /// In the top row, its start once scrolled; the caret while a reveal waits.
    offset: ByteOffset,
    /// How far the viewport's top sits below that row's top; negative in the padding above row 0.
    below: Pixels,
}

impl TopLine {
    /// The note's start, its padding above the first row: an unscrolled view.
    pub(crate) const START: Self = Self {
        offset: ByteOffset::new(0),
        below: px(-EDITOR_PADDING_F32),
    };

    fn mapped(self, diff: &Diff) -> Self {
        Self {
            offset: diff.map(self.offset, Bias::Left),
            ..self
        }
    }

    pub(super) fn clipped(self, buffer: &Buffer) -> Self {
        Self {
            offset: buffer.clip_grapheme(self.offset, Bias::Left),
            ..self
        }
    }

    pub(super) fn at(offset: ByteOffset) -> Self {
        Self {
            offset,
            below: px(0.),
        }
    }

    /// `Left`, as `mapped`: the offset must be a char boundary within `buffer`.
    pub(super) fn park(self, buffer: &mut Buffer) -> AnchoredTop {
        AnchoredTop {
            offset: buffer.anchor(self.offset, Bias::Left),
            below: self.below,
        }
    }

    pub(crate) fn new(offset: ByteOffset, below: Pixels) -> Self {
        Self { offset, below }
    }

    pub(crate) fn offset(&self) -> ByteOffset {
        self.offset
    }

    pub(crate) fn below(&self) -> Pixels {
        self.below
    }
}

/// A `TopLine` kept as an anchor, so an edit anywhere moves it with the text: a showing view's
/// live top, or a parked view's.
#[derive(Debug)]
pub(super) struct AnchoredTop {
    offset: Anchor,
    below: Pixels,
}

impl AnchoredTop {
    /// `below` is kept: restoring bounds it by the row's height in the new layout.
    pub(super) fn unpark(self, buffer: &mut Buffer) -> TopLine {
        TopLine {
            offset: buffer.take(self.offset),
            below: self.below,
        }
    }

    /// As `unpark`, forgetting nothing.
    pub(super) fn peek(&self, buffer: &Buffer) -> TopLine {
        TopLine {
            offset: buffer.resolve(self.offset),
            below: self.below,
        }
    }
}

/// What `resolve` did this frame.
pub(super) struct Resolution {
    /// How far the viewport's top sits below the text's top.
    pub(super) y: Pixels,
    /// A waiting reveal was applied, so the caret's block still needs its own.
    pub(super) revealed: bool,
}

/// One anchor slot in the bound buffer for the view's life on it: a scroll re-points it, never
/// takes another (first-frame spec, D2).
pub(super) struct Viewport {
    top: AnchoredTop,
    pending: Option<Pending>,
    /// The last frame's, for a capture that lands a waiting request before the next one.
    height: Pixels,
}

impl Viewport {
    pub(super) fn new(buffer: &mut Buffer) -> Self {
        Self {
            top: TopLine::START.park(buffer),
            pending: None,
            height: px(0.),
        }
    }

    /// Before the view leaves `buffer`, which alone resolves the anchor; the viewport is dead after.
    pub(super) fn forget(&self, buffer: &mut Buffer) {
        buffer.forget(self.top.offset);
    }

    /// As `new`, in the slot this viewport already holds in `buffer`: a restore takes none.
    pub(super) fn reset(&mut self, buffer: &mut Buffer) {
        buffer.move_anchor(self.top.offset, TopLine::START.offset, Bias::Left);
        self.top.below = TopLine::START.below;
        self.pending = None;
    }

    /// A reveal replaces a waiting reveal or top line and keeps a waiting delta. A top line
    /// replaces a waiting delta, never a waiting reveal or top line. A delta adds to a waiting
    /// delta, beside any reveal, and is lost behind a waiting top line.
    pub(super) fn request(&mut self, to: ScrollTo) {
        let waiting = self.pending.take().unwrap_or(Pending::Scroll {
            by: px(0.),
            reveal: None,
        });
        self.pending = Some(match (waiting, to) {
            (top @ Pending::Top(_), ScrollTo::Top(_) | ScrollTo::By(_)) => top,
            (Pending::Top(_), ScrollTo::Cursor(how)) => Pending::Scroll {
                by: px(0.),
                reveal: Some(how),
            },
            (Pending::Scroll { reveal: None, .. }, ScrollTo::Top(top)) => Pending::Top(top),
            (
                scroll @ Pending::Scroll {
                    reveal: Some(_), ..
                },
                ScrollTo::Top(_),
            ) => scroll,
            (Pending::Scroll { by, .. }, ScrollTo::Cursor(how)) => Pending::Scroll {
                by,
                reveal: Some(how),
            },
            (Pending::Scroll { by, reveal }, ScrollTo::By(more)) => Pending::Scroll {
                by: by + more,
                reveal,
            },
        });
    }

    #[cfg(test)]
    pub(super) fn take_pending(&mut self) -> Option<Pending> {
        self.pending.take()
    }

    /// From prepaint, against this frame's layout and height: lands a waiting request, then
    /// settles the anchor.
    pub(super) fn resolve(
        &mut self,
        layout: &DocumentLayout,
        height: Pixels,
        cursor: ByteOffset,
        buffer: &mut Buffer,
    ) -> Resolution {
        self.height = height;
        let y = self.land(layout, cursor, buffer);
        let revealed = matches!(
            self.pending.take(),
            Some(Pending::Scroll {
                reveal: Some(_),
                ..
            })
        );
        let top = self.landed(layout, y, buffer);
        buffer.move_anchor(self.top.offset, top.offset, Bias::Left);
        self.top.below = top.below;
        Resolution { y, revealed }
    }

    /// The top `y` the waiting request lands on, clamped between the padding above the text and
    /// the padding below it. A reveal runs from the scrolled top, clamped first as a frame would.
    fn land(&self, layout: &DocumentLayout, cursor: ByteOffset, buffer: &Buffer) -> Pixels {
        let end = (layout.height() + EDITOR_PADDING - self.height).max(-EDITOR_PADDING);
        let clamp = |y: Pixels| y.clamp(-EDITOR_PADDING, end);
        clamp(match &self.pending {
            Some(Pending::Top(top)) => {
                let top = top.clipped(buffer);
                let row = layout.row_for_offset(top.offset);
                // Within its own row: one that got shorter (a heading now body text) would overshoot into the next.
                layout.top_for_row(row) + top.below.min(layout.row_height(row))
            }
            Some(Pending::Scroll { by, reveal: how }) => {
                let y = clamp(self.y(layout, buffer) + *by);
                how.map_or(y, |how| reveal(how, layout, cursor, y, self.height))
            }
            None => self.y(layout, buffer),
        })
    }

    fn y(&self, layout: &DocumentLayout, buffer: &Buffer) -> Pixels {
        let row = layout.row_for_offset(buffer.resolve(self.top.offset));
        layout.top_for_row(row) + self.top.below
    }

    /// The top line at `y`: the anchor's offset while `y` stays in its row, so a resize leaves the
    /// same text on top; the start of the row `y` falls in otherwise.
    fn landed(&self, layout: &DocumentLayout, y: Pixels, buffer: &Buffer) -> TopLine {
        let mut offset = buffer.resolve(self.top.offset);
        let row = layout.row_for_y(y);
        if row != layout.row_for_offset(offset) {
            offset = *layout.row_bounds(row).start();
        }
        TopLine {
            offset,
            below: y - layout.top_for_row(layout.row_for_offset(offset)),
        }
    }

    /// What a capture keeps: a waiting request first, since the drawn frame predates it. A delta
    /// or a reveal lands on `layout`, the drawn one, at the last frame's height, as `resolve`
    /// would land it.
    pub(super) fn capture(
        &self,
        buffer: &Buffer,
        cursor: ByteOffset,
        layout: Option<&DocumentLayout>,
    ) -> TopLine {
        match (&self.pending, layout) {
            (Some(Pending::Top(top)), _) => *top,
            (Some(Pending::Scroll { .. }), Some(layout)) => {
                self.landed(layout, self.land(layout, cursor, buffer), buffer)
            }
            // Not drawn yet: no height to reveal in, so the caret goes on top.
            (
                Some(Pending::Scroll {
                    reveal: Some(_), ..
                }),
                None,
            ) => TopLine::at(cursor),
            // A wheel needs a drawn frame, so a delta waits only beside a layout.
            (Some(Pending::Scroll { reveal: None, .. }), None) | (None, _) => self.top.peek(buffer),
        }
    }

    /// A change from disk: the anchor already moved with the text, a waiting top line did not.
    pub(super) fn reloaded(&mut self, diff: &Diff) {
        self.pending = self.pending.take().map(|pending| pending.mapped(diff));
    }
}

/// The top `y` that brings the cursor's row into view `how` asks, from the top `y` now.
fn reveal(
    how: Reveal,
    layout: &DocumentLayout,
    cursor: ByteOffset,
    y: Pixels,
    height: Pixels,
) -> Pixels {
    let row = layout.row_for_offset(cursor);
    let top = layout.top_for_row(row);
    // `minimal` and `center` speak a scroll container's offset: zero with the padding showing.
    let line = EDITOR_PADDING + top..EDITOR_PADDING + top + layout.row_height(row);
    let offset = -(y + EDITOR_PADDING);
    how.offset(line, px(0.)..height, offset, layout.body_row_height())
        .map_or(y, |offset| -offset - EDITOR_PADDING)
}

/// Offset that brings `line` into `viewport`, or `None` if already visible.
/// Unscrolled coordinates; only the upper bound is clamped — the lower is `resolve`'s end clamp.
/// The margin counts lines of `line_height`, as Zed's `vertical_scroll_margin` does.
fn minimal(
    line: Range<Pixels>,
    viewport: Range<Pixels>,
    offset: Pixels,
    line_height: Pixels,
) -> Option<Pixels> {
    let (row_height, viewport_height) = (line.end - line.start, viewport.end - viewport.start);

    let margin =
        (line_height * MARGIN_LINES).min(((viewport_height - row_height) / 2.).max(px(0.)));

    let top = viewport.start + margin - line.start;
    let bottom = viewport.end - margin - line.end;

    let target = if top >= bottom {
        // Empty range (an overtall line, or a margin clamp landing an ulp
        // apart): resolve to top rather than alternate and jitter.
        top
    } else if offset < top {
        top
    } else if offset > bottom {
        bottom
    } else {
        return None;
    };

    // Not tidiness: the empty-range branch always returns a target, so
    // without this it would report a move even at the offset it's already at.
    let target = target.min(px(0.));
    (target != offset).then_some(target)
}

/// Offset that puts `line`'s middle at `viewport`'s, or `None` if it is there; clamped as `minimal`.
fn center(line: Range<Pixels>, viewport: Range<Pixels>, offset: Pixels) -> Option<Pixels> {
    let target = ((viewport.start + viewport.end) - (line.start + line.end)) / 2.;
    let target = target.min(px(0.));
    (target != offset).then_some(target)
}

#[cfg(test)]
mod access;
#[cfg(test)]
mod tests;
