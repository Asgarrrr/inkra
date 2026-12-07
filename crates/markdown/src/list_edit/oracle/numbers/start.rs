//! The number the first item of a list in the result starts at, by where it comes from (D4, D5,
//! D6, Q1; E1, E4, E5, G3 to G5, G9).

use super::super::leaves::{Block, blocks, line_kind};
use super::super::relaxed::lead_end;
use super::super::{Container, Read, containers_in, line_end, line_start, parent};
use super::placed::Meant;

/// Where an item in the result comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Origin {
    /// The command moved it to another list and depth: its run counts up (D4, E3).
    Moved,
    /// Its parent changed and its old parent stays: a moved item adopted it (D4, L2 amendment 3).
    Adopted,
    /// Its old parent is gone: `⌫` handed its list to the item above (D5).
    HandedOver,
    /// Its list and parent stay, or the edit adds it.
    Kept,
}

impl Origin {
    /// Where `meant` comes from, under `holder`, its meant parent's old index and whether that
    /// parent is an added item on an old line it rewrites: a fallback line's item that left its
    /// holder (D3, D8), not the old item it copies, whose children an item `↩` adds takes along
    /// (decision 6). `kept` says whether an old item is still meant.
    pub(super) fn of(
        items: &[Read],
        meant: &Meant,
        holder: Option<(usize, bool)>,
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
        } else {
            Self::Adopted
        }
    }

    /// The number `meant`, `item` in `text`, starts its list in `new` at, the list's old start
    /// `start`:
    /// - moved or adopted, `1`, kept with a blank line above it (E4);
    /// - handed over, `1` right under paragraph text unless its marker is bare, else kept (E1, E5,
    ///   G5, G9);
    /// - else the old start, `1` right under paragraph text (Q1, G3, G4).
    pub(super) fn start(
        self,
        text: &str,
        new: &str,
        item: &Read,
        meant: &Meant,
        start: u64,
    ) -> u64 {
        let own = item.number.map_or(1, |number| number.value);
        let under = || under_text(new, meant.line, meant.marker);
        match self {
            Self::Moved | Self::Adopted if blank_above(new, meant.line) => own,
            Self::Moved | Self::Adopted => 1,
            Self::HandedOver if under() && !bare(text, item) => 1,
            Self::HandedOver => own,
            Self::Kept if under() => 1,
            Self::Kept => start,
        }
    }
}

/// Whether the line above the one starting at `line` is blank.
fn blank_above(new: &str, line: usize) -> bool {
    line.checked_sub(1).is_some_and(|end| {
        new[line_start(new, end)..end]
            .trim_matches([' ', '\t', '>'])
            .is_empty()
    })
}

/// Whether nothing follows `item`'s marker: D5's empty item, which reads as text under a paragraph
/// whatever its number. A task box is content there (G9).
fn bare(text: &str, item: &Read) -> bool {
    let past = item.marker + item.number.map_or(1, |number| number.digits + 1);
    text[past.min(text.len())..line_end(text, item.marker)]
        .trim()
        .is_empty()
}

/// Whether the line starting at `line`, holding the marker at `marker`, lies right under paragraph
/// text in its own container, as `new`'s parse reads them: the line above is paragraph text, and
/// the same quotes and items hold both lines, a lazy line's own quotes alone (G4, G5).
fn under_text(new: &str, line: usize, marker: usize) -> bool {
    let Some(end) = line.checked_sub(1) else {
        return false;
    };
    let above = line_start(new, end);
    let containers = containers_in(new);
    line_kind(new, &blocks(new), above) == Some(Block::Paragraph)
        && holders(new, &containers, above, None) == holders(new, &containers, line, Some(marker))
}

/// The quotes and items holding the line starting at `line`, outermost first, but the item at
/// `except`; past the `>`s the line writes, a lazy line's, none.
fn holders(
    text: &str,
    containers: &[(Container, usize, usize)],
    line: usize,
    except: Option<usize>,
) -> Vec<usize> {
    let mut quotes = text[line..lead_end(text, line)].matches('>').count();
    let mut out = Vec::new();
    for &(kind, start, end) in containers {
        if kind == Container::List
            || Some(start) == except
            || line_start(text, start) > line
            || line >= end
        {
            continue;
        }
        if kind == Container::Quote {
            if quotes == 0 {
                break;
            }
            quotes -= 1;
        }
        out.push(start);
    }
    out
}
