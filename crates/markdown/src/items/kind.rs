//! A list marker's kind, as the markers a command writes copy it (list editing spec, D2, D4).

use super::marker_end;

/// A marker as a sibling copies it: a bullet's byte, or a number with its digit count and its
/// delimiter (D2, rule 6, D4).
#[derive(Clone, Copy)]
pub(crate) enum Kind {
    Bullet(u8),
    Number {
        value: u64,
        digits: usize,
        delimiter: u8,
    },
}

impl Kind {
    /// The marker at `marker`.
    pub(crate) fn at(text: &str, marker: usize) -> Self {
        let end = marker_end(text, marker) - 1;
        let byte = text.as_bytes()[end];
        if end == marker {
            return Self::Bullet(byte);
        }
        #[expect(
            clippy::expect_used,
            reason = "CommonMark caps a list number at 9 digits"
        )]
        let value = text[marker..end]
            .parse::<u64>()
            .expect("a list number fits u64");
        Self::Number {
            value,
            digits: end - marker,
            delimiter: byte,
        }
    }

    /// The byte its list keeps: a bullet's, or a number's delimiter.
    pub(crate) fn byte(self) -> u8 {
        match self {
            Self::Bullet(byte)
            | Self::Number {
                delimiter: byte, ..
            } => byte,
        }
    }

    /// A number list's first marker, `1` and `delimiter`.
    pub(crate) fn first(delimiter: u8) -> Self {
        Self::Number {
            value: 1,
            digits: 1,
            delimiter,
        }
    }

    /// The marker item `step` of a moved run of this kind writes: past the numbers of the list it
    /// goes on, whose last marker is `joined`, else a new list's first ones (D4, R1).
    pub(crate) fn moved(self, joined: Option<Self>, step: u64) -> (Self, u64) {
        match (joined, self) {
            (Some(kind), _) => (kind, step + 1),
            // A list that starts past 1 cannot interrupt its new parent's paragraph.
            (None, Self::Number { delimiter, .. }) => (Self::first(delimiter), step),
            (None, kind @ Self::Bullet(_)) => (kind, 0),
        }
    }

    /// The length of `nth(step)`.
    pub(crate) fn width(self, step: u64) -> usize {
        match self {
            Self::Bullet(_) => 1,
            Self::Number { value, digits, .. } => {
                let shown = (value + step)
                    .checked_ilog10()
                    .map_or(1, |log| log as usize + 1);
                shown.max(digits) + 1
            }
        }
    }

    /// The marker `step` siblings past it, a number zero-padded to its digit count.
    pub(crate) fn nth(self, step: u64) -> String {
        match self {
            Self::Bullet(byte) => char::from(byte).to_string(),
            Self::Number {
                value,
                digits,
                delimiter,
            } => format!("{:0digits$}{}", value + step, char::from(delimiter)),
        }
    }
}
