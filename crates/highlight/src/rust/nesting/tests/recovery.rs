//! Recovering closers (highlight segments spec, D7).

use inkra_text::ByteOffset;
use proptest::prelude::*;

use super::state_after;
use crate::TokenClass::{Attribute, Function, Keyword, Punctuation};
use crate::rust::tests::check;
use crate::rust::{Tokens, literals};
use crate::scan::{Generics, Sink, drive};
use crate::state::{LineState, Nest, Open, Prev};

const FIXTURE: &str = include_str!("../../../../benches/fixtures/rust-5000.txt");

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

#[test]
fn a_brace_closes_an_attribute_open_above_its_own_brace() {
    let (a, p) = (Attribute, Punctuation);
    check(&[(
        "{ #[a( }\nfn",
        &[
            (0, 1, p),
            (2, 4, a),
            (4, 5, a),
            (5, 6, a),
            (7, 8, p),
            (9, 11, Keyword),
        ],
    )]);
}

/// The openers that push an entry `closer` does not match.
fn others(closer: char) -> &'static [&'static str] {
    match closer {
        ')' => &["[", "{", "#["],
        ']' => &["(", "{"],
        _ => &["(", "[", "#["],
    }
}

/// A closer and an opener it matches.
fn pair() -> impl Strategy<Value = (char, &'static str)> {
    prop::sample::select(&[(')', "("), (']', "["), (']', "#["), ('}', "{")][..])
}

fn openers(from: &'static [&'static str]) -> impl Strategy<Value = String> {
    prop::collection::vec(prop::sample::select(from), 0..6).prop_map(|run| run.concat())
}

proptest! {
    #[test]
    fn a_closer_pops_down_through_the_innermost_entry_it_matches(
        outer in openers(&["(", "[", "{", "#["]),
        (closer, inner) in pair().prop_flat_map(|(closer, opener)| {
            (Just(closer), openers(others(closer)).prop_map(move |run| opener.to_owned() + &run))
        }),
    ) {
        let line = format!("{outer}{inner}{closer}");
        prop_assert_eq!(state_after(&line), state_after(&outer), "{:?}", line);
    }
}

/// The state a closer leaves when it pops only an entry it matches on top.
fn without_recovery(mut state: LineState, closer: u8) -> LineState {
    while state.top() == Some(Nest::Generic) {
        state.pop();
    }
    let pops = match (closer, state.top()) {
        (_, None)
        | (b')', Some(Nest::Paren))
        | (b']', Some(Nest::Bracket))
        | (b'}', Some(Nest::Brace)) => true,
        (b']', Some(Nest::Attribute)) => {
            state.attribute = None;
            true
        }
        _ => false,
    };
    if pops {
        state.pop();
    }
    state.prev = Prev::Other;
    state
}

/// Lexes `text` step by step as `lex` does: each closer's line, and the state it leaves with
/// recovery and without it.
fn closers(text: &str) -> Vec<(usize, LineState, LineState)> {
    let mut seen = Vec::new();
    let mut state = LineState::default();
    for (number, line) in text.split('\n').enumerate() {
        let mut out = Vec::new();
        let mut tokens = Tokens {
            line,
            sink: Sink {
                start: ByteOffset::new(0),
                out: &mut out,
            },
            state,
            generics: Generics::with_literals(line.as_bytes(), literals::end),
        };
        let (at, mut open) = tokens.literal(state.open, 0, 0);
        drive(line.len(), at, |at| {
            (open == Open::Nothing).then(|| {
                let before = tokens.state;
                let next;
                (next, open) = tokens.step(at);
                let byte = line.as_bytes()[at];
                if matches!(byte, b')' | b']' | b'}') {
                    seen.push((number, tokens.state, without_recovery(before, byte)));
                }
                next
            })
        });
        state = LineState {
            open,
            ..tokens.state
        };
    }
    seen
}

#[test]
fn recovery_changes_no_state_on_the_unedited_fixture() {
    let seen = closers(FIXTURE);
    let differ: Vec<_> = seen
        .iter()
        .filter(|(_, with, without)| with != without)
        .collect();
    assert!(seen.len() > 1000, "{} closers", seen.len());
    assert_eq!(differ, Vec::<&(usize, LineState, LineState)>::new());
}

#[test]
fn recovery_shows_where_a_closer_meets_a_mismatched_top() {
    let seen = closers("let a = (b, [c);");
    assert!(seen.iter().any(|(_, with, without)| with != without));
}
