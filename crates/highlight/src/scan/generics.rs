//! Where a line's generic lists close: a short look-ahead, then one pairing of the line.

use std::cell::RefCell;
use std::ops::Range;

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
    ends: RefCell<Option<Pairs>>,
}

/// The `<` a line's pairing starts at, and `pair`'s answer from there.
type Pairs = (usize, Vec<(usize, usize)>);

impl<'a> Generics<'a> {
    /// A line whose literals the walk cannot see, so it sees no group either (`angle`).
    pub(crate) fn new(bytes: &'a [u8]) -> Self {
        Self {
            bytes,
            literal: None,
            ends: RefCell::default(),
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
        self.ends.borrow().is_some()
    }

    /// `end` from the line's pairing; kept out of line, since only long lists reach it.
    #[cold]
    #[inline(never)]
    fn paired_end(&self, open: usize) -> Option<usize> {
        let mut pairing = self.ends.borrow_mut();
        // A pairing answers no list before its start: an earlier one pairs the line again.
        if pairing.as_ref().is_some_and(|&(from, _)| open < from) {
            *pairing = None;
        }
        // From a `<` a lexer asks from code, so never inside a literal.
        let (_, ends) = pairing.get_or_insert_with(|| (open, self.pair(open)));
        let index = ends.binary_search_by_key(&open, |&(open, _)| open).ok()?;
        Some(ends[index].1)
    }

    /// `end` from the `LOOK_AHEAD` bytes from `open`, when they decide it.
    fn look_ahead(&self, open: usize) -> Result<Option<usize>, Undecided> {
        let mut bits = Bits {
            stack: 1,
            end: None,
        };
        let limit = open + LOOK_AHEAD;
        let stop = self.walk(open + 1..self.bytes.len().min(limit), &mut bits);
        if bits.done() {
            Ok(bits.end)
        } else if stop >= self.bytes.len() {
            // The line, or a literal open to its end, ended with the list open.
            Ok(None)
        } else {
            Err(Undecided)
        }
    }

    /// Every `<` from `from` whose list closes, with its end, as `(open, end)` in the line's order.
    fn pair(&self, from: usize) -> Vec<(usize, usize)> {
        let mut pairing = Pairing::default();
        self.walk(from..self.bytes.len(), &mut pairing);
        // Open ones dropped, so a line of lists that never close searches an empty table.
        pairing
            .ends
            .into_iter()
            .filter_map(|(open, end)| Some((open, end?)))
            .collect()
    }

    /// Moves `stack` by each byte of `walk` but a literal's, which it skips whole, until the stack
    /// is done: where the walk stopped.
    fn walk(&self, mut walk: Range<usize>, stack: &mut impl Stack) -> usize {
        // A range, so every step is past the one before whatever a literal function answers.
        while let Some(at) = walk.next() {
            match angle(self.bytes, at, self.literal) {
                Angle::Literal(literal) => {
                    if let Some(end) = literal(self.bytes, at) {
                        walk.start = walk.start.max(end);
                    }
                }
                angle => {
                    angle.apply(stack, at);
                    if stack.done() {
                        break;
                    }
                }
            }
        }
        walk.start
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

impl Angle {
    /// Moves `stack` as the byte at `at`, of this angle, does.
    fn apply(self, stack: &mut impl Stack, at: usize) {
        match self {
            Angle::ListOpen => stack.push_list(at),
            Angle::ListClose => {
                if stack.list_on_top() {
                    stack.pop(Some(at + 1));
                }
            }
            Angle::GroupOpen => stack.push_group(),
            Angle::GroupClose | Angle::BraceOpen | Angle::Semicolon => {
                while stack.list_on_top() {
                    stack.pop(None);
                }
                match self {
                    Angle::GroupClose => stack.pop(None),
                    Angle::BraceOpen => stack.push_group(),
                    _ => {}
                }
            }
            Angle::Literal(_) | Angle::Other => {}
        }
    }
}

/// Open lists and the groups nested in them, top last, as `Angle::apply` moves them.
trait Stack {
    /// Pushes the list whose `<` is at `open`.
    fn push_list(&mut self, open: usize);
    fn push_group(&mut self);
    fn list_on_top(&self) -> bool;
    /// Pops the top entry, if any: a list that closes at `end`, or never when `end` is `None`.
    fn pop(&mut self, end: Option<usize>);
    /// Whether the walk may stop.
    fn done(&self) -> bool;
}

/// The look-ahead's stack, a bit per entry, top at bit 0, a set bit a list and a clear one a group.
/// The list asked about is the highest set bit, so the stack is empty once that list pops.
struct Bits {
    stack: u64,
    /// The end of the last list popped.
    end: Option<usize>,
}

impl Stack for Bits {
    fn push_list(&mut self, _: usize) {
        self.stack = self.stack << 1 | 1;
    }

    fn push_group(&mut self) {
        self.stack <<= 1;
    }

    fn list_on_top(&self) -> bool {
        self.stack & 1 == 1
    }

    fn pop(&mut self, end: Option<usize>) {
        self.stack >>= 1;
        self.end = end;
    }

    fn done(&self) -> bool {
        self.stack == 0
    }
}

/// The pairing's stack, which walks the whole line.
#[derive(Default)]
struct Pairing {
    /// Every list pushed, as `(open, end)` in the line's order; `end` once it closes.
    ends: Vec<(usize, Option<usize>)>,
    /// The open lists, as indices into `ends`, and groups, as `None`.
    opens: Vec<Option<usize>>,
}

impl Stack for Pairing {
    fn push_list(&mut self, open: usize) {
        self.opens.push(Some(self.ends.len()));
        self.ends.push((open, None));
    }

    fn push_group(&mut self) {
        self.opens.push(None);
    }

    fn list_on_top(&self) -> bool {
        matches!(self.opens.last(), Some(Some(_)))
    }

    fn pop(&mut self, end: Option<usize>) {
        if let Some(Some(index)) = self.opens.pop() {
            self.ends[index].1 = end;
        }
    }

    fn done(&self) -> bool {
        false
    }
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
