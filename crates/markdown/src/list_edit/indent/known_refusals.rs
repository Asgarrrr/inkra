//! P0b for `⇥` and `⇧⇥` at a caret: a key that builds a candidate commits it, but where P0a
//! rejects the candidate or a known limit names the refusal (list editing spec, Tests: P0b).

use proptest::prelude::*;

use super::properties::{caret, indents, outdents};
use super::{indent_items, outdent_items};
use crate::list_edit::check::judging;
use crate::list_edit::notes;
use crate::list_edit::oracle::{Key, known_limit};
use crate::{ItemEdit, ListEdit, parse};

/// Whether P0a fails a candidate `key` makes at `at`.
fn rejects(key: Key, text: &str, at: usize, edit: &ListEdit) -> bool {
    let means = if key == Key::Tab {
        indents(text, at, edit)
    } else {
        outdents(text, at, edit)
    };
    matches!(means, Err(TestCaseError::Fail(_)))
}

/// P0b: a key that builds a candidate commits it with one parse, but where P0a rejects the
/// candidate or a known limit names the refusal.
fn commits(key: Key, text: &str, at: usize) -> Result<(), TestCaseError> {
    let command = if key == Key::Tab {
        indent_items
    } else {
        outdent_items
    };
    let (edit, judged) = judging(|| command(text, &parse(text), caret(at)));
    match edit {
        Some(ItemEdit::Edit(_)) => {
            prop_assert_eq!(judged.len(), 1, "{:?} at {}", text, at);
        }
        Some(ItemEdit::Nothing) if !judged.is_empty() => {
            prop_assert!(
                judged.iter().all(|edit| rejects(key, text, at, edit))
                    || known_limit(text, at, key).is_some(),
                "{:?} at {} refused",
                text,
                at
            );
        }
        Some(ItemEdit::Nothing) | None => {}
    }
    Ok(())
}

/// P0b asks about the moved item's marker line, not the caret's: on a held line, `⇥` moves the
/// empty item that holds it under a paragraph (the 2026-12-06 review's seeds).
#[test]
fn a_refusal_on_a_held_line_is_known_by_its_items_marker_line() {
    for (text, at) in [
        (
            "1. a\n1. \n   9. a\n   ```\n   x\n   ```\n   > q\n   >\n   > r",
            36,
        ),
        ("- \n  1) a\n  a\n  1) \n     9. a\n     >q\n     >r", 30),
    ] {
        assert_eq!(
            indent_items(text, &parse(text), caret(at)),
            Some(ItemEdit::Nothing)
        );
        commits(Key::Tab, text, at).unwrap();
    }
}

/// A refusal whose candidate P0a rejects is right with no known limit named (the 2026-12-06
/// re-review's seeds, which no limit's predicate reads, and the round-3 soak's, where the caret's
/// own line turns to code).
#[test]
fn a_refusal_whose_candidate_p0a_rejects_needs_no_limit() {
    for (text, at) in [
        (
            "9. [x] \n   1. [ ] b c\n   10. \n\t   b c\n   99. [x] a\n\t   b c",
            19,
        ),
        ("- a\n  - a\n  a\n  - \n    a\n  9. a", 4),
        ("- a\n  - a\n  a\n  * \n  9. a", 4),
        ("* a\n* \n| a |\n| - |", 4),
        ("1. a\n1. \n   - \n\n     a\n   a\n- > q\n  >\n  > r", 5),
        (
            "- > q\n  >\n  > r\n  - > q\n    >\n    > r\n    - a\n    * \n| a |\n| - |",
            38,
        ),
        ("1. a\n1. \n   - \n    x\n- a", 15),
        ("* <div>\n* \n  - ```\n    x\n    ```\n\n  - a", 33),
        ("- a\n  1) > q\n     >\n     > r\n  123) a\n\n      x", 13),
    ] {
        commits(Key::Tab, text, at).unwrap();
        commits(Key::ShiftTab, text, at).unwrap();
    }
}

/// A soak's unnamed refusal, already on the lane's base: `⇧⇥` would join the two indented code
/// blocks, P0a accepts the candidate, and no known limit names it. The next lane names it.
#[test]
fn unnamed_refusal_shift_tab_joins_indented_code() {
    shift_tab_refuses_unnamed("-     x\n  123) [ ] a\n\n           x\n      x", 8);
}

/// Already refused on the lane's base: the item `- b` outdents and adopts `09. a` past its quote.
#[test]
fn unnamed_refusal_shift_tab_adopts_a_list_below_an_item_in_quotes() {
    shift_tab_refuses_unnamed(
        " > > * a\n>\t>  \t- b\n>  >      09. a\n   > \t - \n  01. a",
        18,
    );
}

/// The same class, met since the fallback item `- ` adopts the list below it by the item's rule.
#[test]
fn unnamed_refusal_shift_tab_adopts_a_list_below_a_fallback_in_quotes() {
    shift_tab_refuses_unnamed(
        " > > * a\n>\t>  \t- \n>  >      09. a\n   > \t - \n  01. a",
        9,
    );
}

fn shift_tab_refuses_unnamed(text: &str, at: usize) {
    let (edit, judged) = judging(|| outdent_items(text, &parse(text), caret(at)));
    assert!(matches!(edit, Some(ItemEdit::Nothing)));
    assert!(judged.iter().any(|edit| outdents(text, at, edit).is_ok()));
    assert_eq!(known_limit(text, at, Key::ShiftTab), None);
}

proptest! {
    #![proptest_config(ProptestConfig {
        max_global_rejects: 4096,
        max_local_rejects: 4096,
        ..ProptestConfig::with_cases(2000)
    })]

    #[test]
    fn tab_and_shift_tab_refuse_only_on_a_known_limit(
        (text, at) in prop_oneof![notes::fallback_case(), notes::fallback_case_with_code()]
    ) {
        commits(Key::Tab, &text, at)?;
        commits(Key::ShiftTab, &text, at)?;
    }
}
