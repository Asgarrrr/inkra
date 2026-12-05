//! How a chunk and its marks follow one splice (decoration layer spec, D3).

use std::ops::Range;

use inkra_text::{ByteOffset, EditMark, Splice};

use super::{Change, Chunk, Published, check};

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
    let tag = chunk
        .tag
        .filter(|_| !reaches(&(start..chunk.end()), splice));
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

/// Whether `splice` removes one of the range's bytes or inserts strictly inside it.
pub(super) fn reaches(range: &Range<ByteOffset>, splice: Splice) -> bool {
    range.start < splice.at + splice.removed_len && splice.at < range.end
}

/// Where the start of a range `splice` does not reach moves: past what it did before the start.
pub(super) fn pass(start: ByteOffset, splice: Splice) -> ByteOffset {
    if splice.at + splice.removed_len <= start {
        start + splice.inserted_len - splice.removed_len
    } else {
        start
    }
}

/// `change`, computed at `at`, mapped through `splices`, `None` once nothing of it is left. A
/// clear follows every splice. A fill only moves its start (code highlighting spec, deviation 12),
/// and lands nothing once a splice reaches it, as its marks are stale (S2b deviation 1); only a
/// fill that lands has its marks checked and becomes a chunk.
pub(super) fn follow_all<S: Clone>(
    change: Change<Published<S>>,
    splices: &[Splice],
    at: EditMark,
) -> Option<Change<Chunk<S>>> {
    match change {
        Change::Clear(range) => splices
            .iter()
            .try_fold(range, |range, &splice| map_range(range, splice))
            .filter(|range| !range.is_empty())
            .map(Change::Clear),
        Change::Fill((range, tag, marks)) => {
            let len = range.end - range.start;
            let mut start = range.start;
            for &splice in splices {
                if reaches(&(start..start + len), splice) {
                    return None;
                }
                start = pass(start, splice);
            }
            (len != 0).then(|| {
                check(&range, &marks);
                let chunk = Chunk::new(range, at, Some(tag), marks);
                Change::Fill(Chunk { start, ..chunk })
            })
        }
    }
}

#[cfg(test)]
mod tests;
