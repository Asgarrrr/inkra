//! The oracle's comparison of a result's items with the ones a command means, as D10's R1 and R2
//! relax it: an item's list is compared only where a hunk writes its marker, and a fallback line
//! may open an item or not (list editing spec, D10, P0).

use inkra_text::Hunk;

use super::leaves::kept_lines;
use super::{
    Container, Read, blocks, containers, containers_in, is_fallback_line, line_end, line_start,
    oracle, placed, previous_sibling, text_starts,
};
use crate::ListEdit;
use crate::testing::landing;

/// The byte past the blanks and `>`s the line starting at `line` begins with: a marker's.
pub(in crate::list_edit) fn lead_end(text: &str, line: usize) -> usize {
    line + text[line..].len() - text[line..].trim_start_matches([' ', '\t', '>']).len()
}

/// The marker of each fallback line of `text`, but the one starting at `except`.
fn fallback_markers(text: &str, items: &[Read], except: Option<usize>) -> Vec<usize> {
    let (blocks, texts) = (blocks(text), text_starts(text));
    let starts = std::iter::once(0).chain(text.match_indices('\n').map(|(at, _)| at + 1));
    starts
        .filter(|&line| {
            Some(line) != except && is_fallback_line(text, items, (&blocks, &texts), line)
        })
        .map(|line| lead_end(text, line))
        .collect()
}

/// Whether the old line starting at `line` is a fallback line whose marker opens an item in `new`,
/// the text `edit` makes (R2).
pub(in crate::list_edit) fn opens_fallback(
    text: &str,
    edit: &ListEdit,
    new: &str,
    line: usize,
) -> bool {
    let items = oracle(text).0;
    let marker = landing(edit, lead_end(text, line));
    is_fallback_line(text, &items, (&blocks(text), &text_starts(text)), line)
        && oracle(new).0.iter().any(|item| item.marker == marker)
}

/// `new`'s items, the text `edit` makes of `text`, but those that open on a fallback line of
/// `text` other than the caret's line at `caret_line`: R2 lets each open or not.
pub(in crate::list_edit) fn required(
    text: &str,
    edit: &ListEdit,
    new: &str,
    caret_line: usize,
) -> Vec<Read> {
    let optional: Vec<usize> = fallback_markers(text, &oracle(text).0, Some(caret_line))
        .into_iter()
        .map(|marker| landing(edit, marker))
        .collect();
    let items = oracle(new).0;
    items
        .into_iter()
        .filter(|item| !optional.contains(&item.marker))
        .collect()
}

/// Each item of `want` as `new` reads it: its depth, and whether it is absent, on a line that reads
/// a fallback in `new`. An absent item's descendants go one level up, to its parent, as the D8
/// reading puts them (R2).
pub(in crate::list_edit) fn read_in(
    edit: &ListEdit,
    new: &str,
    want: &[Read],
) -> Vec<(usize, bool)> {
    let fallbacks = fallback_markers(new, &oracle(new).0, None);
    // A rewritten marker lands past its hunk, so the meant item is found by its line.
    let landed = |marker: usize| lead_end(new, line_start(new, landing(edit, marker)));
    let mut lifted: Vec<usize> = Vec::new();
    let mut out = Vec::with_capacity(want.len());
    for item in want {
        while lifted.last().is_some_and(|&depth| depth >= item.depth) {
            lifted.pop();
        }
        let absent = fallbacks.contains(&landed(item.marker));
        out.push((item.depth - lifted.len(), absent));
        if absent {
            lifted.push(item.depth);
        }
    }
    out
}

/// Whether `new`'s items read as `want`, items of `text` as the command means them with their
/// markers there, once `edit` applies: each at the depth meant, and, where a hunk writes its
/// marker, after the item meant (R1). The items `required` leaves out may open or not; one `want`
/// means on a line that reads a fallback in `new` may be absent (R2).
pub(in crate::list_edit) fn relaxed(
    text: &str,
    edit: &ListEdit,
    new: &str,
    want: &[Read],
    caret_line: usize,
) -> Result<(), String> {
    let got = required(text, edit, new, caret_line);
    let meant: Vec<Read> = (want.iter().zip(read_in(edit, new, want)))
        .filter(|(_, (_, absent))| !absent)
        .map(|(item, (depth, _))| Read { depth, ..*item })
        .collect();
    // A hunk's text starts past the growth of the other hunks that end before it.
    let written = |at: usize| {
        edit.hunks.iter().any(|hunk| {
            let before = edit
                .hunks
                .iter()
                .filter(|other| !std::ptr::eq(*other, hunk) && other.range.end <= hunk.range.start);
            let grown: isize = before.map(Hunk::growth).sum();
            let start = hunk.range.start.get().saturating_add_signed(grown);
            (start..start + hunk.text.len()).contains(&at)
        })
    };
    let previous = |items: &[Read], at: usize| {
        items[..at]
            .iter()
            .rposition(|item| item.list == items[at].list)
    };
    let same = got.len() == meant.len()
        && got
            .iter()
            .zip(&meant)
            .all(|(got, meant)| got.depth == meant.depth)
        && (0..got.len())
            .filter(|&at| written(got[at].marker))
            .all(|at| previous(&got, at) == previous(&meant, at));
    let depths = |items: &[Read]| items.iter().map(|item| item.depth).collect::<Vec<_>>();
    same.then_some(()).ok_or_else(|| {
        format!(
            "{text:?} gave {new:?}: depths {:?}, meant {:?}",
            depths(&got),
            depths(&meant)
        )
    })
}

/// Every kept line but the caret's keeps its quotes, and is held by as many items as its innermost
/// holder is meant deep, plus one; a fallback line in either text may open an item or not, and an
/// item meant on a line that reads a fallback in `new` holds nothing (R2, D8).
pub(in crate::list_edit) fn holders_kept(
    text: &str,
    at: usize,
    edit: &ListEdit,
    new: &str,
    want: &[Read],
) -> Result<(), String> {
    let (items, _) = oracle(text);
    let (new_items, _) = oracle(new);
    let (old_blocks, new_blocks) = (blocks(text), blocks(new));
    let (old_texts, new_texts) = (text_starts(text), text_starts(new));
    let read = read_in(edit, new, want);
    let caret_line = line_start(text, at);
    let chains = containers_in(text);
    for line in kept_lines(text, edit).filter(|line| line.start != caret_line) {
        let start = line.start;
        let to = line_start(new, landing(edit, lead_end(&text[..line.end], start)));
        if is_fallback_line(text, &items, (&old_blocks, &old_texts), start)
            || is_fallback_line(new, &new_items, (&new_blocks, &new_texts), to)
        {
            continue;
        }
        let meant = meant_holders(text, &items, (want, &read), &chains, start);
        let (quotes, _) = containers(text, start);
        let got = containers(new, to);
        if got != (quotes, meant) {
            return Err(format!(
                "line {start} of {text:?} at {at} gave {new:?}: held {got:?}, meant {:?}",
                (quotes, meant)
            ));
        }
    }
    Ok(())
}

/// How many gutter items are meant to hold the line starting at `start` once `edit` applies, as
/// `holders_kept` reads a kept line.
pub(in crate::list_edit) fn meant_held(
    text: &str,
    edit: &ListEdit,
    new: &str,
    want: &[Read],
    start: usize,
) -> usize {
    let (items, _) = oracle(text);
    let read = read_in(edit, new, want);
    meant_holders(text, &items, (want, &read), &containers_in(text), start)
}

/// How many gutter items are meant to hold the line starting at `start`. Its old containers,
/// outermost first, each item `want` lacks replaced by its previous sibling or else dropped with its
/// list, are read by the gutter rule `oracle` uses. The deepest gutter item left counts its meant
/// depth, plus one where it does not read as a fallback (R2, D5).
fn meant_holders(
    text: &str,
    items: &[Read],
    (want, read): (&[Read], &[(usize, bool)]),
    chains: &[(Container, usize, usize)],
    start: usize,
) -> usize {
    let meant = |marker: usize| want.iter().rposition(|meant| meant.marker == marker);
    // The flags above the last list, which a dropped item's lines skip with it.
    let (mut parent, mut above_list) = (None, None);
    let mut deepest = None;
    // pulldown-cmark may end a list past the next line's lead, holding none of that line's text.
    let lead = lead_end(&text[..line_end(text, start)], start);
    let holding = chains
        .iter()
        .filter(|&&(_, from, end)| line_start(text, from) <= start && lead < end);
    for &(kind, from, _) in holding {
        let mut at = Some(from);
        if kind == Container::Item {
            let mut old = items.iter().position(|item| item.marker == from);
            while let Some(item) = old.filter(|&item| meant(items[item].marker).is_none()) {
                old = previous_sibling(items, item);
            }
            at = old.map(|item| items[item].marker);
        }
        let Some(at) = at else {
            parent = above_list;
            continue;
        };
        if kind == Container::List {
            above_list = parent;
        }
        let flags = placed(Some(kind), parent);
        parent = Some(flags);
        if kind == Container::Item && flags.1 {
            deepest = meant(at);
        }
    }
    deepest.map_or(0, |at| read[at].0 + usize::from(!read[at].1))
}
