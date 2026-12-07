//! Condition 1: the result's items are the plan's, each in its planned place (list editing spec,
//! D10). It reads the items whose markers lie in the window; those above it are their old ones.

use super::cursors::span;
use super::lines::fallback;
use super::{Changed, Check, Who};
use crate::list_edit::{Doc, Kind};
use crate::spans::line_start;
use crate::splice::Map;

/// What condition 1 finds each result item to be in the plan; condition 3 reads it.
pub(super) struct Assignment {
    /// The result items above the window, each its old item.
    above: usize,
    /// Each result item's item in the plan from `above` on, by index.
    who: Vec<Who>,
    /// The transient items the result reads as no item, sorted.
    absent: Vec<usize>,
}

impl Assignment {
    /// Result item `at`'s item in the plan: an item above the window is its old one.
    pub(super) fn who(&self, at: usize) -> Who {
        at.checked_sub(self.above)
            .map_or(Who::Old(at), |at| self.who[at])
    }
}

impl Check<'_> {
    /// Condition 1: the result's items are the old ones the plan keeps, at their mapped or planned
    /// markers, and the added ones, each with its intended parent, and its intended previous
    /// sibling where the plan places it or a hunk writes its number (R1). A line that reads a
    /// fallback item in either parse may open an item or not; one the plan does not name opens
    /// under the line's intended holder (R2). Returns each result item's item in the plan when it
    /// holds.
    pub(super) fn items(&self) -> Option<Assignment> {
        let (plan, hunks) = (self.plan, self.hunks);
        let old = &self.old.markdown.structure.items;
        let new = &self.new.markdown.structure.items;
        let marker = |item: &crate::Item| item.marker.get();
        let (kept, opened) = (
            span(old, &self.window.old, marker),
            span(new, &self.window.new, marker),
        );
        let mut map = Map::new(hunks);
        let mut expected = Vec::with_capacity(kept.len() + plan.added.len());
        for at in kept {
            if plan.removal(at).is_some() {
                continue;
            }
            let marker = plan.marker_of(&mut map, at, old[at].marker.get())?;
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
                if !fallback_at(self.new, absent) {
                    return None;
                }
            }
            match expected.next_if(|&(want, _)| want == marker) {
                Some((_, named)) => who.push(named),
                None => who.push(Who::Fallback(self.old_fallback(marker)?)),
            }
        }
        if !expected.all(|(absent, _)| fallback_at(self.new, absent)) {
            return None;
        }
        let mut present: Vec<usize> = who
            .iter()
            .filter_map(|&who| match who {
                Who::Old(at) => Some(at),
                Who::New(_) | Who::Fallback(_) => None,
            })
            .collect();
        present.sort_unstable();
        let absent = plan
            .transient
            .iter()
            .copied()
            .filter(|at| present.binary_search(at).is_err())
            .collect();
        let assignment = Assignment {
            above: opened.start,
            who,
            absent,
        };
        opened
            .into_iter()
            .all(|at| self.placed(&assignment, at))
            .then_some(assignment)
    }

    /// Whether result item `at` has the parent the plan means for it, and the previous sibling
    /// where the plan means one.
    fn placed(&self, assignment: &Assignment, at: usize) -> bool {
        let item = &self.new.markdown.structure.items[at];
        let who = assignment.who(at);
        let line = line_start(self.new.text, item.marker.get());
        let parent = item.parent().map(|parent| assignment.who(parent));
        let meant = self.past_transient(assignment, self.parent(who, line), line);
        parent == meant && self.follows(assignment, who, at)
    }

    /// `holder`, or past each transient item the result reads as no item, the parent the plan
    /// means for it: such an item leaves its lines and children to that parent (D8).
    pub(super) fn past_transient(
        &self,
        assignment: &Assignment,
        mut holder: Option<Who>,
        line: usize,
    ) -> Option<Who> {
        while let Some(Who::Old(at)) = holder
            && assignment.absent.binary_search(&at).is_ok()
        {
            holder = self.parent(Who::Old(at), line);
        }
        holder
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

    /// Whether result item `at`, the plan's `who`, follows the previous sibling the plan means,
    /// where it means one: for an item it places, and for one whose marker a hunk writes, a number
    /// in either parse (R1).
    fn follows(&self, assignment: &Assignment, who: Who, at: usize) -> bool {
        let old = &self.old.markdown.structure.items;
        let new = &self.new.markdown.structure.items;
        let number = |doc: Doc<'_>, item: &crate::Item| {
            matches!(Kind::at(doc.text, item.marker.get()), Kind::Number { .. })
        };
        let meant = match who {
            Who::New(added) => self.plan.added[added].place.previous,
            Who::Old(item) => match self.plan.change(item) {
                Some(Changed {
                    place: Some(place), ..
                }) => place.previous,
                Some(Changed {
                    marker: Some(_), ..
                }) if number(self.old, &old[item]) || number(self.new, &new[at]) => {
                    self.old.previous_sibling(item).map(Who::Old)
                }
                _ => return true,
            },
            Who::Fallback(_) => return true,
        };
        meant
            == self
                .new
                .previous_sibling(at)
                .map(|above| assignment.who(above))
    }

    /// The start of the old line whose fallback item lies at result offset `marker`, when the map
    /// places one there.
    fn old_fallback(&self, marker: usize) -> Option<usize> {
        let at = Map::new(self.hunks).back(marker)?;
        fallback_at(self.old, at).then(|| self.old.line_at(at).range.start)
    }
}

/// Whether `doc` reads a fallback item whose marker is at `marker`.
fn fallback_at(doc: Doc<'_>, marker: usize) -> bool {
    let line = doc.line_at(marker);
    let items = &doc.markdown.structure.items;
    let before = items.partition_point(|item| item.marker.get() < line.range.start);
    fallback(&line, before).is_some_and(|empty| empty.marker == marker)
}
