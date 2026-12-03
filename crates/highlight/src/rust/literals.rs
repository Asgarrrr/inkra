//! Rust comments, strings, char literals and lifetimes, scanned byte by byte: every byte they
//! stop on is ASCII, so every end is a char boundary.

use crate::TokenClass;
use crate::scan::literals::{Skip, prefix_end};
use crate::scan::{is_ident_start, quoted, word_end};
use crate::state::Open;

/// A comment, a string, a char literal or a lifetime, by where its scan starts.
pub(super) enum Literal {
    /// `//`, to the line end.
    LineComment,
    /// A block comment, its body from `body`.
    BlockComment { body: usize },
    /// A string, its body from `body`, raw with `raw_hashes`.
    Str { raw_hashes: Option<u8>, body: usize },
    /// A char literal or a lifetime, at the `'` at `quote`.
    Quote { quote: usize },
}

/// The literal a token starting at `at` opens, if any; the one dispatch of the lexer and of the
/// generic-list walk, so the two agree on every literal.
pub(super) fn start(bytes: &[u8], at: usize) -> Option<Literal> {
    let next = bytes.get(at + 1).copied();
    let literal = match bytes[at] {
        b'/' if next == Some(b'/') => Literal::LineComment,
        b'/' if next == Some(b'*') => Literal::BlockComment { body: at + 2 },
        b'"' => Literal::Str {
            raw_hashes: None,
            body: at + 1,
        },
        b'\'' => Literal::Quote { quote: at },
        _ => {
            let end = prefix_end(bytes, at)?;
            match (&bytes[at..end], bytes[end]) {
                (b"b" | b"c", b'"') => Literal::Str {
                    raw_hashes: None,
                    body: end + 1,
                },
                (b"b", b'\'') => Literal::Quote { quote: end },
                (b"r" | b"br" | b"cr", _) => {
                    let (body, hashes) = raw_open(bytes, end)?;
                    Literal::Str {
                        raw_hashes: Some(hashes),
                        body,
                    }
                }
                _ => return None,
            }
        }
    };
    Some(literal)
}

/// The end of the literal `start` finds at `at`, the line end when it stays open there: the
/// generic-list walk's `scan::LiteralSkip`. Rust has no template.
pub(super) fn skip(bytes: &[u8], at: usize) -> Option<Skip> {
    let end = match start(bytes, at)? {
        Literal::LineComment => bytes.len(),
        Literal::BlockComment { body } => block_comment(bytes, body, 1).0,
        Literal::Str { raw_hashes, body } => string(bytes, body, raw_hashes).0,
        Literal::Quote { quote: at } => quote(bytes, at).0,
    };
    Some(Skip::To(end))
}

/// Scans a block comment open at `depth` from `at`: the end of its closer, or the line end with
/// what stays open.
pub(super) fn block_comment(bytes: &[u8], mut at: usize, mut depth: u8) -> (usize, Open) {
    while let Some(&byte) = bytes.get(at) {
        match (byte, bytes.get(at + 1)) {
            (b'/', Some(b'*')) => {
                depth = depth.saturating_add(1);
                at += 2;
            }
            (b'*', Some(b'/')) => {
                depth -= 1;
                at += 2;
                if depth == 0 {
                    return (at, Open::Nothing);
                }
            }
            _ => at += 1,
        }
    }
    (bytes.len(), Open::BlockComment { depth })
}

/// Scans a string open from `at`, escaped when `raw_hashes` is `None`: the end of its closer, or
/// the line end with the string still open.
pub(super) fn string(bytes: &[u8], mut at: usize, raw_hashes: Option<u8>) -> (usize, Open) {
    let Some(hashes) = raw_hashes else {
        return quoted(bytes, at, b'"', false, true)
            .map_or((bytes.len(), Open::Str { raw_hashes }), |end| {
                (end, Open::Nothing)
            });
    };
    while let Some(&byte) = bytes.get(at) {
        let end = at + 1 + usize::from(hashes);
        if byte == b'"'
            && bytes
                .get(at + 1..end)
                .is_some_and(|tail| tail.iter().all(|&byte| byte == b'#'))
        {
            return (end, Open::Nothing);
        }
        at += 1;
    }
    (bytes.len(), Open::Str { raw_hashes })
}

/// After a raw prefix ending at `at`: the body's start and the hash count, saturating, when `#`s
/// and a `"` follow.
fn raw_open(bytes: &[u8], at: usize) -> Option<(usize, u8)> {
    let hashes = bytes[at..].iter().take_while(|&&byte| byte == b'#').count();
    (bytes.get(at + hashes) == Some(&b'"'))
        .then(|| (at + hashes + 1, u8::try_from(hashes).unwrap_or(u8::MAX)))
}

/// The char literal or lifetime at the `'` at `at`: its end and class. Neither spans lines, so
/// an unclosed char literal runs to the line end.
pub(super) fn quote(bytes: &[u8], at: usize) -> (usize, TokenClass) {
    let next = at + 1;
    let Some(&first) = bytes.get(next) else {
        return (bytes.len(), TokenClass::String);
    };
    let end = if first == b'\\' {
        escape_end(bytes, next)
    } else {
        char_end(bytes, next)
    };
    if bytes.get(end) == Some(&b'\'') {
        (end + 1, TokenClass::String)
    } else if is_ident_start(bytes[next]) {
        let name = if bytes[next..].starts_with(b"r#")
            && bytes.get(next + 2).copied().is_some_and(is_ident_start)
        {
            next + 2
        } else {
            next
        };
        (word_end(bytes, name), TokenClass::Type)
    } else {
        (bytes.len(), TokenClass::String)
    }
}

/// The end of the escape at the `\` at `at`: `\u{…}` to its `}` on the line, else one char.
fn escape_end(bytes: &[u8], at: usize) -> usize {
    let rest = at + 1;
    if bytes[rest..].starts_with(b"u{")
        && let Some(close) = bytes[rest..].iter().position(|&byte| byte == b'}')
    {
        rest + close + 1
    } else if rest < bytes.len() {
        char_end(bytes, rest)
    } else {
        rest
    }
}

/// The end of the char whose first byte is at `at`, a char boundary of UTF-8.
fn char_end(bytes: &[u8], at: usize) -> usize {
    let len = match bytes[at] {
        0..0x80 => 1,
        0xE0..0xF0 => 3,
        0xF0.. => 4,
        _ => 2,
    };
    at + len
}

#[cfg(test)]
mod tests;
