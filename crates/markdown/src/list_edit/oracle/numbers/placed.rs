//! Where each meant item writes its number, read from the two texts alone (review F2, F5).

use super::super::relaxed::lead_end;
use super::super::{Read, line_end, line_starts};
use super::number_at;
use super::start::Origin;

/// One of the two items `↩` writes for one old item, in document order (S4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Half {
    Upper,
    Lower,
}

/// One meant item in `new`: its old index, how it was added, which half of `↩`'s pair it is, its
/// line, marker, list and origin.
#[derive(Debug, Clone, Copy)]
pub(super) struct Meant {
    pub(super) old: usize,
    pub(super) added: bool,
    pub(super) half: Option<Half>,
    pub(super) rewrote: bool,
    pub(super) line: usize,
    pub(super) marker: usize,
    pub(super) depth: usize,
    pub(super) list: usize,
    pub(super) origin: Origin,
}

/// Each item `want` means where `new` writes it, in document order; an added one on a written line.
pub(super) fn placed(
    text: &str,
    new: &str,
    items: &[Read],
    want: &[Read],
) -> Result<Vec<Meant>, String> {
    let olds = want
        .iter()
        .map(|item| {
            items
                .iter()
                .position(|old| old.marker == item.marker)
                .ok_or_else(|| format!("{text:?}: no item at {}", item.marker))
        })
        .collect::<Result<Vec<usize>, String>>()?;
    let (old_lines, new_lines): (Vec<usize>, Vec<usize>) =
        (line_starts(text).collect(), line_starts(new).collect());
    let line_of = |at: usize| old_lines.partition_point(|&line| line <= at) - 1;
    let meant_lines: Vec<usize> = olds.iter().map(|&old| line_of(items[old].marker)).collect();
    let gone: Vec<usize> = (0..items.len())
        .filter(|at| !olds.contains(at))
        .map(|at| line_of(items[at].marker))
        .collect();
    let pairs = paired((text, &old_lines), (new, &new_lines), &meant_lines, &gone);
    let mut meant = Vec::with_capacity(want.len());
    for (index, (item, &old)) in want.iter().zip(&olds).enumerate() {
        let added = olds[..index].contains(&old);
        let (line, rank, rewrote) = if added {
            let line = pairs
                .written
                .iter()
                .position(|&written| written)
                .ok_or_else(|| format!("{text:?} gave {new:?}: no added line"))?;
            (new_lines[line], None, pairs.from[line].is_some())
        } else {
            let line = pairs.to[meant_lines[index]].ok_or_else(|| {
                format!(
                    "{text:?} gave {new:?}: the item at {} has no line",
                    items[old].marker
                )
            })?;
            // Its place among the markers its old line opens.
            let rank = items[..old]
                .iter()
                .filter(|other| line_of(other.marker) == meant_lines[index])
                .count();
            (new_lines[line], Some(rank), false)
        };
        let (markers, rest) = markers(new, line);
        let marker = match rank {
            Some(rank) => markers.get(rank),
            None => markers.last(),
        };
        meant.push(Meant {
            old,
            added,
            half: None,
            rewrote,
            line,
            marker: marker.copied().unwrap_or(rest),
            depth: item.depth,
            list: item.list,
            origin: Origin::Kept,
        });
    }
    meant.sort_by_key(|meant| meant.marker);
    for at in 0..meant.len() {
        let pair = |other: &Meant| other.old == meant[at].old;
        if meant.iter().filter(|other| pair(other)).count() > 1 {
            let upper = !meant[..at].iter().any(pair);
            meant[at].half = Some(if upper { Half::Upper } else { Half::Lower });
        }
    }
    // Each meant ancestor of the item at hand, outermost first, with the old list it adopts (S2).
    let mut open: Vec<(Meant, Option<usize>)> = Vec::new();
    for meant in &mut meant {
        while open
            .last()
            .is_some_and(|(above, _)| above.depth >= meant.depth)
        {
            open.pop();
        }
        let mut holder = open
            .last_mut()
            .filter(|(above, _)| above.depth + 1 == meant.depth);
        meant.origin = Origin::of(
            text,
            items,
            meant,
            holder.as_ref().map(|(above, _)| (above.old, above.rewrote)),
            holder.as_ref().and_then(|(_, adopts)| *adopts),
            |old| olds.contains(&old),
        );
        if let Some((_, adopts)) = holder.as_mut().filter(|_| meant.origin == Origin::Adopted) {
            adopts.get_or_insert(items[meant.old].list);
        }
        open.push((*meant, None));
    }
    Ok(meant)
}

/// The length of the bullet or number marker at `at`, when a blank or the line's end follows it.
fn marker_len(text: &str, at: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let len = match bytes.get(at)? {
        b'-' | b'*' | b'+' => 1,
        _ => number_at(text, at)?.digits + 1,
    };
    matches!(bytes.get(at + len), None | Some(b' ' | b'\t' | b'\n')).then_some(len)
}

/// The markers the line starting at `line` opens, outermost first, and where its text starts.
fn markers(text: &str, line: usize) -> (Vec<usize>, usize) {
    let end = line_end(text, line);
    let mut out = Vec::new();
    let mut at = lead_end(text, line);
    while at < end
        && let Some(len) = marker_len(text, at)
    {
        out.push(at);
        at = lead_end(text, at + len).min(end);
    }
    (out, at)
}

/// The old lines paired with the new.
struct Pairs {
    /// Each old line's new line.
    to: Vec<Option<usize>>,
    /// Each new line's old line, by their common text.
    from: Vec<Option<usize>>,
    /// Whether each new line holds a marker the edit wrote on a line no meant item holds.
    written: Vec<bool>,
}

/// Pairs old lines with new: untouched ends, then a latest-first common run, then leftovers.
fn paired(
    (text, old_lines): (&str, &[usize]),
    (new, new_lines): (&str, &[usize]),
    meant: &[usize],
    gone: &[usize],
) -> Pairs {
    let olds: Vec<Option<(bool, &str)>> = (0..old_lines.len())
        .map(|line| (!gone.contains(&line)).then(|| kept(text, old_lines[line])))
        .collect();
    let news: Vec<(bool, &str)> = new_lines.iter().map(|&line| kept(new, line)).collect();
    let same = |i: usize, j: usize| olds[i] == Some(news[j]);
    let (first, last) = untouched((text, old_lines), (new, new_lines));
    let mut to = vec![None; olds.len()];
    for i in (0..first).filter(|&i| olds[i].is_some()) {
        to[i] = Some(i);
    }
    for i in (olds.len() - last..olds.len()).filter(|&i| olds[i].is_some()) {
        to[i] = Some(news.len() - (olds.len() - i));
    }
    let (old_end, new_end) = (olds.len() - last, news.len() - last);
    // `longest[i][j]`: the longest common run of the old lines `first..first + i` and the new lines
    // `first..first + j`.
    let mut longest = vec![vec![0usize; new_end - first + 1]; old_end - first + 1];
    for i in 1..=old_end - first {
        for j in 1..=new_end - first {
            longest[i][j] = if same(first + i - 1, first + j - 1) {
                longest[i - 1][j - 1] + 1
            } else {
                longest[i - 1][j].max(longest[i][j - 1])
            };
        }
    }
    let (mut i, mut j) = (old_end - first, new_end - first);
    while i > 0 && j > 0 {
        if same(first + i - 1, first + j - 1) {
            to[first + i - 1] = Some(first + j - 1);
            (i, j) = (i - 1, j - 1);
        } else if longest[i][j - 1] >= longest[i - 1][j] {
            j -= 1;
        } else {
            i -= 1;
        }
    }
    let common = to.clone();
    for &line in meant {
        if to[line].is_some() {
            continue;
        }
        let after = to[..line].iter().flatten().max().map_or(0, |&at| at + 1);
        let before = to[line..].iter().flatten().min().copied();
        let free = (after..before.unwrap_or(news.len())).find(|at| !to.contains(&Some(*at)));
        to[line] = free;
        if free.is_some() {
            continue;
        }
        // A meant item's line outranks an equal line no meant item opens on.
        let near = |below: bool| {
            meant
                .iter()
                .filter(move |&&other| (other < line) == below && other != line)
                .filter_map(|&other| to[other])
        };
        let low = near(true).max().map_or(0, |at| at + 1);
        let high = near(false).min().unwrap_or(news.len());
        let taken = (low..high).find_map(|at| {
            let old = to.iter().position(|&pair| pair == Some(at))?;
            (!meant.contains(&old) && same(line, at)).then_some((old, at))
        });
        if let Some((old, at)) = taken {
            (to[old], to[line]) = (None, Some(at));
        }
    }
    let from: Vec<Option<usize>> = (0..news.len())
        .map(|at| common.iter().position(|&pair| pair == Some(at)))
        .collect();
    let written = (0..news.len())
        .map(|at| {
            let old = from[at];
            let rewritten =
                old.is_none_or(|old| whole(text, old_lines[old]) != whole(new, new_lines[at]));
            let held = meant.iter().any(|&line| to[line] == Some(at));
            rewritten && !held && !markers(new, new_lines[at]).0.is_empty()
        })
        .collect();
    Pairs { to, from, written }
}

/// How many whole lines, line feeds included, the two texts' common start and common end hold.
fn untouched(
    (text, old_lines): (&str, &[usize]),
    (new, new_lines): (&str, &[usize]),
) -> (usize, usize) {
    let (old, new_bytes) = (text.as_bytes(), new.as_bytes());
    let start = old
        .iter()
        .zip(new_bytes)
        .take_while(|(a, b)| a == b)
        .count();
    let end = old
        .iter()
        .rev()
        .zip(new_bytes.iter().rev())
        .take(old.len().min(new.len()) - start)
        .take_while(|(a, b)| a == b)
        .count();
    let head = old_lines
        .iter()
        .filter(|&&line| line_end(text, line) < start)
        .count();
    let tail = new_lines
        .iter()
        .filter(|&&line| line > new.len() - end)
        .count();
    (head, tail)
}

/// Whether the line starting at `line` opens a marker, and its text past its lead and markers.
fn kept(text: &str, line: usize) -> (bool, &str) {
    let (markers, rest) = markers(text, line);
    (!markers.is_empty(), text[rest..line_end(text, line)].trim())
}

/// The line starting at `line`.
fn whole(text: &str, line: usize) -> &str {
    &text[line..line_end(text, line)]
}
