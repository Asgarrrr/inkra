//! What a view reads to draw a buffer's layers.

use std::ops::Range;

use gpui::{App, Entity};
use inkra_editor::{HeardLayer, RevisionLog};
use inkra_text::{Buffer, ByteOffset, EditMark};

use super::{Decorations, MarkStyle};
use crate::theme::ColorToken;

/// The log of a buffer no feature published to.
static NO_LOG: RevisionLog = RevisionLog::new();

/// What a view draws of a buffer's layers.
#[derive(Clone, Copy)]
pub(crate) struct Drawn<'a> {
    log: &'a RevisionLog,
    layers: &'a [HeardLayer<MarkStyle>],
    /// The buffer's edit mark: a layer at another one is stale and not drawn.
    at: EditMark,
}

impl Default for Drawn<'_> {
    fn default() -> Self {
        Self {
            log: &NO_LOG,
            layers: &[],
            at: EditMark::default(),
        }
    }
}

/// Allocates nothing: a buffer no feature published to draws `Drawn::default()`.
pub(crate) fn drawn<'a>(buffer: &Entity<Buffer>, cx: &'a App) -> Drawn<'a> {
    let Some(entry) = cx
        .try_global::<Decorations>()
        .and_then(|decorations| decorations.entries.get(&buffer.entity_id()))
    else {
        return Drawn::default();
    };
    Drawn {
        log: &entry.log,
        layers: &entry.layers,
        at: buffer.read(cx).edit_mark(),
    }
}

#[cfg(any(test, feature = "bench"))]
impl<'a> Drawn<'a> {
    pub(crate) fn for_tests(
        layers: &'a [HeardLayer<MarkStyle>],
        log: &'a RevisionLog,
        at: EditMark,
    ) -> Self {
        Self { log, layers, at }
    }
}

impl Drawn<'_> {
    /// What a layout records, `None` while a layer with marks trails the buffer: it draws none
    /// of them, and the `sync` that brings it back logs only a `Shift`.
    pub(crate) fn revision(&self) -> Option<u64> {
        let stale = self
            .layers
            .iter()
            .map(HeardLayer::layer)
            .any(|layer| layer.trails(self.at));
        (!stale).then(|| self.log.revision())
    }

    /// The ranges of `buffer`'s text whose colours may differ from those drawn at `revision`, as
    /// `RevisionLog::changed_since`; `None` too when either revision is `None`.
    pub(crate) fn changed_since(
        &self,
        revision: Option<u64>,
        buffer: &Buffer,
    ) -> Option<Vec<Range<ByteOffset>>> {
        self.revision()?;
        self.log.changed_since(revision?, buffer)
    }

    /// The fresh layers' colours over `line`, clipped to it, by rank: a later one paints over.
    pub(crate) fn colors_in(
        &self,
        line: Range<ByteOffset>,
    ) -> Vec<(Range<ByteOffset>, ColorToken)> {
        self.layers
            .iter()
            .map(HeardLayer::layer)
            .filter(|layer| layer.at() == self.at)
            .flat_map(|layer| layer.marks_in(line.clone()))
            .filter_map(|(mark, style)| Some((mark, style.color?)))
            .collect()
    }
}
