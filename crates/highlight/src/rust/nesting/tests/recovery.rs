//! Recovering closers (highlight segments spec, D7).

use crate::TokenClass::{Attribute, Function, Keyword, Punctuation};
use crate::rust::tests::check;

#[test]
fn a_bracket_closes_an_attribute_left_with_an_open_paren() {
    let (a, p) = (Attribute, Punctuation);
    check(&[(
        "#[derive(Debug]\nfn f() {}",
        &[
            (0, 2, a),
            (2, 8, a),
            (8, 9, a),
            (9, 14, a),
            (14, 15, a),
            (16, 18, Keyword),
            (19, 20, Function),
            (20, 21, p),
            (21, 22, p),
            (23, 24, p),
            (24, 25, p),
        ],
    )]);
}
