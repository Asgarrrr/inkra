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
    /// The number `first` gets, as `Kind::nth` writes it: a restart's `1`, unpadded, a join's next
    /// number at the joined digit count, or a kept list's next number.
    pub(super) marker: (Kind, u64),
    /// Where `first` sits in the result; each sibling below follows the one above.
    pub(super) place: Place,
    /// The number `first` followed in its old list, which the stop rule reads; `None` passes it as
    /// its caller placed it (S1, S4).
    pub(super) after: Option<u64>,
    pub(super) pad: Pad,
}

/// The digits a walked number is written with (D6, padding).
#[derive(Clone, Copy)]
pub(super) enum Pad {
    /// `Start::marker`'s digit count: a restart's, unpadded, or the joined list's (P2, D-c).
    Run,
    /// The sibling's own: its leading zeros stay, as wide as they were (P4).
    Own,
}

/// The siblings from `start.first` on, before item `end` and the first the batch already writes,
/// while each was the one above plus one before the edit. Each marker lands at `moved`'s indent,
/// its old block already moved by its columns, or stays where it is with `None`; its other lines
/// take its content's move (D6, D7).
pub(super) fn walk(
    doc: Doc<'_>,
    start: Start,
    end: usize,
    moved: Option<(Indent, isize)>,
    batch: &mut Batch,
) {
    let items = &doc.markdown.structure.items;
    let (kind, first_step) = start.marker;
    let mut place = start.place;
    let mut sibling = Some(start.first);
    let mut above = start.after;
    for step in first_step.. {
        let Some(at) = sibling.filter(|&at| at < end && !batch.writes(at)) else {
            return;
        };
        let own = marker_kind(doc, at);
        let Kind::Number { value, .. } = own else {
            return;
        };
        if above.is_some_and(|above| value != above + 1) {
            return;
        }
        above = Some(value);
        let (target, by) = moved.unwrap_or((doc.marker_indent(at), 0));
        let line = line_start(doc.text, items[at].marker.get());
        batch.line(line, (target - doc.marker_indent(at)) - by);
        let (_, shift) = rewrite(
            doc,
            at,
            target,
            written(own, (kind, step), start.pad),
            batch,
        );
        batch.lines(doc.line_at(line).held(at), shift - by);
        batch.renumber(at, place);
        place.previous = Some(Who::Old(at));
        sibling = doc.next_sibling(at);
    }
}

/// The walk down `item`'s list from its next sibling, which takes `marker` and follows `previous`
/// in the result; before the edit it followed `item`. It runs once the batch is built (D6).
pub(super) fn count_on(
    doc: Doc<'_>,
    item: usize,
    marker: (Kind, u64),
    previous: Option<Who>,
    batch: &mut Batch,
) {
    let items = &doc.markdown.structure.items;
    let Some(first) = doc.next_sibling(item) else {
        return;
    };
    let after = match marker_kind(doc, item) {
        Kind::Number { value, .. } => Some(value),
        Kind::Bullet(_) => None,
    };
    let start = Start {
        first,
        marker,
        place: Place {
            parent: items[item].parent().map(Who::Old),
            previous,
        },
        after,
        pad: Pad::Own,
    };
    batch.queue_walk(items[first].list(), start);
}

/// Item `at`'s marker.
pub(super) fn marker_kind(doc: Doc<'_>, at: usize) -> Kind {
    Kind::at(doc.text, doc.markdown.structure.items[at].marker.get())
}

/// The marker a walked sibling takes: its own bytes when its number keeps its value (S3), else
/// the walk's count, padded as `pad` says.
fn written(own: Kind, (kind, step): (Kind, u64), pad: Pad) -> (Kind, u64) {
    let (
        Kind::Number {
            value: was,
            digits: width,
            delimiter: was_delimiter,
        },
        Kind::Number {
            value,
            digits,
            delimiter,
        },
    ) = (own, kind)
    else {
        return (kind, step);
    };
    if (was, was_delimiter) == (value + step, delimiter) {
        return (own, 0);
    }
    let unpadded = Kind::Number {
        value: was,
        digits: 1,
        delimiter: was_delimiter,
    };
    let digits = match pad {
        Pad::Run => digits,
        Pad::Own if own.width(0) > unpadded.width(0) => width,
        Pad::Own => 1,
    };
    let counted = Kind::Number {
        value: value + step,
        digits,
        delimiter,
    };
    (counted, 0)
}

#[cfg(test)]
mod tests;
