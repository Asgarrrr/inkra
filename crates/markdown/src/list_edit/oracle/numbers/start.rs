//! Where a list in the result starts its numbers, by where its first item comes from.

use super::super::leaves::{Block, blocks, kind_at, last_byte};
use super::super::{Container, Read, containers_in, is_blank_line, line_end, line_start, parent};
use super::placed::Meant;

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

/// A list's first number: a restart, which passes the stop rule, or the number the list expects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Start {
    Restart(u64),
    Expected(u64),
}

impl Origin {
    /// Where `meant` comes from, under `holder`, its meant parent's old index and `rewrote`, which
    /// adopted the old list `adopts` first.
    pub(super) fn of(
        items: &[Read],
        meant: &Meant,
        holder: Option<(usize, bool)>,
        adopts: Option<usize>,
        kept: impl Fn(usize) -> bool,
    ) -> Self {
        let item = &items[meant.old];
        let old_parent = parent(items, meant.old);
        if meant.added {
            Self::Kept
        } else if meant.list != item.list && meant.depth != item.depth {
            Self::Moved
        } else if holder == old_parent.map(|old| (old, false)) && meant.list == item.list {
            Self::Kept
        } else if old_parent.is_some_and(|old| !kept(old)) {
            Self::HandedOver
        } else if adopts.is_some_and(|list| list != item.list) {
            // Only the run's siblings or the list right below it are adopted; the rest stays (S2).
            Self::Kept
        } else {
            Self::Adopted
        }
    }

    /// The start of the list `meant` opens in `new`, `expected` the list's old start (E1–E5, G3–G9).
    pub(super) fn start(
        self,
        text: &str,
        new: &str,
        item: &Read,
        meant: &Meant,
        expected: u64,
    ) -> Start {
        let own = item.number.map_or(1, |number| number.value);
        let under = || under_text(new, meant.line, meant.marker);
        let restarts = match self {
            Self::Moved => true,
            Self::Adopted => !blank_above(new, meant.line),
            Self::HandedOver => under() && !bare(text, item),
            Self::Kept => under(),
        };
        if restarts {
            Start::Restart(1)
        } else if self == Self::Kept {
            Start::Expected(expected)
        } else {
            Start::Expected(own)
        }
    }
}

/// Whether the line above the one starting at `line` is blank.
fn blank_above(new: &str, line: usize) -> bool {
    line.checked_sub(1)
        .is_some_and(|end| is_blank_line(&new[line_start(new, end)..end]))
}

/// Whether nothing follows `item`'s marker: D5's empty item; a task box is content (G9).
fn bare(text: &str, item: &Read) -> bool {
    let past = item.marker + item.number.map_or(1, |number| number.digits + 1);
    text[past.min(text.len())..line_end(text, item.marker)]
        .trim()
        .is_empty()
}

/// Whether the block right above `line` is a paragraph the containers of `marker`'s list hold.
fn under_text(new: &str, line: usize, marker: usize) -> bool {
    let Some(above) = line
        .checked_sub(1)
        .and_then(|end| last_byte(new, line_start(new, end)))
    else {
        return false;
    };
    let containers = containers_in(new);
    kind_at(&blocks(new), above) == Some(Block::Paragraph)
        && holders(&containers, above, None) == holders(&containers, marker, Some(marker))
}

/// The quotes and items whose parsed range holds byte `at`, but the item at `except`.
fn holders(
    containers: &[(Container, usize, usize)],
    at: usize,
    except: Option<usize>,
) -> Vec<usize> {
    containers
        .iter()
        .filter(|&&(kind, start, end)| {
            kind != Container::List && Some(start) != except && start <= at && at < end
        })
        .map(|&(_, start, _)| start)
        .collect()
}
