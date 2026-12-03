use proptest::prelude::*;

use super::{Generics, script_literal};
use crate::fixtures::tokens;
use crate::{Language, TokenClass};

#[test]
fn a_list_the_look_ahead_decides_pairs_no_line() {
    for line in ["<T>(x: T) => x", "f<A, B<C>>(x)", "a < b; c > d", "a < b"] {
        let generics = Generics::new(line.as_bytes());
        generics.end(line.find('<').unwrap());
        assert!(generics.ends.get().is_none(), "{line:?}");
    }
}

/// Asserts the end of the list at `line`'s first byte, a `<`, near it and past the look-ahead.
#[track_caller]
fn assert_end(line: &str, end: Option<&str>) {
    let end = end.map(str::len);
    assert_eq!(Generics::new(line.as_bytes()).end(0), end, "{line:?}");
    let long = format!("<{}{}", " ".repeat(80), &line[1..]);
    let generics = Generics::new(long.as_bytes());
    assert_eq!(generics.end(0), end.map(|end| end + 80), "{long:?}");
    assert!(generics.ends.get().is_some());
}

#[test]
fn a_group_nested_in_a_list_hides_its_bytes_from_it() {
    for (line, end) in [
        ("<[[u8; { N }]; 2]>()", Some("<[[u8; { N }]; 2]>")),
        ("<[u8; 4]>(x)", Some("<[u8; 4]>")),
        ("<[u8; N >> 1]>(x)", Some("<[u8; N >> 1]>")),
        ("<(A, [B; 2])>()", Some("<(A, [B; 2])>")),
        ("<A<[B; 2]>>()", Some("<A<[B; 2]>>")),
        ("<[{ a: T }]>(x)", Some("<[{ a: T }]>")),
        ("<(a > b)>; c > d", Some("<(a > b)>")),
        ("<b[0]; c > d", None),
        ("<{ N }>()", None),
        ("<A; B>", None),
        ("<a } > b", None),
        // A closer whose group opened before the `<` passes, as it always has.
        ("<a) > b", Some("<a) >")),
        ("<a] > b", Some("<a] >")),
    ] {
        assert_end(line, end);
    }
}

#[test]
fn a_literal_in_a_list_hides_its_bytes_from_it() {
    for (line, end) in [
        ("<\"(\", T>(x)", Some("<\"(\", T>")),
        ("<'>' > b", Some("<'>' >")),
        ("<\"\\\";\" > b", Some("<\"\\\";\" >")),
        ("<a /* ; */ > b", Some("<a /* ; */ >")),
        ("<\";\" ; b > c", None),
        // A line comment, or a literal left open, closes no list on its line.
        ("<a // > b", None),
        ("<\"> b", None),
        ("<a /* > b", None),
    ] {
        assert_end(line, end);
    }
}

#[test]
fn the_line_pairing_finds_each_list_in_its_order() {
    // Three lists close, in an order unlike their opens', past the look-ahead.
    let line = format!("f<A<B>, C<D>{}>(x)", " ".repeat(80));
    let generics = Generics::new(line.as_bytes());
    assert_eq!(generics.end(1), Some(line.len() - 3));
    assert_eq!(generics.end(3), Some(6));
    assert_eq!(generics.end(9), Some(12));
    assert!(generics.ends.get().is_some());
}

/// Pieces of TypeScript lines around their strings and comments. No backtick: a template's text
/// resumes after its `${…}` at any byte, and a template is no `Literal` (S4 deviation 16).
const SCRIPT: &[&str] = &[
    "\"", "'", "\\", "\\\"", "\\'", "/", "//", "/*", "*/", "*", "<", ">", "(", ")", "[", "]", "{",
    "}", ";", ",", "=", ":", " ", "x", "T", "f", "b", "é", "#!", "${",
];

proptest! {
    #[test]
    fn a_script_string_or_comment_ends_where_the_lexer_ends_it(
        fragments in prop::collection::vec(prop::sample::select(SCRIPT), 0..24),
    ) {
        let line = fragments.concat();
        let bytes = line.as_bytes();
        for (start, end, class) in tokens(Language::TypeScript, &line) {
            if matches!(
                (class, bytes[start]),
                (TokenClass::String, b'"' | b'\'') | (TokenClass::Comment, b'/')
            ) {
                prop_assert_eq!(script_literal(bytes, start), Some(end), "{:?} at {}", line, start);
            }
        }
    }
}
