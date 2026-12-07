//! The plans the list commands give the judge: the parse each means its result to have (list
//! editing spec, D10).

use std::collections::{BTreeMap, BTreeSet};
use std::mem;

use inkra_text::{ByteOffset, Hunk};

use super::check::{Added, Changed, Place, Plan, Removed, Who};
use super::renumber::{Start, walk};
use super::shift::Moves;
use super::{Doc, Line};
use crate::splice::Map;

/// Where the old offset `at` lands in the result, as the judge maps it.
pub(super) fn landing(hunks: &[Hunk], at: usize) -> ByteOffset {
    ByteOffset::new(Map::new(hunks).at(at))
}

/// Where item `at` sits in the old parse.
fn place(doc: Doc<'_>, at: usize) -> Place {
    Place {
        parent: doc.markdown.structure.items[at].parent().map(Who::Old),
        previous: doc.previous_sibling(at).map(Who::Old),
    }
}

/// `↩` rule 6: a sibling right after `item`, its marker at `marker` in the result, takes its
/// children and the lines it holds below the caret (D2).
pub(super) fn continued(doc: Doc<'_>, item: usize, marker: usize) -> Plan {
    let own = place(doc, item);
    let added = Added {
        marker: ByteOffset::new(marker),
        place: Place {
            previous: Some(Who::Old(item)),
            ..own
        },
        takes: Some(Who::Old(item)),
    };
    Plan {
        added: vec![added],
        ..Plan::default()
    }
}

/// `↩` rule 7's first candidate: an empty sibling right before `item`, its marker at `marker`
/// in the result (D2).
pub(super) fn before(doc: Doc<'_>, item: usize, marker: usize) -> Plan {
    let own = place(doc, item);
    let added = Added {
        marker: ByteOffset::new(marker),
        place: own,
        takes: None,
    };
    let previous = Some(Who::New(0));
    Plan {
        changed: [Changed::placed(item, Place { previous, ..own })].into(),
        added: vec![added],
        ..Plan::default()
    }
}

/// `↩` on an empty item that holds no line, at the top level or on its parent's marker line: it
/// goes (D3, amendment 1).
pub(super) fn removed(item: usize) -> Plan {
    Plan {
        removed: [Removed { item, heir: None }].into(),
        ..Plan::default()
    }
}

/// `↩` or `⇧⇥` on a fallback item under `holder`: an item at `marker` in the result, after its
/// holder, which takes the rest of the holder's block. At its holder's marker column it continues
/// no paragraph, so it opens (D3, D8; J1 amendment 7).
pub(super) fn outdented_fallback(doc: Doc<'_>, holder: usize, marker: ByteOffset) -> Added {
    Added {
        marker,
        place: Place {
            parent: doc.markdown.structure.items[holder].parent().map(Who::Old),
            previous: Some(Who::Old(holder)),
        },
        takes: Some(Who::Old(holder)),
    }
}

/// The moves a `⇥`, `⇧⇥` or `⌫` batch makes, and the plan they mean as the batch builds them (D4,
/// D5, D10).
#[derive(Default)]
pub(super) struct Batch {
    moves: Moves,
    removed: Vec<Removed>,
    placed: Vec<Placed>,
    /// The siblings its walks renumber and where each goes.
    renumbered: Vec<(usize, Place)>,
    transient: BTreeSet<usize>,
    fallbacks: Vec<Fallback>,
    /// The walk of each list below its edits, by the list's index; each runs once every edit is in.
    walks: BTreeMap<usize, Start>,
}

/// An item a batch moves to `place`, taking `takes`'s lines below its marker; the hunks give its
/// marker.
struct Placed {
    item: usize,
    place: Place,
    takes: Option<Who>,
}

/// A fallback item a batch outdents beside `holder`, by its old marker (D8).
struct Fallback {
    holder: usize,
    marker: usize,
}

impl Batch {
    /// The line starting at `start` moved by `by` columns (D7).
    pub(super) fn line(&mut self, start: usize, by: isize) {
        self.moves.line(start, by);
    }

    /// Each of `lines` moved by `by` columns (D7).
    pub(super) fn lines<'a>(&mut self, lines: impl Iterator<Item = Line<'a>>, by: isize) {
        self.moves.lines(lines, by);
    }

    /// The marker at `at` rewritten as `marker`, when it differs.
    pub(super) fn marker(&mut self, text: &str, at: usize, marker: String) {
        self.moves.marker(text, at, marker);
    }

    /// `hunk`, which no line move overlaps: the markup `⌫` deletes (D5).
    pub(super) fn hunk(&mut self, hunk: Hunk) {
        self.moves.hunk(hunk);
    }

    /// Item `item` removed, its lines given to `heir` (D5).
    pub(super) fn remove(&mut self, item: usize, heir: Option<usize>) {
        let heir = heir.map(Who::Old);
        self.removed.push(Removed { item, heir });
    }

    /// Item `item` moved to `place`, taking `takes`'s lines below its marker. Runs place their items
    /// in document order, which `writes` searches by.
    pub(super) fn place(&mut self, item: usize, place: Place, takes: Option<Who>) {
        debug_assert!(
            self.placed.last().is_none_or(|last| last.item < item),
            "items placed out of document order"
        );
        self.placed.push(Placed { item, place, takes });
    }

    /// Item `item`, walked, at `place` when a hunk rewrites its number: it restarts its list or
    /// follows the one before it, and the judge reads the others' lists nowhere (R1).
    pub(super) fn renumber(&mut self, item: usize, place: Place) {
        self.renumbered.push((item, place));
    }

    /// Item `item`, an empty item the batch moves, may read as no item until text arrives (D8).
    pub(super) fn transient(&mut self, item: usize) {
        self.transient.insert(item);
    }

    /// The fallback item at `marker` outdented beside `holder` (D8), as the plan names it.
    pub(super) fn fallback(&mut self, holder: usize, marker: usize) -> Who {
        self.fallbacks.push(Fallback { holder, marker });
        // The plan adds its fallbacks alone, in this order.
        Who::New(self.fallbacks.len() - 1)
    }

    /// The walk from `start` down list `list`, run once every edit is in, so that it stops at each
    /// item the batch moves (D6). A later run's walk of a list replaces an earlier run's: it counts
    /// the earlier run's items too, so no two walks meet.
    pub(super) fn queue_walk(&mut self, list: usize, start: Start) {
        let replaced = self.walks.insert(list, start);
        debug_assert!(
            replaced.is_none_or(|replaced| replaced.first == start.first),
            "two runs walk one list from two siblings"
        );
    }

    /// Whether the batch moves item `item`; no walk meets another's, so none stops at a renumbered one.
    pub(super) fn writes(&self, item: usize) -> bool {
        self.placed
            .binary_search_by_key(&item, |placed| placed.item)
            .is_ok()
    }

    /// The item the batch moves item `item` under, when it places it there.
    pub(super) fn parent_of(&self, item: usize) -> Option<Who> {
        let placed = self.placed.iter().rfind(|placed| placed.item == item)?;
        placed.place.parent
    }

    /// Its hunks and their plan, its walks run first.
    pub(super) fn written(mut self, doc: Doc<'_>) -> (Vec<Hunk>, Plan) {
        let end = doc.markdown.structure.items.len();
        for start in mem::take(&mut self.walks).into_values() {
            walk(doc, start, end, None, &mut self);
        }
        debug_assert!(
            self.removed
                .iter()
                .all(|removed| !self.transient.contains(&removed.item)),
            "an item both removed and transient"
        );
        let hunks = self.moves.hunks(doc);
        // A moved item is named whatever its marker; a renumbered one only when a hunk rewrites it.
        let moved = self.placed.into_iter().map(|placed| (placed, true));
        let renumbered = self.renumbered.into_iter().map(|(item, place)| {
            let takes = None;
            (Placed { item, place, takes }, false)
        });
        let mut named: Vec<_> = moved.chain(renumbered).collect();
        // In marker order, so one map lands every rewritten marker in one pass.
        named.sort_unstable_by_key(|(placed, _)| placed.item);
        let mut map = Map::new(&hunks);
        let changed = named.into_iter().filter_map(|(placed, moved)| {
            let marker = doc.markdown.structure.items[placed.item].marker.get();
            let marker = map
                .replaces(marker)
                .then(|| ByteOffset::new(map.at(marker)));
            (moved || marker.is_some()).then(|| Changed {
                marker,
                takes: placed.takes,
                ..Changed::placed(placed.item, placed.place)
            })
        });
        let added = self.fallbacks.iter().map(|fallback| {
            outdented_fallback(doc, fallback.holder, landing(&hunks, fallback.marker))
        });
        let plan = Plan {
            removed: self.removed.into_iter().collect(),
            changed: changed.collect(),
            added: added.collect(),
            transient: self.transient.into_iter().collect(),
            ..Plan::default()
        };
        (hunks, plan)
    }
}

/// `↩` rule 8's exit from the empty quote line `line`: where the lines below open its quote again,
/// the plan names that opener (D2, rule 8; J1 amendment 1).
pub(super) fn exited(line: &Line<'_>, hunks: &[Hunk]) -> Plan {
    Plan {
        opened: reopened(line, hunks).into_iter().collect(),
        ..Plan::default()
    }
}

/// The quote an exit from the empty quote line `line` ends, where the lines below open it again.
fn reopened(line: &Line<'_>, hunks: &[Hunk]) -> Option<ByteOffset> {
    let depth = line.gutter?.quotes.len();
    let below = line.below().next()?;
    let quote = *below.gutter?.quotes.get(depth.checked_sub(1)?)?;
    Some(landing(hunks, quote.get()))
}
