use std::ops::Range;

use inkra_text::ByteOffset;

use super::{lex, literals};
use crate::TokenClass::{
    self, Comment, Constant, Function, Keyword, Operator, Property, Punctuation, String, Type,
};
use crate::scan::Generics;
use crate::state::LineState;
use crate::{Language, highlight};

const KEYWORDS: [&str; 35] = [
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern",
    "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref",
    "return", "self", "static", "struct", "super", "trait", "type", "unsafe", "use", "where",
    "while",
];

pub(super) type Token = (usize, usize, TokenClass);

/// The tokens of `text`, each line at its offset in `text`.
pub(super) fn tokens(text: &str) -> Vec<Token> {
    let mut start = 0;
    let lines = text.split('\n').map(|line| {
        let at = start;
        start += line.len() + 1;
        (ByteOffset::new(at), line)
    });
    let mut out = Vec::new();
    highlight(Language::Rust, lines, &mut out);
    out.into_iter()
        .map(|(range, class)| (range.start.get(), range.end.get(), class))
        .collect()
}

pub(super) fn check(cases: &[(&str, &[Token])]) {
    for &(text, expected) in cases {
        assert_eq!(tokens(text), expected, "{text:?}");
    }
}

fn keywords(ranges: &[(usize, usize)]) -> Vec<(Range<ByteOffset>, TokenClass)> {
    ranges
        .iter()
        .map(|&(start, end)| {
            (
                ByteOffset::new(start)..ByteOffset::new(end),
                TokenClass::Keyword,
            )
        })
        .collect()
}

fn lexed(line: &str, start: usize) -> Vec<(Range<ByteOffset>, TokenClass)> {
    let mut out = Vec::new();
    lex(LineState::default(), line, ByteOffset::new(start), &mut out);
    out
}

#[test]
fn keywords_are_tokens_at_the_line_start_offset() {
    assert_eq!(lexed("pub mod x", 10), keywords(&[(10, 13), (14, 17)]));
}

#[test]
fn a_keyword_inside_a_longer_word_is_no_token() {
    check(&[(
        "fnord let_x 9let mut éfn fnö",
        &[(12, 16, Constant), (17, 20, Keyword)],
    )]);
}

#[test]
fn every_keyword_alone_is_one_token() {
    for keyword in KEYWORDS {
        assert_eq!(
            lexed(keyword, 0),
            keywords(&[(0, keyword.len())]),
            "{keyword}"
        );
    }
}

#[test]
fn constants_and_contextual_words_are_no_keywords() {
    check(&[(
        "Self true false union macro_rules",
        &[(0, 4, Type), (5, 9, Constant), (10, 15, Constant)],
    )]);
}

#[test]
fn highlight_places_each_line_at_its_own_offset() {
    let mut out = Vec::new();
    highlight(
        Language::Rust,
        [(ByteOffset::new(0), "let"), (ByteOffset::new(20), "  mut")].into_iter(),
        &mut out,
    );
    assert_eq!(out, keywords(&[(0, 3), (22, 25)]));
}

#[test]
fn highlight_appends_to_what_out_holds() {
    let mut out = keywords(&[(0, 1)]);
    highlight(
        Language::Rust,
        [(ByteOffset::new(5), "fn")].into_iter(),
        &mut out,
    );
    assert_eq!(out, keywords(&[(0, 1), (5, 7)]));
}

#[test]
fn a_keyword_wins_over_every_context() {
    check(&[
        ("x.await", &[(1, 2, Operator), (2, 7, Keyword)]),
        (
            "fn self()",
            &[
                (0, 2, Keyword),
                (3, 7, Keyword),
                (7, 8, Punctuation),
                (8, 9, Punctuation),
            ],
        ),
        (
            "struct if!",
            &[(0, 6, Keyword), (7, 9, Keyword), (9, 10, Operator)],
        ),
    ]);
}

#[test]
fn after_a_dot_a_call_is_a_function_and_else_a_property() {
    check(&[
        ("p.x", &[(1, 2, Operator), (2, 3, Property)]),
        (
            "v.len ()",
            &[
                (1, 2, Operator),
                (2, 5, Function),
                (6, 7, Punctuation),
                (7, 8, Punctuation),
            ],
        ),
        (
            "p.MAX p.X p.i32",
            &[
                (1, 2, Operator),
                (2, 5, Property),
                (7, 8, Operator),
                (8, 9, Property),
                (11, 12, Operator),
                (12, 15, Property),
            ],
        ),
        (
            "p.f!()",
            &[
                (1, 2, Operator),
                (2, 3, Property),
                (3, 4, Operator),
                (4, 5, Punctuation),
                (5, 6, Punctuation),
            ],
        ),
        (
            "p. /* c */ x",
            &[(1, 2, Operator), (3, 10, Comment), (11, 12, Property)],
        ),
        ("p.\nx", &[(1, 2, Operator), (3, 4, Property)]),
        ("a..x a...x", &[(1, 3, Operator), (6, 9, Operator)]),
    ]);
}

#[test]
fn a_name_before_a_bang_is_a_macro_with_its_bang() {
    check(&[
        (
            "println!(\"a\")",
            &[
                (0, 8, Function),
                (8, 9, Punctuation),
                (9, 12, String),
                (12, 13, Punctuation),
            ],
        ),
        ("Vec! MAX!", &[(0, 4, Function), (5, 9, Function)]),
        ("fn m!", &[(0, 2, Keyword), (3, 5, Function)]),
        ("struct Foo!", &[(0, 6, Keyword), (7, 11, Function)]),
        ("x != y x!=y", &[(2, 4, Operator), (8, 10, Operator)]),
    ]);
}

#[test]
fn after_fn_a_name_is_a_function() {
    check(&[
        ("fn main", &[(0, 2, Keyword), (3, 7, Function)]),
        (
            "fn Main fn MAX",
            &[
                (0, 2, Keyword),
                (3, 7, Function),
                (8, 10, Keyword),
                (11, 14, Function),
            ],
        ),
        (
            "fn /* c */ main",
            &[(0, 2, Keyword), (3, 10, Comment), (11, 15, Function)],
        ),
        ("fn\nmain", &[(0, 2, Keyword), (3, 7, Function)]),
        ("fn r#main", &[(0, 2, Keyword), (3, 9, Function)]),
    ]);
}

#[test]
fn after_a_type_keyword_a_name_is_a_type() {
    for keyword in ["struct", "enum", "trait", "type", "impl"] {
        let len = keyword.len();
        check(&[(
            &format!("{keyword} t"),
            &[(0, len, Keyword), (len + 1, len + 2, Type)],
        )]);
    }
    check(&[
        ("struct MAX", &[(0, 6, Keyword), (7, 10, Type)]),
        (
            "struct f()",
            &[
                (0, 6, Keyword),
                (7, 8, Type),
                (8, 9, Punctuation),
                (9, 10, Punctuation),
            ],
        ),
    ]);
}

#[test]
fn booleans_and_all_caps_names_are_constants() {
    check(&[
        ("true false", &[(0, 4, Constant), (5, 10, Constant)]),
        (
            "MAX AB A1_B MAX()",
            &[
                (0, 3, Constant),
                (4, 6, Constant),
                (7, 11, Constant),
                (12, 15, Constant),
                (15, 16, Punctuation),
                (16, 17, Punctuation),
            ],
        ),
        ("N Ab _A", &[(0, 1, Type), (2, 4, Type)]),
    ]);
}

#[test]
fn a_capitalised_name_is_a_type() {
    check(&[(
        "Self T Some(x)",
        &[
            (0, 4, Type),
            (5, 6, Type),
            (7, 11, Type),
            (11, 12, Punctuation),
            (13, 14, Punctuation),
        ],
    )]);
}

#[test]
fn every_builtin_type_alone_is_a_type() {
    for name in [
        "bool", "char", "str", "u8", "u16", "u32", "u64", "u128", "usize", "i8", "i16", "i32",
        "i64", "i128", "isize", "f32", "f64",
    ] {
        check(&[(name, &[(0, name.len(), Type)])]);
    }
    check(&[(
        "u8(x)",
        &[(0, 2, Type), (2, 3, Punctuation), (4, 5, Punctuation)],
    )]);
}

#[test]
fn a_name_before_a_paren_on_its_line_is_a_function() {
    check(&[
        (
            "foo(x)",
            &[(0, 3, Function), (3, 4, Punctuation), (5, 6, Punctuation)],
        ),
        (
            "foo (x)",
            &[(0, 3, Function), (4, 5, Punctuation), (6, 7, Punctuation)],
        ),
        (
            "foo bar\n(x)",
            &[(8, 9, Punctuation), (10, 11, Punctuation)],
        ),
    ]);
}

#[test]
fn a_name_before_a_turbofish_and_a_paren_is_a_function() {
    let p = Punctuation;
    check(&[
        (
            "size_of::<T>()",
            &[
                (0, 7, Function),
                (7, 9, p),
                (9, 10, p),
                (10, 11, Type),
                (11, 12, p),
                (12, 13, p),
                (13, 14, p),
            ],
        ),
        (
            "x.collect::<Vec<_>>()",
            &[
                (1, 2, Operator),
                (2, 9, Function),
                (9, 11, p),
                (11, 12, p),
                (12, 15, Type),
                (15, 16, p),
                (16, 17, Type),
                (17, 18, p),
                (18, 19, p),
                (19, 20, p),
                (20, 21, p),
            ],
        ),
        (
            "f::<fn() -> u8> ()",
            &[
                (0, 1, Function),
                (1, 3, p),
                (3, 4, p),
                (4, 6, Keyword),
                (6, 7, p),
                (7, 8, p),
                (9, 11, Operator),
                (12, 14, Type),
                (14, 15, p),
                (16, 17, p),
                (17, 18, p),
            ],
        ),
        ("f::<T>", &[(1, 3, p), (3, 4, p), (4, 5, Type), (5, 6, p)]),
        ("f::<T (", &[(1, 3, p), (3, 4, p), (4, 5, Type), (6, 7, p)]),
        (
            "f :: <T>()",
            &[
                (0, 1, Function),
                (2, 4, p),
                (5, 6, p),
                (6, 7, Type),
                (7, 8, p),
                (8, 9, p),
                (9, 10, p),
            ],
        ),
    ]);
}

#[test]
fn a_raw_prefix_without_a_name_is_no_token() {
    check(&[(
        "r#( fn r# struct r# x.r#",
        &[
            (2, 3, Punctuation),
            (4, 6, Keyword),
            (10, 16, Keyword),
            (21, 22, Operator),
        ],
    )]);
}

#[test]
fn every_other_token_resets_the_look_behind() {
    check(&[
        ("fn \"s\" x", &[(0, 2, Keyword), (3, 6, String)]),
        ("fn 'a x", &[(0, 2, Keyword), (3, 5, Type)]),
        ("fn 1 x", &[(0, 2, Keyword), (3, 4, Constant)]),
        ("fn < x", &[(0, 2, Keyword), (3, 4, Operator)]),
        ("fn y x", &[(0, 2, Keyword), (3, 4, Function)]),
        ("fn const x", &[(0, 2, Keyword), (3, 8, Keyword)]),
        ("fn r#fn x", &[(0, 2, Keyword), (3, 7, Function)]),
        (". \"s\" x", &[(0, 1, Operator), (2, 5, String)]),
    ]);
}

#[test]
fn a_name_before_a_turbofish_holding_brackets_is_a_function() {
    for (text, name) in [
        ("let v = cast::<[u8; 4]>(x);", "cast"),
        ("x.into::<(A, [B; 2])>()", "into"),
        ("f::<fn(A) -> [B; 2]>()", "f"),
        ("f::<[[u8; 2]; 3]>()", "f"),
    ] {
        let at = text.find(name).unwrap();
        assert!(
            tokens(text).contains(&(at, at + name.len(), Function)),
            "{text:?}"
        );
    }
    // A `{` on the list's level drops it, in the lexer's stack too, so `f` is no call.
    assert_eq!(tokens("f::<{ N }>()")[0], (1, 3, Punctuation));
    for text in ["cast::<[u8; 4>(x)", "cast::<[u8;"] {
        assert!(!tokens(text).contains(&(0, 4, Function)), "{text:?}");
    }
}

#[test]
fn a_literal_or_a_comment_in_a_turbofish_hides_its_bytes_from_it() {
    for text in [
        "f::<'('>()",
        "f::<A /* ( */>()",
        "f::<'>'>()",
        "f::<';'>()",
        "f::<b'('>()",
        "f::<\";\">()",
        "f::<r#\">\"#>()",
        "f::<r\"\\\">()",
    ] {
        assert_eq!(tokens(text)[0], (0, 1, Function), "{text:?}");
    }
    // A literal left open, or a line comment, closes no list on its line; the `r` of `xr` is no
    // prefix, so its `"` opens an escaped string.
    for text in ["f::<'(>()", "f::<\">()", "f::<A // >()", "f::<xr\"\\\">()"] {
        assert_ne!(tokens(text)[0], (0, 1, Function), "{text:?}");
    }
}

/// The generic-list walk of a Rust line, which skips its literals.
fn walk(line: &str) -> Generics<'_> {
    Generics::with_literals(line.as_bytes(), literals::end)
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
        let end = end.map(str::len);
        assert_eq!(walk(line).end(0), end, "{line:?}");
        let long = format!("<{}{}", " ".repeat(80), &line[1..]);
        let generics = walk(&long);
        assert_eq!(generics.end(0), end.map(|end| end + 80), "{long:?}");
        assert!(generics.paired(), "{long:?}");
    }
}

#[test]
fn a_line_comment_or_a_literal_left_open_answers_without_pairing() {
    let pad = " ".repeat(80);
    for line in [
        format!("<a // {pad}> b"),
        format!("<\"{pad}> b"),
        format!("<a /* {pad}> b"),
    ] {
        let generics = walk(&line);
        assert_eq!(generics.end(0), None, "{line:?}");
        assert!(!generics.paired(), "{line:?}");
    }
}

#[test]
fn a_long_turbofish_after_a_string_closed_from_the_line_above_is_a_call() {
    // The second line's `"` closes a string; read as an opener, it would hide the list.
    let text = format!("\"a\nb\" + f::<A{}>()", " ".repeat(80));
    let f = text.find('f').unwrap();
    assert!(tokens(&text).contains(&(f, f + 1, Function)), "{text:?}");
}

#[test]
fn a_turbofish_closes_at_any_distance_on_its_line() {
    let line = format!("f::<{}>()", "A".repeat(4096));
    assert_eq!(
        lexed(&line, 0)[0],
        (ByteOffset::new(0)..ByteOffset::new(1), Function)
    );
}
