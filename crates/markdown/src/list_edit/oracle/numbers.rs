//! D6 as the oracle states it: the number each ordered item a command means writes once its edit
//! applies, by a walk over each meant list (list editing spec, D4 to D6; the lead's answers to open
//! questions 1 to 4; `l4/D6-decisions.md`, E1 to E6 and G1 to G9, cited by id).

use std::collections::HashMap;

use super::{Read, oracle, previous_sibling};
use placed::{Meant, placed};
use start::Origin;

mod placed;
mod start;

/// The largest number `CommonMark` reads as a marker: nine digits.
const LAST: u64 = 999_999_999;

/// An ordered marker's number as its own bytes write it; the delimiter is part of it (E6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::list_edit) struct Number {
    pub(in crate::list_edit) value: u64,
    /// Its digits, leading zeros included.
    pub(in crate::list_edit) digits: usize,
    /// `.` or `)`.
    pub(in crate::list_edit) delimiter: u8,
}

impl Number {
    /// The width its leading zeros pad it to, `1` with none (G1).
    fn pad(self) -> usize {
        if self.digits > self.value.to_string().len() {
            self.digits
        } else {
            1
        }
    }

    /// `value` with this number's padding and delimiter.
    fn renumbered(self, value: u64) -> Self {
        Self {
            value,
            digits: self.pad().max(value.to_string().len()),
            delimiter: self.delimiter,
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

/// Where a meant list's walk is: not started, renumbering, or stopped at a sibling out of sequence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Walk {
    #[default]
    Off,
    On,
    Stopped,
}

/// A meant list as the walk has read it so far: its last item, by its old index, and the number
/// D6 gives it, `None` for a bullet.
#[derive(Default)]
struct List {
    walk: Walk,
    last: Option<(usize, Option<Number>)>,
}

/// Whether the ordered items `want` means, items of `text` with one the edit adds held twice,
/// write in `new` the numbers D6 gives them, read from `text`, `new` and `want` alone (D6):
/// - an item whose list, parent and previous sibling are unchanged, above the edit, keeps its
///   number;
/// - the first item of a list starts as its origin says (`Origin::start`); the restart beats the
///   stop rule (G3);
/// - an added item, and each item a command moves, takes its previous sibling's number plus one,
///   with that sibling's padding and delimiter; a moved run counts up (E2, E3, E6, G2);
/// - any other item below the edit takes it while its old number was its old previous sibling's
///   plus one, and stops the walk where it was not: it and every item past it keep their numbers
///   (G6, G7);
/// - a rewritten number keeps the width its leading zeros gave it (G1);
/// - a number past nine digits opens no item, so no edit is right.
pub(in crate::list_edit) fn numbered(text: &str, new: &str, want: &[Read]) -> Result<(), String> {
    let (items, _) = oracle(text);
    let mut lists: HashMap<usize, List> = HashMap::new();
    for meant in placed(text, new, &items, want)? {
        let list = lists.entry(meant.list).or_default();
        let number = walked(&items, &meant, list, || {
            let start = items
                .iter()
                .find(|item| item.list == meant.list)
                .and_then(|item| item.number)
                .map_or(1, |number| number.value);
            meant
                .origin
                .start(text, new, &items[meant.old], &meant, start)
        });
        list.last = Some((meant.old, number));
        let Some(number) = number else {
            continue;
        };
        let marker = items[meant.old].marker;
        if number.value > LAST {
            return Err(format!(
                "{text:?} gave {new:?}: the item at {marker} would number {}",
                number.value
            ));
        }
        let got = number_at(new, meant.marker);
        if got != Some(number) {
            return Err(format!(
                "{text:?} gave {new:?}: the item at {marker} writes {got:?}, D6 gives {number:?}"
            ));
        }
    }
    Ok(())
}

/// The number D6 gives `meant`, `None` for a bullet, as `list`'s walk reaches it; moves the walk
/// on. `start` is its list's start, when it is the first item.
fn walked(
    items: &[Read],
    meant: &Meant,
    list: &mut List,
    start: impl FnOnce() -> u64,
) -> Option<Number> {
    let item = &items[meant.old];
    let above = previous_sibling(items, meant.old);
    let moved = meant.origin == Origin::Moved;
    // A moved item takes the kind, padding and delimiter of the list it joins (E2, E6, G2).
    let model = match list.last {
        Some((_, number)) if moved => number,
        _ => item.number,
    }?;
    let next = model.renumbered(match list.last {
        None => start(),
        Some((_, number)) => number.map_or(1, |number| number.value + 1),
    });
    if meant.added || moved {
        list.walk = Walk::On;
        return Some(next);
    }
    let untouched = list.walk == Walk::Off
        && list.last.map(|(old, _)| old) == above
        && meant.origin == Origin::Kept;
    if list.walk == Walk::Stopped || untouched {
        return item.number;
    }
    let in_sequence = above.is_none_or(|above| {
        items[above]
            .number
            .zip(item.number)
            .is_some_and(|(above, item)| item.value == above.value + 1)
    });
    if list.last.is_none() || in_sequence {
        list.walk = Walk::On;
        Some(next)
    } else {
        list.walk = Walk::Stopped;
        item.number
    }
}

#[cfg(test)]
mod tests;
