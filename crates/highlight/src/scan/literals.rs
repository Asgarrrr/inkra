//! Where the literals and comments the generic-list walk skips end, and where a block comment's
//! closer is.

use super::quoted;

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

/// What a lexer's literal function finds at a byte, for the generic-list walk.
#[derive(Debug, PartialEq)]
pub(crate) enum Skip {
    /// A string or a comment, to its end on the line, the line end when it stays open there.
    To(usize),
    /// A template's backtick, which starts or ends a span the walk reads as before HL-B2.
    Template,
}

/// What a script lexer starts at `at`, as `LiteralSkip`; a regex is no literal here (code
/// highlighting spec, S4 deviation 16).
pub(crate) fn script_literal(bytes: &[u8], at: usize) -> Option<Skip> {
    let end = match (bytes[at], bytes.get(at + 1)) {
        (b'`', _) => return Some(Skip::Template),
        (b'"' | b'\'', _) => quoted(bytes, at + 1, bytes[at], false, true),
        (b'/', Some(b'/')) => return Some(Skip::To(bytes.len())),
        (b'/', Some(b'*')) => closer_end(bytes, at + 2, b"*/"),
        _ => return None,
    };
    Some(Skip::To(end.unwrap_or(bytes.len())))
}

/// The end of the first `closer` from `at`, if the line holds one.
pub(super) fn closer_end(bytes: &[u8], at: usize, closer: &[u8]) -> Option<usize> {
    bytes[at..]
        .windows(closer.len())
        .position(|window| window == closer)
        .map(|len| at + len + closer.len())
}
