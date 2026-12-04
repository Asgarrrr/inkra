//! How a chunk and its marks follow one splice (decoration layer spec, D3).

use std::ops::Range;

use inkra_text::{ByteOffset, Splice};

use super::{Change, Chunk};

/// D3: what is left of `mark` after `splice`, left and right of the inserted bytes, which it never
/// covers. The two pieces are one when they touch.
fn map_mark(
    mark: Range<ByteOffset>,
    splice: Splice,
) -> (Option<Range<ByteOffset>>, Option<Range<ByteOffset>>) {
    let removed_end = splice.at + splice.removed_len;
    let left = (mark.start < splice.at).then(|| mark.start..mark.end.min(splice.at));
    let kept = mark.start.max(removed_end);
    let right = (kept < mark.end).then(|| {
        kept - splice.removed_len + splice.inserted_len
            ..mark.end - splice.removed_len + splice.inserted_len
    });
    match (left, right) {
        (Some(left), Some(right)) if left.end == right.start => (Some(left.start..right.end), None),
        pieces => pieces,
    }
}

/// As `map_mark`, except that a splice strictly inside `range` grows it (decoration layer spec,
/// deviation 5). Either way at most one piece is left.
fn map_range(range: Range<ByteOffset>, splice: Splice) -> Option<Range<ByteOffset>> {
    if range.start < splice.at && splice.at + splice.removed_len < range.end {
        Some(range.start..range.end - splice.removed_len + splice.inserted_len)
    } else {
        let (left, right) = map_mark(range, splice);
        left.or(right)
    }
}

/// The chunk's range as `map_range` maps it, its marks as `map_mark` does; it keeps its tag unless
/// the splice reaches it.
pub(super) fn map_chunk<S: Clone>(chunk: Chunk<S>, splice: Splice) -> Option<Chunk<S>> {
    let start = chunk.start;
    let tag = chunk.tag.filter(|_| !reaches(&chunk, splice));
    let range = map_range(start..chunk.end(), splice)?;
    let marks = chunk.marks.into_iter().flat_map(|mark| {
        let (left, right) = map_mark(mark.range(start), splice);
        [left, right]
            .into_iter()
            .flatten()
            .map(move |piece| (piece, mark.style.clone()))
    });
    Some(Chunk::new(range, chunk.published, tag, marks))
}

/// Whether `splice` removes one of the chunk's bytes or inserts strictly inside it.
pub(super) fn reaches<S>(chunk: &Chunk<S>, splice: Splice) -> bool {
    chunk.start < splice.at + splice.removed_len && splice.at < chunk.end()
}

/// Moves the start of a chunk `splice` does not reach past what it did before the chunk.
pub(super) fn pass<S>(chunk: &mut Chunk<S>, splice: Splice) {
    if splice.at + splice.removed_len <= chunk.start {
        chunk.start = chunk.start + splice.inserted_len - splice.removed_len;
    }
}

/// `change` mapped through `splices`, `None` once nothing of it is left. A clear follows every
/// splice. A fill only moves its start (code highlighting spec, deviation 12), and lands nothing
/// once a splice reaches it, as its marks are stale (S2b deviation 1).
pub(super) fn follow_all<S>(change: Change<S>, splices: &[Splice]) -> Option<Change<S>> {
    match change {
        Change::Clear(range) => splices
            .iter()
            .try_fold(range, |range, &splice| map_range(range, splice))
            .filter(|range| !range.is_empty())
            .map(Change::Clear),
        Change::Fill(mut chunk) => {
            for &splice in splices {
                if reaches(&chunk, splice) {
                    return None;
                }
                pass(&mut chunk, splice);
            }
            (chunk.len != 0).then_some(Change::Fill(chunk))
        }
    }
}

#[cfg(test)]
mod tests;
