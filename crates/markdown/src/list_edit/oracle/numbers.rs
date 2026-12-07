//! D6 as the oracle states it: the number each ordered item a command means writes once its edit
//! applies, by a walk over each meant list below the edit (list editing spec, D6; the lead's
//! answers to open questions 1 to 4).

use std::collections::HashMap;

use inkra_text::{Bias, ByteOffset, Diff, Version};

use super::relaxed::lead_end;
use super::{
    FRESH, Read, blocks, is_fallback_line, line_end, line_start, oracle, parent, previous_sibling,
    text_starts,
};
use crate::ListEdit;
use crate::testing::landing;

/// The largest number `CommonMark` reads as a marker: nine digits.
const LAST: u64 = 999_999_999;

/// An ordered marker's number as its own bytes write it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::list_edit) struct Number {
    pub(in crate::list_edit) value: u64,
    /// Its digits, leading zeros included.
    pub(in crate::list_edit) digits: usize,
    /// `.` or `)`.
    pub(in crate::list_edit) delimiter: u8,
}

impl Number {
    /// The width its leading zeros pad it to, `1` with none.
    fn width(self) -> usize {
        if self.digits > self.value.to_string().len() {
            self.digits
        } else {
            1
        }
    }
}

/// The number of an ordered marker starting at `at`: its digits and the delimiter after them.
pub(super) fn number_at(text: &str, at: usize) -> Option<Number> {
    let bytes = text.as_bytes().get(at..)?;
    let digits = bytes
        .iter()
        .take_while(|byte| byte.is_ascii_digit())
        .count();
    let delimiter = *bytes
        .get(digits)
        .filter(|byte| matches!(byte, b'.' | b')'))?;
    let value = text[at..at + digits].parse().ok()?;
    Some(Number {
        value,
        digits,
        delimiter,
    })
}

/// The number of an ordered marker ending right before `end`.
fn number_before(text: &str, end: usize) -> Option<Number> {
    let delimiter = end.checked_sub(1)?;
    let digits = text.as_bytes()[..delimiter]
        .iter()
        .rev()
        .take_while(|byte| byte.is_ascii_digit())
        .count();
    number_at(text, delimiter - digits)
}

/// Where a meant list's walk is: not started, renumbering, or stopped at a sibling out of sequence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Walk {
    Off,
    On,
    Stopped,
}

/// A meant list as the walk has read it so far: its last item, by its old index, and the number
/// D6 gives it, `None` for a bullet.
struct List {
    walk: Walk,
    last: Option<(usize, Option<Number>)>,
}

/// One item `want` means, in the new text: its old index, whether the edit adds it, the start of
/// its line, where its number is read, its meant depth and list, and whether its parent changed.
#[derive(Debug, Clone, Copy)]
struct Meant {
    old: usize,
    added: bool,
    line: usize,
    /// An added item's marker start; any other's end, the byte past its delimiter.
    at: usize,
    depth: usize,
    list: usize,
    adopted: bool,
}

/// Whether the ordered items `want` means, items of `text` with one the edit adds held twice,
/// write in `new` the numbers D6 gives them (D6; Q1 to Q4):
/// - an item whose list, parent and previous sibling are unchanged, and above the edit in its
///   list, keeps its digits;
/// - the walk starts at the added item or the first item whose previous sibling, list or parent
///   changed, with its previous sibling's number plus one; first in its list, `1` in a new list or
///   right under a non-blank line unless it is empty, else the old list's start;
/// - an item moved to another list or parent takes that number whatever its old one; any other
///   stops the walk where its number was not its old previous sibling's plus one, or its
///   delimiter differed, and keeps its digits, as every item past it does;
/// - a rewritten number is padded to the width its item's leading zeros gave it, an added one to
///   its twin's;
/// - an item held twice opens on a line the edit inserts with a marker, else on an old fallback
///   line between its neighbours (D8);
/// - a number past nine digits opens no item, so no edit is right.
pub(in crate::list_edit) fn numbered(
    text: &str,
    edit: &ListEdit,
    new: &str,
    want: &[Read],
) -> Result<(), String> {
    let (items, _) = oracle(text);
    let mut lists: HashMap<usize, List> = HashMap::new();
    for meant in placed(text, edit, new, &items, want)? {
        let list = lists.entry(meant.list).or_insert(List {
            walk: Walk::Off,
            last: None,
        });
        let marker = items[meant.old].marker;
        let number = walked(&items, &meant, list, || {
            start(&items, meant.list, new, meant.line)
        });
        list.last = Some((meant.old, number));
        let Some(number) = number else {
            continue;
        };
        if number.value > LAST {
            return Err(format!(
                "{text:?} gave {new:?}: the item at {marker} would number {}",
                number.value
            ));
        }
        let got = if meant.added {
            number_at(new, meant.at)
        } else {
            number_before(new, meant.at)
        };
        if got.is_none_or(|got| (got.value, got.digits) != (number.value, number.digits)) {
            return Err(format!(
                "{text:?} gave {new:?}: the item at {marker} writes {got:?}, D6 gives {number:?}"
            ));
        }
    }
    Ok(())
}

/// Each item `want` means where `new` writes it, in document order, with whether its parent
/// changed.
fn placed(
    text: &str,
    edit: &ListEdit,
    new: &str,
    items: &[Read],
    want: &[Read],
) -> Result<Vec<Meant>, String> {
    let ends: Vec<usize> = items
        .iter()
        .map(|item| left(edit, marker_end(item)))
        .collect();
    let (mut inserted, fallbacks) = added_lines(text, edit, new, items);
    let mut meant = Vec::with_capacity(want.len());
    for (index, item) in want.iter().enumerate() {
        let old = items
            .iter()
            .position(|old| old.marker == item.marker)
            .ok_or_else(|| format!("{text:?}: no item at {}", item.marker))?;
        let added = want[..index]
            .iter()
            .any(|earlier| earlier.marker == item.marker);
        let (line, at) = if added {
            let below = want.get(index + 1).map_or(usize::MAX, |next| next.marker);
            let fallback = fallbacks
                .iter()
                .find(|&&line| want[index - 1].marker < line && line < below)
                .map(|&line| line_start(new, landing(edit, lead_end(text, line))));
            let line = inserted
                .next()
                .or(fallback)
                .ok_or_else(|| format!("{text:?} gave {new:?}: no added line"))?;
            (line, lead_end(new, line))
        } else {
            (line_start(new, ends[old]), ends[old])
        };
        meant.push(Meant {
            old,
            added,
            line,
            at,
            depth: item.depth,
            list: item.list,
            adopted: false,
        });
    }
    meant.sort_by_key(|meant| meant.at);
    // Each meant ancestor of the item at hand, outermost first.
    let mut open: Vec<Meant> = Vec::new();
    for meant in &mut meant {
        while open.last().is_some_and(|above| above.depth >= meant.depth) {
            open.pop();
        }
        let holder = open
            .last()
            .filter(|above| above.depth + 1 == meant.depth)
            .map(|above| above.old);
        meant.adopted = !meant.added && holder != parent(items, meant.old);
        open.push(*meant);
    }
    Ok(meant)
}

/// The number D6 gives `meant`, `None` for a bullet, as `list`'s walk reaches it; moves the walk on.
fn walked(
    items: &[Read],
    meant: &Meant,
    list: &mut List,
    start: impl Fn() -> u64,
) -> Option<Number> {
    let item = &items[meant.old];
    let above = previous_sibling(items, meant.old);
    let previous = list.last.map(|(old, _)| old);
    let rehomed = meant.list != item.list || meant.adopted;
    let moved = rehomed && (previous != above || list.last.is_none());
    // A moved item takes its new list's kind, as D4 numbers it.
    let kind = match list.last {
        Some((_, number)) if moved => number,
        _ => item.number,
    }?;
    let own = item.number.unwrap_or(kind).width();
    let restarts = meant.list == FRESH;
    let following = list.last.map_or_else(
        || if restarts { 1 } else { start() },
        |(_, number)| number.map_or(1, |number| number.value + 1),
    );
    let next = Number {
        value: following,
        digits: own.max(following.to_string().len()),
        delimiter: kind.delimiter,
    };
    if meant.added {
        list.walk = Walk::On;
        return Some(next);
    }
    let in_sequence = above.is_none_or(|above| {
        items[above]
            .number
            .zip(item.number)
            .is_some_and(|(above, item)| {
                item.value == above.value + 1 && item.delimiter == above.delimiter
            })
    });
    let untouched = list.walk == Walk::Off && previous == above && !rehomed;
    if list.walk == Walk::Stopped || untouched {
        return item.number;
    }
    if moved || in_sequence {
        list.walk = Walk::On;
        Some(next)
    } else {
        list.walk = Walk::Stopped;
        item.number
    }
}

/// The number an old list starts at again, its first item on the line of `new` starting at `line`:
/// `1` right under a non-blank line unless the item is empty, else its old start (Q1, D5).
fn start(items: &[Read], list: usize, new: &str, line: usize) -> u64 {
    let above = line
        .checked_sub(1)
        .map(|end| &new[line_start(new, end)..end]);
    let under_text = above.is_some_and(|above| !above.trim_matches([' ', '\t', '>']).is_empty());
    let rest = new[lead_end(new, line)..line_end(new, line)]
        .trim_start_matches(|byte: char| byte.is_ascii_digit())
        .trim_start_matches(['.', ')'])
        .trim();
    let empty = ["", "[ ]", "[x]", "[X]"].contains(&rest);
    let old = items
        .iter()
        .find(|item| item.list == list)
        .and_then(|item| item.number);
    match old {
        Some(old) if !under_text || empty => old.value,
        _ => 1,
    }
}

/// The byte past `item`'s marker, where a hunk rewriting the marker ends and one inserting after
/// it starts.
fn marker_end(item: &Read) -> usize {
    item.marker + item.number.map_or(1, |number| number.digits + 1)
}

/// Where `at` lands once `edit` applies, before any text inserted there.
fn left(edit: &ListEdit, at: usize) -> usize {
    let diff = Diff::new(Version::default(), edit.hunks.clone());
    diff.map(ByteOffset::new(at), Bias::Left).get()
}

/// The lines an item the edit adds may open on: the start of each line of `new` it inserts that
/// holds a marker, and the start of each fallback line of `text`.
fn added_lines(
    text: &str,
    edit: &ListEdit,
    new: &str,
    items: &[Read],
) -> (std::vec::IntoIter<usize>, Vec<usize>) {
    let starts = |text: &str| -> Vec<usize> {
        std::iter::once(0)
            .chain(text.match_indices('\n').map(|(at, _)| at + 1))
            .collect()
    };
    let old = starts(text);
    // An old line lands where its last marker's end does, else its end: text inserted at its start
    // or end, or past its marker, is another line's.
    let landed: Vec<usize> = old
        .iter()
        .map(|&line| {
            let end = items
                .iter()
                .rev()
                .find(|item| line_start(text, item.marker) == line)
                .map_or_else(|| line_end(text, line), marker_end);
            line_start(new, left(edit, end))
        })
        .collect();
    let marked = |line: usize| {
        let at = lead_end(new, line);
        let bullet = matches!(new.as_bytes().get(at), Some(b'-' | b'*' | b'+'))
            && matches!(
                new.as_bytes().get(at + 1),
                None | Some(b' ' | b'\t' | b'\n')
            );
        bullet || number_at(new, at).is_some()
    };
    let inserted: Vec<usize> = starts(new)
        .into_iter()
        .filter(|&line| !landed.contains(&line) && marked(line))
        .collect();
    let (blocks, texts) = (blocks(text), text_starts(text));
    let fallbacks = old
        .into_iter()
        .filter(|&line| is_fallback_line(text, items, (&blocks, &texts), line))
        .collect();
    (inserted.into_iter(), fallbacks)
}
