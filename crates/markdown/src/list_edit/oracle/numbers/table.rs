//! The item table: per role in the result, where the number comes from and whether the stop rule
//! holds (`l4/D6-consolidated.md`, sections 2 to 4; clause ids from its history).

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

/// What stands above an item in its list of the result.
#[derive(Debug, Clone, Copy)]
pub(super) struct Above {
    /// It is of another old list than the item.
    pub(super) joins: bool,
    /// A walk reaches the item, from it or from an edit above in the item's old list.
    pub(super) reached: bool,
}

/// An item's answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Answer {
    /// Its own number, bytes and all; no walk goes on below it.
    Own,
    /// Its origin's start rule, under the stop rule, which a restart passes. A walk goes on below it
    /// when its number changes.
    Start,
    /// The previous sibling's number plus one, under the stop rule when `stops`; with `joined`, in
    /// the kind and delimiter of a sibling of another old list it follows (P3, E6).
    Next { joined: bool, stops: bool },
}

impl Role {
    /// The role of an item of `half` and `origin`, with `above` it in its list, if anything.
    pub(super) fn of(above: Option<Above>, half: Option<Half>, origin: Origin) -> Self {
        match (above, half, origin) {
            (None, _, _) => Self::First,
            (Some(_), Some(Half::Upper), _) => Self::Upper,
            (Some(_), Some(Half::Lower), _) => Self::Lower,
            (Some(_), None, Origin::Moved) => Self::Moved,
            (Some(Above { joins: true, .. }), None, Origin::Adopted) => Self::Joining,
            (Some(_), None, Origin::Adopted) => Self::Adopted,
            (Some(_), None, Origin::HandedOver) => Self::HandedOver,
            (Some(Above { reached: true, .. }), None, Origin::Kept) => Self::Walked,
            (Some(_), None, Origin::Kept) => Self::Untouched,
        }
    }

    pub(super) const fn answer(self) -> Answer {
        match self {
            Self::First => Answer::Start,
            Self::Upper | Self::Untouched => Answer::Own,
            Self::Lower => Answer::Next {
                joined: false,
                stops: false,
            },
            Self::Moved | Self::Joining => Answer::Next {
                joined: true,
                stops: false,
            },
            Self::Adopted | Self::HandedOver => Answer::Next {
                joined: true,
                stops: true,
            },
            Self::Walked => Answer::Next {
                joined: false,
                stops: true,
            },
        }
    }
}
