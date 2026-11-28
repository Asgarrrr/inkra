//! The plans the list commands give the judge: the parse each means its result to have (list
//! editing spec, D10).

use std::iter;

use inkra_text::{ByteOffset, Hunk};

use super::check::{Added, Changed, Place, Plan, Removed, Who, mapped, replaced};
use super::{Doc, Kind, Line};
use crate::spans::line_start;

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
/// children and the lines it holds below the caret (D2). The fallback marker at `child` in the
/// result, right below the empty sibling, opens as its first child (D8, owner decision of
/// 2026-11-28).
pub(super) fn continued(
    doc: Doc<'_>,
    item: usize,
    marker: usize,
    child: Option<ByteOffset>,
) -> Plan {
    let own = place(doc, item);
    let added = Added {
        marker: ByteOffset::new(marker),
        place: Place {
            previous: Some(Who::Old(item)),
            ..own
        },
        takes: Some(Who::Old(item)),
    };
    let child = child.map(|marker| Added {
        marker,
        place: Place {
            parent: Some(Who::New(0)),
            previous: None,
        },
        takes: None,
    });
    let adopted = children(doc, item).map(|child| {
        let parent = Some(Who::New(0));
        Changed::placed(
            child,
            Place {
                parent,
                ..place(doc, child)
            },
        )
    });
    let mut changed: Vec<Changed> = adopted.collect();
    changed.extend(doc.next_sibling(item).map(|next| {
        let previous = Some(Who::New(0));
        Changed::placed(
            next,
            Place {
                previous,
                ..place(doc, next)
            },
        )
    }));
    Plan {
        changed,
        added: iter::once(added).chain(child).collect(),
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
        changed: vec![Changed::placed(item, Place { previous, ..own })],
        added: vec![added],
        ..Plan::default()
    }
}

/// `↩` on an empty item that holds no line, at the top level or on its parent's marker line: it
/// goes, and its next sibling follows its previous one (D3, amendment 1). The one item of a list
/// between two lists of one kind joins them: the list below follows the list above (Open question
/// 13).
pub(super) fn removed(doc: Doc<'_>, item: usize) -> Plan {
    let own = place(doc, item);
    let follows = |next: usize, previous| {
        Changed::placed(
            next,
            Place {
                previous,
                ..place(doc, next)
            },
        )
    };
    let next = match doc.next_sibling(item) {
        Some(next) => Some(follows(next, own.previous)),
        None => joined(doc, item).map(|(above, below)| follows(below, Some(Who::Old(above)))),
    };
    Plan {
        removed: vec![Removed { item, heir: None }],
        changed: next.into_iter().collect(),
        ..Plan::default()
    }
}

/// The last item of the list right above `item` and the first of the list right below it, when
/// `item` is its list's one item, both lists are of one kind, and only blank lines lie between
/// them and `item`'s line, all in the quotes the list above ends in: once `item` goes, they read
/// as one list. A line in fewer quotes ends a quote, so the lists stay apart.
fn joined(doc: Doc<'_>, item: usize) -> Option<(usize, usize)> {
    let items = &doc.markdown.structure.items;
    if doc.previous_sibling(item).is_some() {
        return None;
    }
    let parent = items[item].parent();
    let mut above = item.checked_sub(1)?;
    while items[above].parent() != parent {
        above = items[above].parent()?;
    }
    let below = items.partition_point(|at| at.marker < items[item].end);
    if items.get(below)?.parent() != parent {
        return None;
    }
    let kind = |at: usize| Kind::at(doc.text, items[at].marker.get()).byte();
    let line = doc.line_at(items[item].marker.get()).range.start;
    let until = line_start(doc.text, items[below].marker.get());
    let last = doc.line_at(items[above].end.get());
    let depth = |line: &Line<'_>| line.gutter.map_or(0, |gutter| gutter.depth);
    let quotes = depth(&last);
    let between = last
        .below()
        .take_while(|between| between.range.start <= until)
        .all(|between| {
            let start = between.range.start;
            depth(&between) == quotes && (start == line || start == until || between.is_blank())
        });
    (kind(above) == kind(below) && between).then_some((above, below))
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
    let rest = children(doc, parent).filter(|&child| items[child].marker >= items[item].end);
    changed.extend(rest.map(|child| {
        Changed {
            item: child,
            marker: rewritten(doc, hunks, child),
            place: Some(Place {
                parent: Some(Who::Old(item)),
                previous: doc
                    .previous_sibling(child)
                    .filter(|&above| above != item)
                    .map(Who::Old),
            }),
            takes: None,
        }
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

/// `↩` on a fallback item under `holder`, on the line starting at `line`: an item at `marker` in
/// the result, after its holder, which takes the rest of the holder's block. At its holder's
/// marker column it continues no paragraph, so it opens (D3, D8; J1 amendment 7).
pub(super) fn outdented_fallback(
    doc: Doc<'_>,
    holder: usize,
    line: usize,
    marker: ByteOffset,
) -> Plan {
    let items = &doc.markdown.structure.items;
    let added = Added {
        marker,
        place: Place {
            parent: items[holder].parent().map(Who::Old),
            previous: Some(Who::Old(holder)),
        },
        takes: Some(Who::Old(holder)),
    };
    let rest = children(doc, holder).filter(|&child| items[child].marker.get() > line);
    let mut changed: Vec<Changed> = rest
        .map(|child| {
            let parent = Some(Who::New(0));
            Changed::placed(
                child,
                Place {
                    parent,
                    ..place(doc, child)
                },
            )
        })
        .collect();
    changed.extend(doc.next_sibling(holder).map(|next| {
        let previous = Some(Who::New(0));
        Changed::placed(
            next,
            Place {
                previous,
                ..place(doc, next)
            },
        )
    }));
    Plan {
        changed,
        added: vec![added],
        ..Plan::default()
    }
}

/// `↩` rule 8's exit from the empty quote line `line`: where the lines below open its quote again,
/// each list that crosses the line starts again there (D2, rule 8; J1 amendment 1).
pub(super) fn exited(line: &Line<'_>, hunks: &[Hunk]) -> Plan {
    let doc = line.doc;
    let Some(opened) = reopened(line, hunks) else {
        return Plan::default();
    };
    let items = &doc.markdown.structure.items;
    let below = items.partition_point(|item| item.marker.get() < line.range.end);
    let restarted = (below..items.len()).filter_map(|at| {
        let above = doc.previous_sibling(at)?;
        (items[above].marker.get() < line.range.start).then(|| {
            Changed::placed(
                at,
                Place {
                    previous: None,
                    ..place(doc, at)
                },
            )
        })
    });
    Plan {
        changed: restarted.collect(),
        opened: vec![opened],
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
