use super::Generics;

/// A literal function that finds none, so the walk sees groups and no literal.
fn no_literal(_: &[u8], _: usize) -> Option<usize> {
    None
}

fn sighted(bytes: &[u8]) -> Generics<'_> {
    Generics::with_literals(bytes, no_literal)
}

/// A script line's walk, which sees no literal and so no group.
fn blind(bytes: &[u8]) -> Generics<'_> {
    Generics::new(bytes)
}

#[test]
fn a_list_the_look_ahead_decides_pairs_no_line() {
    for line in ["<T>(x: T) => x", "f<A, B<C>>(x)", "a < b; c > d", "a < b"] {
        let generics = Generics::new(line.as_bytes());
        generics.end(line.find('<').unwrap());
        assert!(generics.ends.get().is_none(), "{line:?}");
    }
}

/// Asserts the end `walk` gives the list at `line`'s first byte, a `<`, near it and past the
/// look-ahead.
#[track_caller]
fn assert_end(walk: fn(&[u8]) -> Generics<'_>, line: &str, end: Option<&str>) {
    let end = end.map(str::len);
    assert_eq!(walk(line.as_bytes()).end(0), end, "{line:?}");
    let long = format!("<{}{}", " ".repeat(80), &line[1..]);
    let generics = walk(long.as_bytes());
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
        // A closer drops the lists above its group, as each lexer's closer does.
        ("<a) > b", None),
        ("<a] > b", None),
    ] {
        assert_end(sighted, line, end);
    }
}

#[test]
fn a_walk_blind_to_literals_sees_no_group() {
    for (line, end) in [
        ("<\"(\", T>(x)", Some("<\"(\", T>")),
        ("<[u8; 4]>(x)", None),
        ("<(a > b)>; c > d", Some("<(a >")),
    ] {
        assert_end(blind, line, end);
    }
}

thread_local! {
    static CALLS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// A literal function that ends every literal where it starts, and fails a walk that loops.
#[expect(clippy::unnecessary_wraps, reason = "a `LiteralEnd`")]
fn stuck(_: &[u8], at: usize) -> Option<usize> {
    let calls = CALLS.with(|calls| calls.replace(calls.get() + 1));
    assert!(calls < 1000, "the walk does not advance");
    Some(at)
}

#[test]
fn the_walk_advances_past_a_literal_whatever_its_end() {
    let long = format!("<{}'a'> b", " ".repeat(80));
    for (line, end) in [("<'a'> b", 5), (&*long, 85)] {
        CALLS.with(|calls| calls.set(0));
        let generics = Generics::with_literals(line.as_bytes(), stuck);
        assert_eq!(generics.end(0), Some(end), "{line:?}");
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

/// The pairing starts at the first list it answers, so it cannot answer an earlier one.
#[test]
#[should_panic(expected = "a list before the line's pairing")]
fn a_list_asked_before_the_pairing_starts_fails_loudly() {
    let spaces = " ".repeat(80);
    let line = format!("f<A{spaces}>(x) + g<B{spaces}>(y)");
    let generics = Generics::new(line.as_bytes());
    assert_eq!(generics.end(line.rfind('<').unwrap()), Some(line.len() - 3));
    generics.end(1);
}
