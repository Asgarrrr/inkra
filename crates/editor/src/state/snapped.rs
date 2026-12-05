//! The selection and the snap it obeys: no write reaches the selection past the snap.

use std::rc::Rc;

use inkra_text::{Bias, Buffer, ByteOffset, Version};

use crate::selection::{Goal, Selection};

type Snap = Rc<dyn Fn(ByteOffset, Bias) -> ByteOffset>;

#[derive(Clone)]
pub(super) struct Snapped {
    selection: Selection,
    /// Fits the text at its version alone: on any other it moves nothing, and the next one snaps.
    snap: Option<(Version, Snap)>,
}

impl Snapped {
    pub(super) fn new(selection: Selection) -> Self {
        Self {
            selection,
            snap: None,
        }
    }

    pub(super) fn get(&self) -> &Selection {
        &self.selection
    }

    pub(super) fn set_snap(&mut self, buffer: &Buffer, snap: Snap) {
        self.snap = Some((buffer.version(), snap));
        self.select(buffer, self.selection.clone());
    }

    /// `offset`, or the edge `bias` picks of a run where no caret may rest.
    pub(super) fn snap(&self, buffer: &Buffer, offset: ByteOffset, bias: Bias) -> ByteOffset {
        match &self.snap {
            Some((version, snap)) if *version == buffer.version() => snap(offset, bias),
            _ => offset,
        }
    }

    /// Moves the head, snapped toward `bias`; the tail stays, as an earlier write snapped it.
    pub(super) fn place(
        &mut self,
        buffer: &Buffer,
        offset: ByteOffset,
        bias: Bias,
        extend: bool,
        goal: Goal,
    ) {
        let offset = buffer.clip(self.snap(buffer, offset, bias));
        if extend {
            self.selection.set_head(offset, goal);
        } else {
            self.selection.collapse_to(offset, goal);
        }
    }

    /// A caret lands at the end of a run the snap forbids, a range widens over it at both ends.
    pub(super) fn select(&mut self, buffer: &Buffer, selection: Selection) {
        let range = selection.range();
        let snapped = if range.is_empty() {
            let caret = self.snap(buffer, range.start, Bias::Right);
            caret..caret
        } else {
            self.snap(buffer, range.start, Bias::Left)..self.snap(buffer, range.end, Bias::Right)
        };
        self.selection = if snapped == range {
            selection
        } else {
            Selection::new(snapped, selection.reversed())
        };
    }
}
