//! Where a list in the result starts its numbers, by where its first item comes from.

use super::super::{Read, is_blank_line, line_end, line_start, oracle, parent};
use super::placed::Meant;
use super::{Number, number_at};

/// Where an item in the result comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Origin {
    /// The command moved it to another list and depth (D4, E3).
    Moved,
    /// A moved item adopted it; its old parent stays (D4, L2 amendment 3).
    Adopted,
    /// Its old parent is gone: `⌫` handed its list to the item above (D5).
    HandedOver,
    /// Its list and parent stay, or the edit adds it.
    Kept,
}

/// A list's first number: a restart at `1`, which passes the stop rule, or the number it expects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Start {
    Restart,
    Expected(u64),
}

impl Origin {
    /// Where `meant`, an item of `text`, comes from. `holder` is its meant parent's old index,
    /// whether the edit rewrote that parent's line, and that parent's adoption slot: the first old
    /// list that came under it; `kept` tells whether an old item stays.
    pub(super) fn of(
        text: &str,
        items: &[Read],
        meant: &Meant,
        holder: Option<(usize, bool, &mut Option<usize>)>,
        kept: impl Fn(usize) -> bool,
    ) -> Self {
        let item = &items[meant.old];
        let old_parent = parent(items, meant.old);
        let holds = holder.as_ref().map(|&(old, rewrote, _)| (old, rewrote));
        if meant.added {
            Self::Kept
        } else if meant.list != item.list && meant.depth != item.depth {
            Self::Moved
        } else if holds == old_parent.map(|old| (old, false)) && meant.list == item.list {
            Self::Kept
        } else if old_parent.is_some_and(|old| !kept(old)) {
            Self::HandedOver
        } else if let Some((holder, _, slot)) = holder {
            // The first list to come under the holder takes the slot, adopted or not (S2, D-d).
            let first = *slot.get_or_insert(item.list) == item.list;
            if first && adoptable(text, items, holder, item) {
                Self::Adopted
            } else {
                Self::Kept
            }
        } else {
            Self::Adopted
        }
    }

    /// The start of the list `meant` opens in `new`, which parses as `parsed`; `own` is its number
    /// and `expected` its old list's start (E1–E5, D-a).
    pub(super) fn start(
        self,
        new: &str,
        parsed: &[Read],
        own: Number,
        meant: &Meant,
        expected: u64,
    ) -> Start {
        let kept = match self {
            Self::Kept => own.renumbered(expected, own.pad()),
            _ => own,
        };
        // The question is of a filled item; a handed-over one reads as written, so D5's bare marker
        // keeps its number.
        let filled = self == Self::Kept;
        let opens = |number| opens(new, parsed, meant.marker, number, filled);
        let restarts = match self {
            Self::Moved => true,
            Self::Adopted => !blank_above(new, meant.line),
            Self::HandedOver | Self::Kept => !opens(kept) && opens(kept.renumbered(1, 1)),
        };
        if restarts {
            Start::Restart
        } else {
            Start::Expected(kept.value)
        }
    }
}

/// Whether `holder` adopts `item`: a sibling of its run, or of a list right below the run with no
/// blank line above it; the rest of the block keeps its lists (S2, D-d).
fn adoptable(text: &str, items: &[Read], holder: usize, item: &Read) -> bool {
    items[holder].list == item.list
        || items
            .iter()
            .find(|other| other.list == item.list)
            .is_none_or(|first| !blank_above(text, line_start(text, first.marker)))
}

/// Whether the line above the one starting at `line` is blank.
fn blank_above(text: &str, line: usize) -> bool {
    line.checked_sub(1)
        .is_some_and(|end| is_blank_line(&text[line_start(text, end)..end]))
}

/// Whether `new`, which parses as `parsed`, opens an item at `marker` with `number` written there,
/// and text after a bare marker when `filled` (D-a, sixth corrections).
fn opens(new: &str, parsed: &[Read], marker: usize, number: Number, filled: bool) -> bool {
    let Some(written) = number_at(new, marker) else {
        return false;
    };
    let (past, end) = (marker + written.digits + 1, line_end(new, marker));
    let fill = filled && new[past..end].trim().is_empty();
    if written == number && !fill {
        return parsed.iter().any(|item| item.marker == marker);
    }
    let rest = if fill { " x" } else { &new[past..end] };
    let candidate = format!(
        "{}{:0width$}{}{rest}{}",
        &new[..marker],
        number.value,
        char::from(number.delimiter),
        &new[end..],
        width = number.digits,
    );
    oracle(&candidate)
        .0
        .iter()
        .any(|item| item.marker == marker)
}
