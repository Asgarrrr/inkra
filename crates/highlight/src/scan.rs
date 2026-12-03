//! Byte scanning every lexer shares: words, spaces, numbers, quoted strings, and the line's token
//! sink. Every byte a scan stops on is ASCII, so every end is a char boundary.

use std::cell::OnceCell;
use std::ops::Range;

use inkra_text::ByteOffset;

use crate::TokenClass;
use crate::state::Open;

/// A word byte is ASCII alphanumeric, `_` or non-ASCII, so a word ends on a char boundary.
pub(crate) fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || !byte.is_ascii()
}

pub(crate) fn is_ident_start(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || byte == b'_' || !byte.is_ascii()
}

/// The end of the run from `at` of bytes that `keep` accepts.
pub(crate) fn end_while(bytes: &[u8], at: usize, keep: impl Fn(u8) -> bool) -> usize {
    bytes[at..]
        .iter()
        .position(|&byte| !keep(byte))
        .map_or(bytes.len(), |len| at + len)
}

pub(crate) fn word_end(bytes: &[u8], at: usize) -> usize {
    end_while(bytes, at, is_word)
}

pub(crate) fn skip_spaces(bytes: &[u8], at: usize) -> usize {
    end_while(bytes, at, |byte| byte.is_ascii_whitespace())
}

/// Two or more of `[A-Z0-9_]` from an ASCII uppercase letter.
pub(crate) fn is_all_caps(name: &str) -> bool {
    let bytes = name.as_bytes();
    bytes.len() >= 2
        && bytes[0].is_ascii_uppercase()
        && bytes
            .iter()
            .all(|&byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_')
}

/// The end of the number at `at`, a digit or a `.` before one: `[0-9A-Za-z_]`, at most one `.`
/// before any exponent, and a decimal exponent's sign.
pub(crate) fn number(bytes: &[u8], at: usize) -> usize {
    let decimal = !(bytes[at] == b'0' && matches!(bytes.get(at + 1), Some(b'x' | b'o' | b'b')));
    let mut end = at;
    loop {
        end += bytes[end..]
            .iter()
            .take_while(|&&byte| byte.is_ascii_alphanumeric() || byte == b'_')
            .count();
        let taken = &bytes[at..end];
        let exponent = decimal && taken.iter().any(|&byte| matches!(byte, b'e' | b'E'));
        let joins = bytes
            .get(end + 1)
            .is_none_or(|&byte| byte != b'.' && !is_ident_start(byte));
        match bytes.get(end) {
            Some(b'+' | b'-') if decimal && matches!(taken.last(), Some(b'e' | b'E')) => end += 1,
            Some(b'.') if !exponent && !taken.contains(&b'.') && joins => end += 1,
            _ => return end,
        }
    }
}

/// Scans a string open from `at` that closes on `quote`, thrice when `triple`; a `\` skips the
/// next byte when `escapes`. The end of its closer, or `None` at the line end.
pub(crate) fn quoted(
    bytes: &[u8],
    mut at: usize,
    quote: u8,
    triple: bool,
    escapes: bool,
) -> Option<usize> {
    let closer = if triple { 3 } else { 1 };
    while let Some(&byte) = bytes.get(at) {
        if byte == b'\\' && escapes {
            at += 2;
        } else if byte == quote
            && bytes
                .get(at..at + closer)
                .is_some_and(|run| run.iter().all(|&byte| byte == quote))
        {
            return Some(at + closer);
        } else {
            at += 1;
        }
    }
    None
}

/// The end of the string prefix at `at`, `r`, `b`, `c`, `br` or `cr`, when a `"`, `'` or `#`
/// follows it.
pub(crate) fn prefix_end(bytes: &[u8], at: usize) -> Option<usize> {
    let end = match bytes[at..] {
        [b'b' | b'c', b'r', ..] => at + 2,
        [b'r' | b'b' | b'c', ..] => at + 1,
        _ => return None,
    };
    matches!(bytes.get(end), Some(b'"' | b'\'' | b'#')).then_some(end)
}

/// The end of `word(.word)*` from the word at `at`.
pub(crate) fn dotted_end(bytes: &[u8], at: usize) -> usize {
    let mut end = word_end(bytes, at);
    while bytes.get(end) == Some(&b'.') && bytes.get(end + 1).copied().is_some_and(is_ident_start) {
        end = word_end(bytes, end + 1);
    }
    end
}

/// Longer than a generic list written by hand, so most lines never pair the whole line.
const LOOK_AHEAD: usize = 64;
// The look-ahead's stack is one `u64`, a bit per byte at most, so it never shifts by 64.
const _: () = assert!(LOOK_AHEAD <= u64::BITS as usize);

/// The end of the literal or comment a lexer starts at `at`, the line end when it stays open
/// there, or `None` when none starts there.
pub(crate) type LiteralEnd = fn(&[u8], usize) -> Option<usize>;

/// Where a line's generic lists close. A list that a short look-ahead leaves open is found in a
/// pairing of the line, made once, so the line lexes in linear time.
pub(crate) struct Generics<'a> {
    bytes: &'a [u8],
    literal: LiteralEnd,
    ends: OnceCell<Vec<(usize, usize)>>,
}

impl<'a> Generics<'a> {
    /// A line of a script lexer, whose literals `script_literal` ends.
    pub(crate) fn new(bytes: &'a [u8]) -> Self {
        Self::with_literals(bytes, script_literal)
    }

    pub(crate) fn with_literals(bytes: &'a [u8], literal: LiteralEnd) -> Self {
        Self {
            bytes,
            literal,
            ends: OnceCell::new(),
        }
    }

    /// The end of the generic list whose `<` is at `open`, if it closes on the line before a `;`,
    /// `{` or `}` outside the groups nested in it (`Angle`); the `>` of `->` and `=>` closes none.
    pub(crate) fn end(&self, open: usize) -> Option<usize> {
        if self.bytes.get(open) != Some(&b'<') {
            return None;
        }
        self.look_ahead(open)
            .unwrap_or_else(|Undecided| self.paired_end(open))
    }

    /// `end` from the line's pairing; kept out of line, since only long lists reach it.
    #[cold]
    #[inline(never)]
    fn paired_end(&self, open: usize) -> Option<usize> {
        // Lexers ask in the line's order, so the pairing starts at code, never inside a literal.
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
        let mut at = open + 1;
        while at < self.bytes.len().min(limit) {
            match angle(self.bytes, at) {
                Angle::ListOpen => stack = stack << 1 | 1,
                Angle::GroupOpen => stack <<= 1,
                Angle::ListClose if stack & 1 == 1 => {
                    stack >>= 1;
                    if stack == 0 {
                        return Ok(Some(at + 1));
                    }
                }
                Angle::GroupClose if stack & 1 == 0 => stack >>= 1,
                angle @ (Angle::BraceOpen | Angle::BraceClose | Angle::Semicolon) => {
                    stack >>= stack.trailing_ones();
                    if stack == 0 {
                        return Ok(None);
                    }
                    match angle {
                        Angle::BraceOpen => stack <<= 1,
                        Angle::BraceClose => stack >>= 1,
                        _ => {}
                    }
                }
                Angle::Literal => {
                    if let Some(end) = (self.literal)(self.bytes, at) {
                        at = end;
                        continue;
                    }
                }
                _ => {}
            }
            at += 1;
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
        let mut at = from;
        while at < bytes.len() {
            match angle(bytes, at) {
                Angle::ListOpen => {
                    opens.push(Some(ends.len()));
                    ends.push((at, None));
                }
                Angle::GroupOpen => opens.push(None),
                Angle::ListClose => {
                    if let Some(&Some(index)) = opens.last() {
                        ends[index].1 = Some(at + 1);
                        opens.pop();
                    }
                }
                Angle::GroupClose => {
                    if opens.last() == Some(&None) {
                        opens.pop();
                    }
                }
                angle @ (Angle::BraceOpen | Angle::BraceClose | Angle::Semicolon) => {
                    while let Some(Some(_)) = opens.last() {
                        opens.pop();
                    }
                    match angle {
                        Angle::BraceOpen => opens.push(None),
                        Angle::BraceClose => {
                            opens.pop();
                        }
                        _ => {}
                    }
                }
                Angle::Literal => {
                    if let Some(end) = (self.literal)(bytes, at) {
                        at = end;
                        continue;
                    }
                }
                Angle::Other => {}
            }
            at += 1;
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
    /// `)` or `]` pops the group on top, if a group is on top.
    GroupClose,
    /// `{` drops the lists on top, then pushes a group.
    BraceOpen,
    /// `}` drops the lists on top, then pops the group on top.
    BraceClose,
    /// `;` drops the lists on top.
    Semicolon,
    /// A byte that can start a literal, which the walk then skips whole.
    Literal,
    Other,
}

fn angle(bytes: &[u8], at: usize) -> Angle {
    let before = || at.checked_sub(1).map(|before| bytes[before]);
    match bytes[at] {
        b'<' => Angle::ListOpen,
        b'>' if !matches!(before(), Some(b'-' | b'=')) => Angle::ListClose,
        b'(' | b'[' => Angle::GroupOpen,
        b')' | b']' => Angle::GroupClose,
        b'{' => Angle::BraceOpen,
        b'}' => Angle::BraceClose,
        b';' => Angle::Semicolon,
        b'"' | b'\'' | b'/' => Angle::Literal,
        b'r' | b'b' | b'c' if prefix_end(bytes, at).is_some() && !before().is_some_and(is_word) => {
            Angle::Literal
        }
        _ => Angle::Other,
    }
}

/// The end of the string or comment a script lexer starts at `at`, as `LiteralEnd`; a template or
/// a regex is not one (code highlighting spec, S4 deviation 16).
pub(crate) fn script_literal(bytes: &[u8], at: usize) -> Option<usize> {
    let end = match (bytes[at], bytes.get(at + 1)) {
        (b'"' | b'\'', _) => quoted(bytes, at + 1, bytes[at], false, true),
        (b'/', Some(b'/')) => return Some(bytes.len()),
        (b'/', Some(b'*')) => closer_end(bytes, at + 2, b"*/"),
        _ => return None,
    };
    Some(end.unwrap_or(bytes.len()))
}

/// The end of the first `closer` from `at`, if the line holds one.
fn closer_end(bytes: &[u8], at: usize, closer: &[u8]) -> Option<usize> {
    bytes[at..]
        .windows(closer.len())
        .position(|window| window == closer)
        .map(|len| at + len + closer.len())
}

/// Scans a comment that ends at `closer` and does not nest, from `at` as one `Comment` from
/// `token`: its end on the line, and what stays open there.
pub(crate) fn block_comment(
    sink: &mut Sink,
    bytes: &[u8],
    token: usize,
    at: usize,
    closer: &[u8],
) -> (usize, Open) {
    let close = closer_end(bytes, at, closer);
    sink.push(token..close.unwrap_or(bytes.len()), TokenClass::Comment);
    match close {
        Some(end) => (end, Open::Nothing),
        None => (bytes.len(), Open::BlockComment { depth: 1 }),
    }
}

/// The end of the character reference at the `&` at `at`, `&name;` or `&#…;`, if one is there.
pub(crate) fn entity_end(bytes: &[u8], at: usize) -> Option<usize> {
    let body = at + 1 + usize::from(bytes.get(at + 1) == Some(&b'#'));
    let len = bytes[body..]
        .iter()
        .take_while(|byte| byte.is_ascii_alphanumeric())
        .count();
    (len > 0 && bytes.get(body + len) == Some(&b';')).then_some(body + len + 1)
}

/// Runs `step` from `at` to the line end, or until it returns `None` because something stays
/// open. A step that does not advance panics: a stuck lexer would hang its background task.
pub(crate) fn drive(len: usize, mut at: usize, mut step: impl FnMut(usize) -> Option<usize>) {
    while at < len {
        let Some(next) = step(at) else { return };
        assert!(next > at, "a lexer step went from {at} to {next}");
        at = next;
    }
}

/// One line's tokens, pushed at the line's start offset.
pub(crate) struct Sink<'a> {
    pub(crate) start: ByteOffset,
    pub(crate) out: &'a mut Vec<(Range<ByteOffset>, TokenClass)>,
}

impl Sink<'_> {
    /// Pushes `range`, relative to the line, unless it is empty.
    pub(crate) fn push(&mut self, range: Range<usize>, class: TokenClass) {
        if !range.is_empty() {
            self.out
                .push((self.start + range.start..self.start + range.end, class));
        }
    }

    /// Pushes `range` as `push` does: its end.
    pub(crate) fn token(&mut self, range: Range<usize>, class: TokenClass) -> usize {
        let end = range.end;
        self.push(range, class);
        end
    }
}

#[cfg(test)]
mod tests;
