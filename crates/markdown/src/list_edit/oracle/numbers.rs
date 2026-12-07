//! D6 as the oracle states it (list editing spec, D4 to D6; `l4/D6-consolidated.md`).

use super::{Read, oracle, previous_sibling};
use placed::{Meant, placed};
use start::{Origin, Start};
use table::{Above, Answer, Pad, PadFrom, Role};

mod placed;
mod start;
mod table;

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

/// What the oracle gave an item: its number, its run's padding, and whether a walk goes on below.
#[derive(Debug, Clone, Copy)]
struct Given {
    number: Option<Number>,
    pad: Pad,
    walks: bool,
}

/// Whether `new` writes the numbers D6 gives the ordered items `want` means, items of `text`.
pub(in crate::list_edit) fn numbered(text: &str, new: &str, want: &[Read]) -> Result<(), String> {
    let (items, _) = oracle(text);
    let placed = placed(text, new, &items, want)?;
    let numbering = Numbering::new(new, &items, &placed);
    let mut given: Vec<Given> = Vec::with_capacity(placed.len());
    for (at, meant) in placed.iter().enumerate() {
        let item = numbering.give(at, &given);
        given.push(item);
        let Some(number) = item.number else {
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

/// The result as the numbering reads it.
struct Numbering<'a> {
    new: &'a str,
    items: &'a [Read],
    placed: &'a [Meant],
    parsed: Vec<Read>,
    /// Each meant item's list as `new` parses it (D-b).
    lists: Vec<Option<usize>>,
    /// Whether each old item left its list: removed, moved or adopted (F2).
    left: Vec<bool>,
}

impl<'a> Numbering<'a> {
    fn new(new: &'a str, items: &'a [Read], placed: &'a [Meant]) -> Self {
        let parsed = oracle(new).0;
        let lists = placed
            .iter()
            .map(|meant| {
                parsed
                    .iter()
                    .find(|item| item.marker == meant.marker)
                    .map(|item| item.list)
            })
            .collect();
        let left = (0..items.len())
            .map(|old| {
                placed
                    .iter()
                    .filter(|meant| meant.old == old && !meant.added)
                    .all(|meant| matches!(meant.origin, Origin::Moved | Origin::Adopted))
            })
            .collect();
        Self {
            new,
            items,
            placed,
            parsed,
            lists,
            left,
        }
    }

    /// What D6 gives the meant item `at`, `None` for a bullet, past the items `given` already.
    fn give(&self, at: usize, given: &[Given]) -> Given {
        let (items, meant) = (self.items, &self.placed[at]);
        let item = &items[meant.old];
        // A kept item counts on the list it parses in, any other on the list it is meant in.
        let previous = (0..at).rev().find(|&before| match self.lists[at] {
            Some(list) if meant.origin == Origin::Kept => self.lists[before] == Some(list),
            _ => self.placed[before].list == meant.list,
        });
        let prior = previous.map(|before| given[before]);
        let joins = previous.is_some_and(|before| items[self.placed[before].old].list != item.list);
        let reached = prior.is_some_and(|prior| prior.walks)
            || (0..meant.old).any(|old| {
                items[old].list == item.list && items[old].number.is_some() && self.left[old]
            });
        let above = previous.map(|_| Above { joins, reached });
        let answer = Role::of(above, meant.half, meant.origin).answer();
        // A run that joins a list takes the kind and delimiter of the item it joins (P3, E6).
        let model = match (answer, prior) {
            (
                Answer::Next {
                    from: PadFrom::Run, ..
                },
                Some(prior),
            ) if joins => prior.number,
            _ => item.number,
        };
        let Some(model) = model else {
            return Given {
                number: None,
                pad: Pad::Own,
                walks: false,
            };
        };
        let (value, restart, stops, pad) = match answer {
            Answer::Own => {
                return Given {
                    number: Some(model),
                    pad: Pad::Own,
                    walks: false,
                };
            }
            Answer::Start => {
                let expected = items
                    .iter()
                    .find(|other| other.list == meant.list)
                    .and_then(|other| other.number)
                    .map_or(1, |number| number.value);
                let start = meant
                    .origin
                    .start(self.new, &self.parsed, model, meant, expected);
                match start {
                    Start::Restart => (1, true, true, Pad::Unpadded),
                    Start::Expected(value) => (value, false, true, Pad::Own),
                }
            }
            Answer::Next { from, stops } => {
                let value = prior
                    .and_then(|prior| prior.number)
                    .map_or(1, |number| number.value + 1);
                let pad = match (from, prior) {
                    (PadFrom::Run, Some(prior)) if joins => {
                        Pad::Like(prior.number.map_or(1, Number::pad))
                    }
                    (PadFrom::Run, Some(prior)) => prior.pad,
                    (PadFrom::Head, Some(prior)) if prior.pad == Pad::Unpadded => Pad::Unpadded,
                    _ => Pad::Own,
                };
                (value, false, stops, pad)
            }
        };
        let in_sequence = previous_sibling(items, meant.old).is_none_or(|above| {
            items[above]
                .number
                .zip(item.number)
                .is_some_and(|(above, item)| item.value == above.value + 1)
        });
        let number = match item.number {
            Some(own) if stops && !restart && !in_sequence => own,
            // A number whose value stays keeps its bytes; the command writes a moved one (S3).
            Some(own) if meant.origin != Origin::Moved && own.value == value => own,
            _ => model.renumbered(
                value,
                match pad {
                    Pad::Own => model.pad(),
                    Pad::Unpadded => 1,
                    Pad::Like(width) => width,
                },
            ),
        };
        let changed = item.number.is_none_or(|own| own.value != number.value);
        Given {
            number: Some(number),
            pad,
            // A first item whose number stays starts no walk, whatever list it came from (D-b).
            walks: answer != Answer::Start || changed,
        }
    }
}

#[cfg(test)]
mod tests;
