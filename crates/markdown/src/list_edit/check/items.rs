//! Condition 1: the result's items are the plan's, each in its planned place (list editing spec,
//! D10). It reads the items whose markers lie in the window; those above it are their old ones.

use super::cursors::span;
use super::{Check, Place, Who};
use crate::splice::Map;

impl Check<'_> {
    /// Condition 1: the result's items are the old ones the plan keeps, at their mapped or planned
    /// markers, and the added ones, each with its intended parent and previous sibling.
    pub(super) fn items(&mut self) -> bool {
        let (plan, hunks) = (self.plan, self.hunks);
        let old = &self.old.markdown.structure.items;
        let new = &self.new.markdown.structure.items;
        let marker = |item: &crate::Item| item.marker.get();
        let (kept, opened) = (
            span(old, &self.window.old, marker),
            span(new, &self.window.new, marker),
        );
        self.above = opened.start;
        let mut map = Map::new(hunks);
        let mut expected = Vec::with_capacity(kept.len() + plan.added.len());
        for at in kept {
            if plan.removal(at).is_some() {
                continue;
            }
            let Some(marker) = plan.marker_of(hunks, at, old[at].marker.get(), |at| map.at(at))
            else {
                return false;
            };
            expected.push((marker, Who::Old(at)));
        }
        let added = plan.added.iter().enumerate();
        expected.extend(added.map(|(at, added)| (added.marker.get(), Who::New(at))));
        expected.sort_by_key(|&(marker, _)| marker);
        let opens = expected.len() == opened.len()
            && expected
                .iter()
                .zip(&new[opened.clone()])
                .all(|(&(marker, _), item)| item.marker.get() == marker);
        self.who = expected.into_iter().map(|(_, who)| who).collect();
        opens
            && opened
                .into_iter()
                .all(|at| self.placed(at) == self.place(self.who(at)))
    }

    /// Result item `at`'s item in the plan: an item above the window is its old one.
    pub(super) fn who(&self, at: usize) -> Who {
        at.checked_sub(self.above)
            .map_or(Who::Old(at), |at| self.who[at])
    }

    /// Where result item `at` sits, in the plan's items.
    fn placed(&self, at: usize) -> Place {
        let item = &self.new.markdown.structure.items[at];
        Place {
            parent: item.parent().map(|parent| self.who(parent)),
            previous: self.new.previous_sibling(at).map(|above| self.who(above)),
        }
    }

    /// Where the plan means `who` to sit.
    fn place(&self, who: Who) -> Place {
        let at = match who {
            Who::New(at) => return self.plan.added[at].place,
            Who::Old(at) => at,
        };
        if let Some(place) = self.plan.change(at).and_then(|changed| changed.place) {
            return place;
        }
        let parent = self.old.markdown.structure.items[at].parent();
        let previous = self.old.previous_sibling(at);
        debug_assert!(
            [parent, previous]
                .into_iter()
                .flatten()
                .all(|kept| self.plan.removal(kept).is_none()),
            "the plan keeps item {at} beside a removed item"
        );
        Place {
            parent: parent.map(Who::Old),
            previous: previous.map(Who::Old),
        }
    }
}
