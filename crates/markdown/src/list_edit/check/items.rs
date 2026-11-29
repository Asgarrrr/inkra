//! Condition 1: the result's items are the plan's, each in its planned place (list editing spec,
//! D10). It reads the items whose markers lie in the window; those above it are their old ones.

use super::cursors::span;
use super::{Changed, Check, Who, unmapped};
use crate::list_edit::{Doc, Kind};
use crate::spans::line_start;
use crate::splice::Map;

impl Check<'_> {
    /// Condition 1: the result's items are the old ones the plan keeps, at their mapped or planned
    /// markers, and the added ones, each with its intended parent, and its intended previous
    /// sibling where the plan places it or a hunk writes its number (R1). A line that reads a
    /// fallback item in either parse may open an item or not; one the plan does not name opens
    /// under the line's intended holder (R2).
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
        let mut expected = expected.into_iter().peekable();
        let mut who = Vec::with_capacity(opened.len());
        for at in opened.clone() {
            let marker = new[at].marker.get();
            while let Some((absent, _)) = expected.next_if(|&(want, _)| want < marker) {
                if !self.new_fallback(absent) {
                    return false;
                }
            }
            match expected.next_if(|&(want, _)| want == marker) {
                Some((_, named)) => who.push(named),
                None => match self.old_fallback(marker) {
                    Some(line) => who.push(Who::Fallback(line)),
                    None => return false,
                },
            }
        }
        if !expected.all(|(absent, _)| self.new_fallback(absent)) {
            return false;
        }
        self.who = who;
        opened.into_iter().all(|at| self.placed(at))
    }

    /// Result item `at`'s item in the plan: an item above the window is its old one.
    pub(super) fn who(&self, at: usize) -> Who {
        at.checked_sub(self.above)
            .map_or(Who::Old(at), |at| self.who[at])
    }

    /// Whether result item `at` has the parent the plan means for it, and the previous sibling
    /// where the plan means one.
    fn placed(&self, at: usize) -> bool {
        let item = &self.new.markdown.structure.items[at];
        let who = self.who(at);
        let line = line_start(self.new.text, item.marker.get());
        let parent = item.parent().map(|parent| self.who(parent));
        parent == self.parent(who, line) && self.follows(who, at)
    }

    /// The parent the plan means for `who`, its marker on the result's line starting at `line`. An
    /// item the plan does not place has the parent its line's holder derives from: its old parent,
    /// or for an item it does not name, the old holder of the fallback line it opens on.
    fn parent(&self, who: Who, line: usize) -> Option<Who> {
        let old = &self.old.markdown.structure.items;
        let held = match who {
            Who::New(at) => return self.plan.added[at].place.parent,
            Who::Old(at) => match self.plan.change(at).and_then(|changed| changed.place) {
                Some(place) => return place.parent,
                None => old[at].parent(),
            },
            Who::Fallback(start) => self.old.line_at(start).holder(),
        };
        self.intended(held.map(Who::Old), line)
    }

    /// Whether result item `at`, the plan's `who`, follows the previous sibling the plan means, where
    /// it means one: for an item it places, and for an ordered one whose number a hunk writes (R1).
    fn follows(&self, who: Who, at: usize) -> bool {
        let old = &self.old.markdown.structure.items;
        let meant = match who {
            Who::New(added) => self.plan.added[added].place.previous,
            Who::Old(item) => match self.plan.change(item) {
                Some(Changed {
                    place: Some(place), ..
                }) => place.previous,
                Some(Changed {
                    marker: Some(_), ..
                }) if matches!(
                    Kind::at(self.old.text, old[item].marker.get()),
                    Kind::Number { .. }
                ) =>
                {
                    self.old.previous_sibling(item).map(Who::Old)
                }
                _ => return true,
            },
            Who::Fallback(_) => return true,
        };
        meant == self.new.previous_sibling(at).map(|above| self.who(above))
    }

    /// Whether the result reads a fallback item at `marker`, where no item opens.
    fn new_fallback(&self, marker: usize) -> bool {
        fallback_at(self.new, marker)
    }

    /// The start of the old line whose fallback item lies at result offset `marker`, when the map
    /// places one there.
    fn old_fallback(&self, marker: usize) -> Option<usize> {
        let at = unmapped(self.hunks, marker)?;
        fallback_at(self.old, at).then(|| self.old.line_at(at).range.start)
    }
}

/// Whether `doc` reads a fallback item whose marker is at `marker`, on a line no item opens on.
fn fallback_at(doc: Doc<'_>, marker: usize) -> bool {
    let line = doc.line_at(marker);
    let items = &doc.markdown.structure.items;
    let next = items.partition_point(|item| item.marker.get() < line.range.start);
    let opens = items
        .get(next)
        .is_some_and(|item| item.marker.get() <= line.range.end);
    !opens
        && line
            .empty_fallback()
            .is_some_and(|empty| empty.marker == marker)
}
