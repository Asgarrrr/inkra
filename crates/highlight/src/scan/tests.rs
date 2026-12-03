use super::Generics;

#[test]
fn a_list_the_look_ahead_decides_pairs_no_line() {
    for line in ["<T>(x: T) => x", "f<A, B<C>>(x)", "a < b; c > d", "a < b"] {
        let generics = Generics::new(line.as_bytes());
        generics.end(line.find('<').unwrap());
        assert!(generics.ends.get().is_none(), "{line:?}");
    }
}

#[test]
fn a_bracket_nested_in_a_list_hides_its_bytes_from_it() {
    // The list at the first `<`, and its end.
    let cases: [(&str, Option<&str>); 13] = [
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
        // A closer whose bracket opened before the `<` passes, as it always has.
        ("<a) > b", Some("<a) >")),
        ("<a] > b", Some("<a] >")),
    ];
    for (line, end) in cases {
        let end = end.map(str::len);
        assert_eq!(Generics::new(line.as_bytes()).end(0), end, "{line:?}");
        // Past the look-ahead, the line's pairing answers.
        let long = format!("<{}{}", " ".repeat(80), &line[1..]);
        let generics = Generics::new(long.as_bytes());
        assert_eq!(generics.end(0), end.map(|end| end + 80), "{long:?}");
        assert!(generics.ends.get().is_some());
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
