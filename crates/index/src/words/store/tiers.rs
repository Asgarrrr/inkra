use std::sync::Arc;

use super::Fresh;
use crate::words::NoteWords;
use crate::words::ordinal::{Alive, Ordinal};
use crate::words::segment::Segment;

/// The words in two tiers: one merged segment and the bits of its live notes, then the notes set
/// since. Cloning is two `Arc` bumps and the fresh shards'.
#[derive(Clone, Default)]
pub(in crate::words) struct Tiers {
    pub(in crate::words) segment: Arc<Segment>,
    /// An ordinal is here, in `fresh`, or in neither (a note with no words); never in both.
    pub(in crate::words) alive: Arc<Alive>,
    pub(in crate::words) fresh: Fresh,
}

impl Tiers {
    /// The words of `ordinal`'s note, repeats counted: from the segment while alive, else fresh.
    pub(in crate::words) fn length(&self, ordinal: Ordinal) -> u32 {
        if self.alive.contains(ordinal) {
            self.segment.length(ordinal)
        } else {
            self.fresh.get(ordinal).map_or(0, |words| words.length())
        }
    }

    /// The notes with words.
    pub(in crate::words) fn live(&self) -> usize {
        self.alive.len() + self.fresh.len()
    }

    /// The notes the segment holds that are no longer alive.
    pub(in crate::words) fn dead(&self) -> usize {
        self.segment.notes() - self.alive.len()
    }

    /// The segment's alive postings plus the fresh ones, and the ordinals the result holds.
    pub(in crate::words) fn merge(&self) -> (Segment, Alive) {
        let mut fresh: Vec<(Ordinal, &NoteWords)> = self
            .fresh
            .iter()
            .map(|(&ordinal, words)| (ordinal, &**words))
            .collect();
        fresh.sort_unstable_by_key(|&(ordinal, _)| ordinal);
        let segment = self.segment.merge(&self.alive, &fresh);
        let live = self
            .alive
            .iter()
            .chain(fresh.iter().map(|&(ordinal, _)| ordinal))
            .collect();
        (segment, live)
    }
}
