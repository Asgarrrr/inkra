//! D6 as the oracle states it (list editing spec, D4 to D6; `l4/D6-decisions.md`, cited by id).

use std::collections::{HashMap, HashSet};

use super::{Read, oracle, previous_sibling};
use placed::{Meant, placed};
use start::{Origin, Start};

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
    /// The width its leading zeros pad it to, `1` with none (P4).
    fn pad(self) -> usize {
        if self.digits > self.value.to_string().len() {
            self.digits
        } else {
            1
        }
    }

    /// `value` padded to `pad`, with this number's delimiter.
    fn renumbered(self, value: u64, pad: usize) -> Self {
        Self {
            value,
            digits: pad.max(value.to_string().len()),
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

/// One of the two items `↩` writes for one old item, in document order (S4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Half {
    Upper,
    Lower,
}

/// A meant list as the walk has read it: its last item and number, and whether it restarted (P2).
#[derive(Default)]
struct List {
    walk: Walk,
    last: Option<(usize, Option<Number>)>,
    restarted: bool,
}

/// Whether `new` writes the numbers D6 gives the ordered items `want` means, items of `text`.
pub(in crate::list_edit) fn numbered(text: &str, new: &str, want: &[Read]) -> Result<(), String> {
    let (items, _) = oracle(text);
    let mut lists: HashMap<usize, List> = HashMap::new();
    let placed = placed(text, new, &items, want)?;
    let mut copies: HashMap<usize, usize> = HashMap::new();
    for meant in &placed {
        *copies.entry(meant.old).or_default() += 1;
    }
    let mut upper = HashSet::new();
    for meant in &placed {
        let half = (copies[&meant.old] > 1).then(|| {
            if upper.insert(meant.old) {
                Half::Upper
            } else {
                Half::Lower
            }
        });
        let list = lists.entry(meant.list).or_default();
        let number = walked(&items, meant, half, list, || {
            let expected = items
                .iter()
                .find(|item| item.list == meant.list)
                .and_then(|item| item.number)
                .map_or(1, |number| number.value);
            meant
                .origin
                .start(text, new, &items[meant.old], meant, expected)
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

/// The number D6 gives `meant`, `None` for a bullet, as `list`'s walk reaches it (G3, G6, G7, S4).
fn walked(
    items: &[Read],
    meant: &Meant,
    half: Option<Half>,
    list: &mut List,
    start: impl FnOnce() -> Start,
) -> Option<Number> {
    let item = &items[meant.old];
    let above = previous_sibling(items, meant.old);
    let moved = meant.origin == Origin::Moved;
    // Its previous sibling in the result is of another old list: an adopted item joins it (S1).
    let joins = meant.origin == Origin::Adopted
        && list
            .last
            .is_some_and(|(old, _)| items[old].list != item.list);
    // A moved or joining item takes the kind, padding and delimiter of the list it joins (P3, E6, S5).
    let model = match list.last {
        Some((_, number)) if moved || joins => number,
        _ => item.number,
    }?;
    let walks = half.is_some() || moved || joins;
    let untouched = list.walk == Walk::Off
        && list.last.map(|(old, _)| old) == above
        && meant.origin == Origin::Kept;
    if !walks && (list.walk == Walk::Stopped || untouched) {
        return item.number;
    }
    let (value, restart) = match list.last {
        // `↩`'s pair: the upper keeps the old number, the lower takes the next one (S4).
        _ if half == Some(Half::Upper) => (model.value, false),
        Some((_, number)) => (number.map_or(1, |number| number.value + 1), false),
        None => match start() {
            Start::Restart(value) => (value, true),
            Start::Expected(value) => (value, false),
        },
    };
    list.restarted |= restart;
    let pad = if list.restarted { 1 } else { model.pad() };
    // A number whose value stays keeps its bytes; the command writes a moved one (S3).
    let next = match item.number {
        Some(own) if !moved && own.value == value => own,
        _ => model.renumbered(value, pad),
    };
    if walks {
        list.walk = Walk::On;
        return Some(next);
    }
    let in_sequence = above.is_none_or(|above| {
        items[above]
            .number
            .zip(item.number)
            .is_some_and(|(above, item)| item.value == above.value + 1)
    });
    if restart || in_sequence {
        list.walk = Walk::On;
        Some(next)
    } else {
        list.walk = Walk::Stopped;
        item.number
    }
}

#[cfg(test)]
mod tests;
