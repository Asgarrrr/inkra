//! The walk: the siblings of a list below an edit, counted on under the stop rule, padded, each
//! with the width shift its marker makes (list editing spec, D6, D7).

use super::check::{Place, Who};
use super::indent::rewrite;
use super::plans::Batch;
use super::{Doc, Kind};
use crate::items::columns::Indent;
use crate::spans::line_start;

/// Where a walk starts, as its caller answers D6's start rule.
#[derive(Clone, Copy)]
pub(super) struct Start {
    pub(super) first: usize,
    /// The marker `first` gets, as `Kind::nth` writes it: a restart's `1`, unpadded, or a join's
    /// next number at the joined digit count. The siblings below count on at that digit count.
    pub(super) marker: (Kind, u64),
    /// Where `first` sits in the result; each sibling below follows the one above.
    pub(super) place: Place,
}

/// The siblings from `start.first` on, before item `end`, while each was the one above plus one
/// before the edit; `start.first` passes as its caller placed it. Each marker lands at `target`,
/// its old block already moved by `by`, and its other lines take its content's move (D6, D7).
pub(super) fn walk(
    doc: Doc<'_>,
    start: Start,
    end: usize,
    (target, by): (Indent, isize),
    batch: &mut Batch,
) {
    let items = &doc.markdown.structure.items;
    let (kind, first_step) = start.marker;
    let mut place = start.place;
    let mut sibling = Some(start.first);
    let mut above: Option<u64> = None;
    for step in first_step.. {
        let Some(at) = sibling.filter(|&at| at < end) else {
            return;
        };
        let own = Kind::at(doc.text, items[at].marker.get());
        let Kind::Number { value, .. } = own else {
            return;
        };
        if above.is_some_and(|above| value != above + 1) {
            return;
        }
        above = Some(value);
        let line = line_start(doc.text, items[at].marker.get());
        batch.line(line, (target - doc.marker_indent(at)) - by);
        let (_, shift) = rewrite(doc, at, target, written(own, (kind, step)), batch);
        batch.lines(doc.line_at(line).held(at), shift - by);
        batch.renumber(at, place);
        place.previous = Some(Who::Old(at));
        sibling = doc.next_sibling(at);
    }
}

/// The marker a walked sibling takes: its own bytes when its number keeps its value (S3), else
/// the walk's count.
fn written(own: Kind, counted: (Kind, u64)) -> (Kind, u64) {
    let number = |(kind, step): (Kind, u64)| match kind {
        Kind::Number {
            value, delimiter, ..
        } => Some((value + step, delimiter)),
        Kind::Bullet(_) => None,
    };
    if number((own, 0)) == number(counted) {
        (own, 0)
    } else {
        counted
    }
}

#[cfg(test)]
mod tests;
