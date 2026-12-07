//! The item table: per role in the result, where the number's value comes from, how it pads, and
//! whether the stop rule holds (`l4/D6-decisions.md`, cited by id).

use super::placed::Half;
use super::start::Origin;

/// What an item is to the walk in the result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Role {
    /// The first item of a list in the result (K1).
    First,
    /// `↩`'s upper item (S4).
    Upper,
    /// `↩`'s lower item (S4).
    Lower,
    Moved,
    /// An adopted item whose previous sibling is of another old list: it counts up (S1).
    Joining,
    Adopted,
    HandedOver,
    /// A kept sibling below an ordered item added, removed or moved (D-b).
    Walked,
    /// A kept sibling no walk reaches (F2).
    Untouched,
}

/// Where an item's value comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Value {
    Own,
    /// The start rule of its origin (`start.rs`).
    Start,
    /// The previous sibling's plus one.
    Next,
}

/// How an item pads: as its own number (P4), as its start (P2), as its run (P3, D-c), or as the
/// walk it is in: unpadded below a restart, its own else; a join's width does not pass (P2, P4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Padding {
    Own,
    Start,
    Run,
    Walk,
}

/// A run's padding, set by the item that opens or joins it and inherited by its later items.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Pad {
    /// The item's own leading zeros.
    Own,
    Unpadded,
    /// The width of the sibling joined.
    Like(usize),
}

/// An item's three answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Answer {
    pub(super) value: Value,
    pub(super) padding: Padding,
    /// A number out of sequence before the edit stays, but past a restart (G3, G6).
    pub(super) stops: bool,
}

impl Role {
    /// The role of an item `first` in its list, of `half` and `origin`, that `joins` a list of
    /// another old list or is `reached` by a walk.
    pub(super) fn of(
        first: bool,
        half: Option<Half>,
        origin: Origin,
        joins: bool,
        reached: bool,
    ) -> Self {
        match (half, origin) {
            _ if first => Self::First,
            (Some(Half::Upper), _) => Self::Upper,
            (Some(Half::Lower), _) => Self::Lower,
            (None, Origin::Moved) => Self::Moved,
            (None, Origin::Adopted) if joins => Self::Joining,
            (None, Origin::Adopted) => Self::Adopted,
            (None, Origin::HandedOver) => Self::HandedOver,
            (None, Origin::Kept) if reached => Self::Walked,
            (None, Origin::Kept) => Self::Untouched,
        }
    }

    pub(super) const fn answer(self) -> Answer {
        let (value, padding, stops) = match self {
            Self::First => (Value::Start, Padding::Start, true),
            Self::Upper | Self::Untouched => (Value::Own, Padding::Own, false),
            Self::Lower => (Value::Next, Padding::Own, false),
            Self::Moved | Self::Joining => (Value::Next, Padding::Run, false),
            Self::Adopted | Self::HandedOver => (Value::Next, Padding::Run, true),
            Self::Walked => (Value::Next, Padding::Walk, true),
        };
        Answer {
            value,
            padding,
            stops,
        }
    }
}
