use std::collections::HashSet;
use std::mem;
use std::sync::Arc;

use super::Fresh;
use crate::words::NoteWords;
use crate::words::ordinal::{Alive, Ordinal};
use crate::words::segment::Segment;

/// The words in two tiers: one merged segment and the bits of its live notes, then the notes set
/// since. Cloning is two `Arc` bumps and the fresh shards'.
///
/// Its writes keep three rules: an ordinal is never both alive and fresh, the segment holds every
/// alive ordinal, and a fresh entry is never empty.
#[derive(Clone, Default)]
pub(in crate::words) struct Tiers {
    segment: Arc<Segment>,
    alive: Arc<Alive>,
    fresh: Fresh,
}

impl Tiers {
    /// A restored segment and its alive ordinals, nothing fresh.
    ///
    /// # Panics
    ///
    /// If more ordinals are alive than the segment holds.
    pub(super) fn restore(segment: Segment, alive: Alive) -> Self {
        assert!(alive.len() <= segment.notes(), "more alive than held");
        Self {
            segment: Arc::new(segment),
            alive: Arc::new(alive),
            fresh: Fresh::default(),
        }
    }

    /// Replaces `ordinal`'s words, holding none for an empty set; returns the length it hid.
    pub(super) fn set(&mut self, ordinal: Ordinal, words: NoteWords) -> u32 {
        let hidden = self.hide(ordinal);
        if !words.is_empty() {
            self.fresh.insert(ordinal, Arc::new(words));
        }
        hidden
    }

    /// Clears `ordinal`'s bit and drops its fresh entry, copying each only when it held it;
    /// returns the length it had.
    pub(super) fn hide(&mut self, ordinal: Ordinal) -> u32 {
        let length = self.length(ordinal);
        if self.alive.contains(ordinal) {
            Arc::make_mut(&mut self.alive).remove(ordinal);
        }
        self.fresh.remove(ordinal);
        length
    }

    /// Swaps in a merge of `segment` holding `live`; the `touched` ordinals keep their fresh
    /// words, as writes since the merge started win. Returns the tiers replaced.
    pub(super) fn apply(
        &mut self,
        segment: Segment,
        mut live: Alive,
        touched: &HashSet<Ordinal>,
    ) -> Self {
        for &ordinal in touched {
            live.remove(ordinal);
        }
        let fresh: Fresh = touched
            .iter()
            .filter_map(|&ordinal| Some((ordinal, Arc::clone(self.fresh.get(ordinal)?))))
            .collect();
        mem::replace(
            self,
            Self {
                segment: Arc::new(segment),
                alive: Arc::new(live),
                fresh,
            },
        )
    }

    #[inline]
    pub(in crate::words) fn segment(&self) -> &Arc<Segment> {
        &self.segment
    }

    #[inline]
    pub(in crate::words) fn alive(&self) -> &Arc<Alive> {
        &self.alive
    }

    #[inline]
    pub(in crate::words) fn fresh(&self) -> &Fresh {
        &self.fresh
    }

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

    /// Panics unless the three rules hold.
    #[cfg(test)]
    pub(super) fn check(&self) {
        let mut held = HashSet::new();
        for (_, postings) in self.segment.words() {
            held.extend(postings.map(|(ordinal, _)| ordinal));
        }
        assert_eq!(held.len(), self.segment.notes());
        assert!(
            self.alive.iter().all(|ordinal| held.contains(&ordinal)),
            "an alive bit names an ordinal the segment does not hold"
        );
        for (ordinal, words) in self.fresh.iter() {
            assert!(
                !self.alive.contains(*ordinal),
                "{ordinal:?} is alive and fresh"
            );
            assert!(!words.is_empty(), "{ordinal:?} is fresh with no words");
        }
    }
}
