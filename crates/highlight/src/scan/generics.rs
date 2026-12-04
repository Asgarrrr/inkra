//! Where a line's generic lists close: a short look-ahead, then one pairing of the line.

use std::cell::OnceCell;

use super::{is_word, prefix_end};

/// Longer than a generic list written by hand, so most lines never pair the whole line.
const LOOK_AHEAD: usize = 64;
// The look-ahead's stack is one `u64`, a bit per byte at most, so it never shifts by 64.
const _: () = assert!(LOOK_AHEAD <= u64::BITS as usize);

/// The end of the literal a lexer starts at `at`, the line end when it stays open there, or
/// `None` when no literal starts there.
pub(crate) type LiteralEnd = fn(&[u8], usize) -> Option<usize>;

/// Where a line's generic lists close. A list that a short look-ahead leaves open is found in a
/// pairing of the line, made once, so the line lexes in linear time.
pub(crate) struct Generics<'a> {
    bytes: &'a [u8],
    literal: Option<LiteralEnd>,
    ends: OnceCell<Vec<(usize, usize)>>,
}

impl<'a> Generics<'a> {
    /// A line whose literals the walk cannot see, so it sees no group either (`angle`).
    pub(crate) fn new(bytes: &'a [u8]) -> Self {
        Self {
            bytes,
            literal: None,
            ends: OnceCell::new(),
        }
    }

    /// A line whose literals `literal` ends, so they hide their bytes and brackets are groups.
    pub(crate) fn with_literals(bytes: &'a [u8], literal: LiteralEnd) -> Self {
        Self {
            literal: Some(literal),
            ..Self::new(bytes)
        }
    }

    /// The end of the generic list whose `<` is at `open`, if it closes on the line before a `;`,
    /// `{` or closer outside the groups nested in it (`Angle`); the `>` of `->` and `=>` closes none.
    pub(crate) fn end(&self, open: usize) -> Option<usize> {
        if self.bytes.get(open) != Some(&b'<') {
            return None;
        }
        self.look_ahead(open)
            .unwrap_or_else(|Undecided| self.paired_end(open))
    }

    /// Whether a list asked about reached the line's pairing.
    #[cfg(test)]
    pub(crate) fn paired(&self) -> bool {
        self.ends.get().is_some()
    }

    /// `end` from the line's pairing; kept out of line, since only long lists reach it.
    #[cold]
    #[inline(never)]
    fn paired_end(&self, open: usize) -> Option<usize> {
        // From the first undecided `<`: lexers ask in the line's order, from code, never a literal.
        let ends = self.ends.get_or_init(|| self.pair(open));
        let index = ends.binary_search_by_key(&open, |&(open, _)| open).ok()?;
        Some(ends[index].1)
    }

    /// `end` from the `LOOK_AHEAD` bytes from `open`, when they decide it.
    fn look_ahead(&self, open: usize) -> Result<Option<usize>, Undecided> {
        // The walk's stack, top at bit 0, a set bit a list and a clear one a group. `open`'s list
        // is its highest set bit, so the stack is empty once that list pops.
        let mut stack = 1_u64;
        let limit = open + LOOK_AHEAD;
        // A range, so every step is past the one before whatever a literal function answers.
        let mut walk = open + 1..self.bytes.len().min(limit);
        while let Some(at) = walk.next() {
            match angle(self.bytes, at, self.literal) {
                Angle::ListOpen => stack = stack << 1 | 1,
                Angle::ListClose if stack & 1 == 1 => {
                    stack >>= 1;
                    if stack == 0 {
                        return Ok(Some(at + 1));
                    }
                }
                angle @ (Angle::BraceOpen | Angle::GroupClose | Angle::Semicolon) => {
                    stack >>= stack.trailing_ones();
                    if stack == 0 {
                        return Ok(None);
                    }
                    match angle {
                        Angle::BraceOpen => stack <<= 1,
                        Angle::GroupClose => stack >>= 1,
                        _ => {}
                    }
                }
                Angle::GroupOpen => stack <<= 1,
                Angle::Literal(literal) => {
                    if let Some(end) = literal(self.bytes, at) {
                        if end >= self.bytes.len() {
                            return Ok(None);
                        }
                        walk.start = walk.start.max(end);
                    }
                }
                _ => {}
            }
        }
        if self.bytes.len() <= limit {
            Ok(None)
        } else {
            Err(Undecided)
        }
    }

    /// Every `<` from `from` whose list closes, with its end, as `(open, end)` in the line's order.
    fn pair(&self, from: usize) -> Vec<(usize, usize)> {
        let bytes = self.bytes;
        let mut ends = Vec::new();
        // The open lists, as indices into `ends`, and groups, as `None`.
        let mut opens: Vec<Option<usize>> = Vec::new();
        let mut walk = from..bytes.len();
        while let Some(at) = walk.next() {
            match angle(bytes, at, self.literal) {
                Angle::ListOpen => {
                    opens.push(Some(ends.len()));
                    ends.push((at, None));
                }
                Angle::ListClose => {
                    if let Some(&Some(index)) = opens.last() {
                        ends[index].1 = Some(at + 1);
                        opens.pop();
                    }
                }
                angle @ (Angle::BraceOpen | Angle::GroupClose | Angle::Semicolon) => {
                    while let Some(Some(_)) = opens.last() {
                        opens.pop();
                    }
                    match angle {
                        Angle::BraceOpen => opens.push(None),
                        Angle::GroupClose => {
                            opens.pop();
                        }
                        _ => {}
                    }
                }
                Angle::GroupOpen => opens.push(None),
                Angle::Literal(literal) => {
                    if let Some(end) = literal(bytes, at) {
                        walk.start = walk.start.max(end);
                    }
                }
                Angle::Other => {}
            }
        }
        // Open ones dropped, so a line of lists that never close searches an empty table.
        ends.into_iter()
            .filter_map(|(open, end)| Some((open, end?)))
            .collect()
    }
}

/// The look-ahead reached its limit with the list still open.
struct Undecided;

/// What the byte at `at` does to a stack of generic lists and the groups nested in them. A group
/// hides its bytes from the lists below it, so `[u8; 4]`'s `;` ends no list, and a literal hides
/// its bytes from every list.
enum Angle {
    /// `<` pushes a list.
    ListOpen,
    /// `>` pops the list on top, if a list is on top.
    ListClose,
    /// `(` or `[` pushes a group.
    GroupOpen,
    /// `)`, `]` or `}` drops the lists on top, then pops the group on top, as each lexer's closer.
    GroupClose,
    /// `{` drops the lists on top, then pushes a group.
    BraceOpen,
    /// `;` drops the lists on top.
    Semicolon,
    /// A byte that can start a literal, which the walk skips whole, to the end the function gives.
    Literal(LiteralEnd),
    Other,
}

fn angle(bytes: &[u8], at: usize, literal: Option<LiteralEnd>) -> Angle {
    let before = || at.checked_sub(1).map(|before| bytes[before]);
    match (bytes[at], literal) {
        (b'<', _) => Angle::ListOpen,
        (b'>', _) if !matches!(before(), Some(b'-' | b'=')) => Angle::ListClose,
        (b'{', _) => Angle::BraceOpen,
        (b';', _) => Angle::Semicolon,
        // A walk that cannot see a literal cannot tell its `(` from a group's: `<K, "(">`.
        (b'(' | b'[', Some(_)) => Angle::GroupOpen,
        (b'}', _) | (b')' | b']', Some(_)) => Angle::GroupClose,
        (b'"' | b'\'' | b'/', Some(literal)) => Angle::Literal(literal),
        (b'r' | b'b' | b'c', Some(literal))
            if prefix_end(bytes, at).is_some() && !before().is_some_and(is_word) =>
        {
            Angle::Literal(literal)
        }
        _ => Angle::Other,
    }
}

#[cfg(test)]
mod tests;
