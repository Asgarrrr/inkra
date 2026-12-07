//! Where each item a command means writes its number in the result, read from the two texts
//! alone, so one result gets one verdict whatever hunks wrote it (review F2, F5).

use super::super::relaxed::lead_end;
use super::super::{Read, line_end};
use super::number_at;
use super::start::Origin;

/// One item `want` means, in `new`: its old index, whether the edit adds it and on an old line it
/// rewrites, the start of its line, its marker, its meant depth and list, and where it comes from.
#[derive(Debug, Clone, Copy)]
pub(super) struct Meant {
    pub(super) old: usize,
    pub(super) added: bool,
    pub(super) rewrote: bool,
    pub(super) line: usize,
    pub(super) marker: usize,
    pub(super) depth: usize,
    pub(super) list: usize,
    pub(super) origin: Origin,
}

/// Each item `want` means where `new` writes it, in document order. An item `want` holds twice
/// opens, the second time, on the first line whose marker the edit wrote (`Pairs::written`).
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
    let (old_lines, new_lines) = (starts(text), starts(new));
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
            rewrote,
            line,
            marker: marker.copied().unwrap_or(rest),
            depth: item.depth,
            list: item.list,
            origin: Origin::Kept,
        });
    }
    meant.sort_by_key(|meant| meant.marker);
    // Each meant ancestor of the item at hand, outermost first.
    let mut open: Vec<Meant> = Vec::new();
    for meant in &mut meant {
        while open.last().is_some_and(|above| above.depth >= meant.depth) {
            open.pop();
        }
        let holder = open
            .last()
            .filter(|above| above.depth + 1 == meant.depth)
            .map(|above| (above.old, above.rewrote));
        meant.origin = Origin::of(items, meant, holder, |old| olds.contains(&old));
        open.push(*meant);
    }
    Ok(meant)
}

/// The starts of `text`'s lines.
fn starts(text: &str) -> Vec<usize> {
    std::iter::once(0)
        .chain(text.match_indices('\n').map(|(at, _)| at + 1))
        .collect()
}

/// The length of the list marker at `at`, a bullet or a number, when a blank or the line's end
/// follows it.
fn marker_len(text: &str, at: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let len = match bytes.get(at)? {
        b'-' | b'*' | b'+' => 1,
        _ => number_at(text, at)?.digits + 1,
    };
    matches!(bytes.get(at + len), None | Some(b' ' | b'\t' | b'\n')).then_some(len)
}

/// The markers the line starting at `line` opens, outermost first, each past the blanks and `>`s
/// before it; and where its text starts past them.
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
    /// Whether each new line holds a marker the edit wrote: the line is no old line's, or an old
    /// line it rewrites, and no meant item's old line pairs with it.
    written: Vec<bool>,
}

/// Pairs old lines with new ones: the lines the two texts' common start and end hold whole, one to
/// one; between them, a longest common run of their texts past leads and markers, the latest
/// pairing preferred, so a line `↩` inserts below an equal one is the new one; then each meant
/// item's old line left over with the first new line left over between the same pairs, as a split
/// line keeps its marker above. A line holding a `gone` item's marker pairs with nothing.
fn paired(
    (text, old_lines): (&str, &[usize]),
    (new, new_lines): (&str, &[usize]),
    meant: &[usize],
    gone: &[usize],
) -> Pairs {
    let olds: Vec<Option<&str>> = (0..old_lines.len())
        .map(|line| (!gone.contains(&line)).then(|| kept(text, old_lines[line])))
        .collect();
    let news: Vec<&str> = new_lines.iter().map(|&line| kept(new, line)).collect();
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

/// How many lines the two texts' common start holds whole, with their line feed, and how many
/// their common end holds whole, with the line feed before each.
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

/// The line starting at `line`, past its lead and markers.
fn kept(text: &str, line: usize) -> &str {
    text[markers(text, line).1..line_end(text, line)].trim()
}

/// The line starting at `line`.
fn whole(text: &str, line: usize) -> &str {
    &text[line..line_end(text, line)]
}
