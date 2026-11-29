//! The plans the list commands give the judge: the parse each means its result to have (list
//! editing spec, D10).

use inkra_text::{ByteOffset, Hunk};

use super::check::{Added, Changed, Place, Plan, Removed, Who, mapped, replaced};
use super::{Doc, Line};

/// Where the text `hunks[index]` writes starts in the result.
pub(super) fn written_at(hunks: &[Hunk], index: usize) -> usize {
    let before: isize = hunks[..index].iter().map(Hunk::growth).sum();
    hunks[index].range.start.get().saturating_add_signed(before)
}

/// Where the old offset `at` lands in the result, as the judge maps it.
pub(super) fn landing(hunks: &[Hunk], at: usize) -> ByteOffset {
    ByteOffset::new(mapped(hunks, at))
}

/// Item `at`'s marker in the result, when a hunk rewrites it: the judge maps no rewritten byte.
fn rewritten(doc: Doc<'_>, hunks: &[Hunk], at: usize) -> Option<ByteOffset> {
    let marker = doc.markdown.structure.items[at].marker.get();
    replaced(hunks, marker).then(|| landing(hunks, marker))
}

/// Where item `at` sits in the old parse.
fn place(doc: Doc<'_>, at: usize) -> Place {
    Place {
        parent: doc.markdown.structure.items[at].parent().map(Who::Old),
        previous: doc.previous_sibling(at).map(Who::Old),
    }
}

/// Item `at`'s children, in document order.
fn children(doc: Doc<'_>, at: usize) -> impl Iterator<Item = usize> + '_ {
    let items = &doc.markdown.structure.items;
    let end = items.partition_point(|item| item.marker < items[at].end);
    (at + 1..end).filter(move |&child| items[child].parent() == Some(at))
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
        changed: follows(doc, item, Who::New(0)).into_iter().collect(),
        added: vec![added],
        ..Plan::default()
    }
}

/// `at`'s next sibling, placed right after `previous`.
fn follows(doc: Doc<'_>, at: usize, previous: Who) -> Option<Changed> {
    doc.next_sibling(at).map(|next| {
        Changed::placed(
            next,
            Place {
                previous: Some(previous),
                ..place(doc, next)
            },
        )
    })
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
        changed: vec![Changed::placed(item, Place { previous, ..own })],
        added: vec![added],
        ..Plan::default()
    }
}

/// `↩` on an empty item that holds no line, at the top level or on its parent's marker line: it
/// goes, and its next sibling follows its previous one (D3, amendment 1).
pub(super) fn removed(doc: Doc<'_>, item: usize) -> Plan {
    let next = doc.next_sibling(item).map(|next| {
        Changed::placed(
            next,
            Place {
                previous: place(doc, item).previous,
                ..place(doc, next)
            },
        )
    });
    Plan {
        removed: vec![Removed { item, heir: None }],
        changed: next.into_iter().collect(),
        ..Plan::default()
    }
}

/// `item` outdented as `⇧⇥` moves it: after its parent, under its grandparent, its parent's
/// children past its block becoming its own (D3 nested, D4).
pub(super) fn outdented(doc: Doc<'_>, item: usize, hunks: &[Hunk]) -> Plan {
    let items = &doc.markdown.structure.items;
    let Some(parent) = items[item].parent() else {
        return Plan::default();
    };
    let mut changed = vec![Changed {
        item,
        marker: rewritten(doc, hunks, item),
        place: Some(Place {
            parent: items[parent].parent().map(Who::Old),
            previous: Some(Who::Old(parent)),
        }),
        takes: Some(Who::Old(parent)),
    }];
    // A renumbered sibling the item adopts restarts its list; the others follow their holder.
    let rest = children(doc, parent).filter(|&child| items[child].marker >= items[item].end);
    changed.extend(rest.filter_map(|child| {
        let marker = rewritten(doc, hunks, child)?;
        Some(Changed {
            item: child,
            marker: Some(marker),
            place: Some(Place {
                parent: Some(Who::Old(item)),
                previous: doc
                    .previous_sibling(child)
                    .filter(|&above| above != item)
                    .map(Who::Old),
            }),
            takes: None,
        })
    }));
    changed.extend(doc.next_sibling(parent).map(|next| Changed {
        item: next,
        marker: rewritten(doc, hunks, next),
        place: Some(Place {
            previous: Some(Who::Old(item)),
            ..place(doc, next)
        }),
        takes: None,
    }));
    Plan {
        changed,
        ..Plan::default()
    }
}

/// `↩` on a fallback item under `holder`: an item at `marker` in the result, after its holder,
/// which takes the rest of the holder's block. At its holder's marker column it continues no
/// paragraph, so it opens (D3, D8; J1 amendment 7).
pub(super) fn outdented_fallback(doc: Doc<'_>, holder: usize, marker: ByteOffset) -> Plan {
    let added = Added {
        marker,
        place: Place {
            parent: doc.markdown.structure.items[holder].parent().map(Who::Old),
            previous: Some(Who::Old(holder)),
        },
        takes: Some(Who::Old(holder)),
    };
    Plan {
        changed: follows(doc, holder, Who::New(0)).into_iter().collect(),
        added: vec![added],
        ..Plan::default()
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
