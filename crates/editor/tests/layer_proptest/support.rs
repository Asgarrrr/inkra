//! The steps, strategies and publishes the layer properties share.

use std::ops::Range;

use inkra_editor::{Layer, Lost};
use inkra_text::{Buffer, ByteOffset, EditMark, Splice};
use proptest::prelude::*;

#[derive(Debug, Clone)]
pub(crate) enum Step {
    Publish(Chunk),
    /// Several splices, one catch-up.
    Edit(Vec<(usize, usize, String)>),
}

pub(crate) type Edits = Vec<(usize, usize, String)>;

/// A chunk's two bounds and its marks' bounds, each a pick among the char boundaries.
#[derive(Debug, Clone)]
pub(crate) struct Chunk {
    pub(crate) bounds: (usize, usize),
    pub(crate) marks: Vec<(usize, u8)>,
}

pub(crate) fn text_strategy() -> impl Strategy<Value = String> {
    prop_oneof![
        "[a-z]{1,3}",
        Just("é".to_string()),
        Just("日".to_string()),
        Just("🎉".to_string()),
        Just("e\u{301}".to_string()),
    ]
}

pub(crate) fn chunk_strategy() -> impl Strategy<Value = Chunk> {
    (
        (any::<usize>(), any::<usize>()),
        prop::collection::vec((any::<usize>(), 0u8..3), 0..8),
    )
        .prop_map(|(bounds, marks)| Chunk { bounds, marks })
}

pub(crate) fn edits_strategy() -> impl Strategy<Value = Edits> {
    prop::collection::vec(
        (any::<usize>(), 0usize..4, prop::option::of(text_strategy()))
            .prop_map(|(at, len, text)| (at, len, text.unwrap_or_default())),
        1..4,
    )
}

pub(crate) fn step_strategy() -> impl Strategy<Value = Step> {
    prop_oneof![
        chunk_strategy().prop_map(Step::Publish),
        edits_strategy().prop_map(Step::Edit),
    ]
}

/// The char boundary `pick` lands on among those in `range`, both ends included.
pub(crate) fn boundary(text: &str, range: Range<usize>, pick: usize) -> usize {
    let boundaries: Vec<usize> = (range.start..=range.end)
        .filter(|&index| text.is_char_boundary(index))
        .collect();
    boundaries[pick % boundaries.len()]
}

pub(crate) fn ordered(text: &str, range: Range<usize>, (a, b): (usize, usize)) -> Range<usize> {
    let (a, b) = (boundary(text, range.clone(), a), boundary(text, range, b));
    a.min(b)..a.max(b)
}

pub(crate) fn span(range: Range<usize>) -> Range<ByteOffset> {
    ByteOffset::new(range.start)..ByteOffset::new(range.end)
}

/// A publish computed against the text at `at`, delivered whenever.
#[derive(Clone)]
pub(crate) struct Publish {
    pub(crate) chunk: Range<usize>,
    pub(crate) marks: Vec<(Range<ByteOffset>, u8)>,
    pub(crate) at: EditMark,
}

impl Publish {
    /// `chunk`'s marks over `range` of `buffer`'s text now.
    pub(crate) fn new(buffer: &Buffer, range: Range<usize>, chunk: &Chunk) -> Self {
        let text = buffer.text();
        let mut bounds: Vec<usize> = chunk
            .marks
            .iter()
            .map(|&(pick, _)| boundary(text, range.clone(), pick))
            .collect();
        bounds.sort_unstable();
        bounds.dedup();
        let marks = bounds
            .as_chunks()
            .0
            .iter()
            .zip(&chunk.marks)
            .map(|(&[start, end], &(_, style))| (span(start..end), style))
            .collect();
        Self {
            chunk: range,
            marks,
            at: buffer.edit_mark(),
        }
    }

    /// Over the whole of `buffer`'s text now.
    pub(crate) fn whole(buffer: &Buffer, chunk: &Chunk) -> Self {
        Self::new(buffer, 0..buffer.text().len(), chunk)
    }

    /// Delivers the chunk, or with `removal`, empties its range.
    pub(crate) fn land(
        self,
        layer: &mut Layer<u8>,
        buffer: &Buffer,
        removal: bool,
    ) -> Result<Option<Range<ByteOffset>>, Lost> {
        if removal {
            layer.publish(buffer, vec![span(self.chunk)], Vec::new(), self.at)
        } else {
            self.deliver(layer, buffer)
        }
    }

    pub(crate) fn deliver(
        self,
        layer: &mut Layer<u8>,
        buffer: &Buffer,
    ) -> Result<Option<Range<ByteOffset>>, Lost> {
        let chunk = (span(self.chunk), 0, self.marks);
        layer.publish(buffer, Vec::new(), vec![chunk], self.at)
    }
}

/// Publishes `chunk` at the buffer's edit mark; returns its range.
pub(crate) fn publish(
    layer: &mut Layer<u8>,
    buffer: &Buffer,
    chunk: &Chunk,
) -> Result<Range<usize>, TestCaseError> {
    let text = buffer.text();
    let range = ordered(text, 0..text.len(), chunk.bounds);
    let published = Publish::new(buffer, range.clone(), chunk).deliver(layer, buffer);
    prop_assert!(published.is_ok(), "{:?}", published);
    Ok(range)
}

/// Replaces `len` chars from the boundary `at` picks inside `range` with `text`.
pub(crate) fn edit(buffer: &mut Buffer, range: Range<usize>, at: usize, len: usize, text: &str) {
    let start = boundary(buffer.text(), range.clone(), at);
    let end = (start..=range.end)
        .filter(|&index| buffer.text().is_char_boundary(index))
        .nth(len)
        .unwrap_or(range.end);
    buffer.transact(|buffer| buffer.replace(span(start..end), text));
}

/// Applies `edits` one after another, each anywhere in the text.
pub(crate) fn edit_all(buffer: &mut Buffer, edits: &Edits) {
    for (at, len, text) in edits {
        let all = 0..buffer.text().len();
        edit(buffer, all, *at, *len, text);
    }
}

pub(crate) fn tags(layer: &Layer<u8>) -> Vec<(Range<ByteOffset>, Option<u64>)> {
    layer.chunks().collect()
}

pub(crate) fn marks(layer: &Layer<u8>, buffer: &Buffer) -> Vec<(Range<usize>, u8)> {
    marks_in(layer, 0..buffer.text().len())
}

/// Each byte's style, `None` where no mark covers it.
pub(crate) fn styles(layer: &Layer<u8>, buffer: &Buffer) -> Vec<Option<u8>> {
    let mut styles = vec![None; buffer.text().len()];
    for (range, style) in marks(layer, buffer) {
        styles[range].fill(Some(style));
    }
    styles
}

/// Each new byte's index in the text before `splices`, `None` for a byte they inserted.
pub(crate) fn provenance(
    splices: impl Iterator<Item = Splice>,
    old_len: usize,
) -> Vec<Option<usize>> {
    let mut provenance: Vec<_> = (0..old_len).map(Some).collect();
    for splice in splices {
        let at = splice.at.get();
        provenance.splice(
            at..at + splice.removed_len,
            std::iter::repeat_n(None, splice.inserted_len),
        );
    }
    provenance
}

/// Runs `steps`, publishing at the buffer's edit mark and editing without catching up.
pub(crate) fn prepare(
    layer: &mut Layer<u8>,
    buffer: &mut Buffer,
    steps: Vec<Step>,
) -> Result<(), TestCaseError> {
    for step in steps {
        match step {
            Step::Publish(chunk) => {
                publish(layer, buffer, &chunk)?;
            }
            Step::Edit(edits) => edit_all(buffer, &edits),
        }
    }
    Ok(())
}

pub(crate) fn marks_in(layer: &Layer<u8>, range: Range<usize>) -> Vec<(Range<usize>, u8)> {
    layer
        .marks_in(span(range))
        .map(|(range, &style)| (range.start.get()..range.end.get(), style))
        .collect()
}

/// From the first to the last mark in one list and not the other, `None` when they hold the same.
pub(crate) fn differing(
    before: &[(Range<usize>, u8)],
    after: &[(Range<usize>, u8)],
) -> Option<Range<usize>> {
    let only: Vec<_> = before
        .iter()
        .filter(|mark| !after.contains(mark))
        .chain(after.iter().filter(|mark| !before.contains(mark)))
        .map(|(mark, _)| mark.clone())
        .collect();
    let start = only.iter().map(|mark| mark.start).min()?;
    let end = only.iter().map(|mark| mark.end).max()?;
    Some(start..end)
}
