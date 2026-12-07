//! What a selection touches for `⇥` and `⇧⇥`, and where the walks below its edits end (list
//! editing spec, D4, D6, D8).

use std::iter;
use std::ops::Range;

use inkra_text::ByteOffset;

use super::block_end;
use crate::cycle::cycled_lines;
use crate::list_edit::{Doc, Empty, Line};

/// What the lines a selection touches give, by `⌘L`'s rule: each its caret item, or an empty
/// fallback item; none on a code line. An item moves with a touched ancestor only (D4, D8).
pub(super) struct Touched<'a> {
    /// In document order.
    pub(super) items: Vec<usize>,
    pub(super) fallbacks: Vec<(Line<'a>, Empty)>,
}

impl<'a> Touched<'a> {
    pub(super) fn read(doc: Doc<'a>, selection: &Range<ByteOffset>) -> Option<Self> {
        let mut items = Vec::new();
        let mut fallbacks = Vec::new();
        for range in cycled_lines(doc.text, &doc.markdown.structure.skipped, selection) {
            let line = doc.line(range);
            if let Some(item) = line.item() {
                items.push(item);
                continue;
            }
            if line.in_code() {
                continue;
            }
            match line.empty_fallback() {
                Some(empty) => fallbacks.push((line, empty)),
                None => items.extend(line.holder()),
            }
        }
        if items.is_empty() && fallbacks.is_empty() {
            return None;
        }
        items.sort_unstable();
        items.dedup();
        let structure = &doc.markdown.structure;
        let touched = items.clone();
        let moves_with = |at: Option<usize>| {
            iter::successors(at, |&at| structure.items[at].parent())
                .any(|at| touched.binary_search(&at).is_ok())
        };
        items.retain(|&at| !moves_with(structure.items[at].parent()));
        fallbacks.retain(|(line, _)| !moves_with(line.holder()));
        Some(Self { items, fallbacks })
    }

    /// Its items in runs of consecutive siblings.
    pub(super) fn runs(&self, doc: Doc<'_>) -> impl Iterator<Item = &[usize]> {
        self.items
            .chunk_by(move |&above, &below| doc.next_sibling(above) == Some(below))
    }

    /// The index a walk below the edit at byte `at` ends before: the next touched item's, or the
    /// first past the next fallback item, so no two walks of a batch reach one sibling (D6).
    pub(super) fn walk_end(&self, doc: Doc<'_>, at: usize) -> usize {
        let items = &doc.markdown.structure.items;
        let touched = self.items.iter().map(|&item| items[item].marker.get());
        let fallbacks = self.fallbacks.iter().map(|(_, empty)| empty.marker);
        touched
            .chain(fallbacks)
            .filter(|&mark| mark > at)
            .min()
            .map_or(items.len(), |mark| block_end(doc, mark))
    }
}
