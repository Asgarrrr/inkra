use std::collections::{BTreeMap, HashMap};

use inkra_vault::EntryId;

use super::WordsSnapshot;
use crate::words::ordinal::Ordinal;

impl WordsSnapshot {
    /// Every visible `(word, note)` and its count, checking the store's invariants on the way.
    pub(crate) fn entries(&self) -> BTreeMap<(String, EntryId), u32> {
        let ids: HashMap<Ordinal, EntryId> =
            self.ordinals.iter().map(|(&id, &o)| (o, id)).collect();
        assert_eq!(ids.len(), self.ordinals.len(), "an ordinal names two notes");
        let visible = |ordinal: &Ordinal| {
            let Some(&id) = ids.get(ordinal) else {
                panic!("{ordinal:?} is visible but no note holds it");
            };
            id
        };
        self.tiers.check();
        let mut entries = BTreeMap::new();
        for (word, postings) in self.tiers.segment().words() {
            for (ordinal, count) in
                postings.filter(|&(ordinal, _)| self.tiers.alive().contains(ordinal))
            {
                let seen = entries.insert((word.to_owned(), visible(&ordinal)), count);
                assert!(seen.is_none(), "{word:?} of {ordinal:?} is visible twice");
            }
        }
        for (ordinal, words) in self.tiers.fresh().iter() {
            for (word, count) in words.iter() {
                let seen = entries.insert((word.to_owned(), visible(ordinal)), count);
                assert!(seen.is_none(), "{word:?} of {ordinal:?} is visible twice");
            }
        }
        entries
    }
}
