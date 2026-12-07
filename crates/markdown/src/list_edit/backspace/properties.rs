//! Properties of `⌫` at a marker line's text start over generated notes, checked against the
//! pulldown-cmark oracle, and `↩` then `⌫` (list editing spec, Tests: P0a, P1).

use inkra_text::ByteOffset;
use proptest::prelude::*;

use super::remove_markup;
use crate::list_edit::check::{Candidate, Plan, Removed, first_holding, judging};
use crate::list_edit::oracle::{
    Key, Read, Removes, caret_text, containers, holders_kept, kinds_kept, known_limit, meant_held,
    oracle, previous_sibling, quotes_kept, relaxed, removed, subtree, text_kind_kept,
};
use crate::list_edit::{Doc, continue_list, hunk, notes};
use crate::spans::{line_end, line_start};
use crate::testing::{apply, edited, landing};
use crate::{ListEdit, parse};

/// The text start of the line holding `at`, where `⌫` acts: past its markers, or a fallback
/// item's.
fn text_start(text: &str, at: usize) -> usize {
    let markdown = parse(text);
    let line = Doc {
        text,
        markdown: &markdown,
    }
    .line_at(at);
    if line.item().is_some() {
        return line.text_start();
    }
    line.empty_fallback().map_or(at, |empty| empty.text_start)
}

/// The items `⌫` at `at` means: the removed item gone, its descendants up one level when it has no
/// previous sibling (D5). `None` when no item opens on the caret's line.
fn meant(text: &str, at: usize) -> Option<Vec<Read>> {
    let (items, _) = oracle(text);
    let item = match removed(text, &items, at) {
        Removes::NoItem => return None,
        Removes::Markup => return Some(items),
        Removes::Item(item) => item,
    };
    let mut want = items.clone();
    if previous_sibling(&items, item).is_none() {
        for read in &mut want[item + 1..subtree(&items, item).end] {
            read.depth -= 1;
        }
    }
    want.remove(item);
    Some(want)
}

/// The caret's text, where the edit keeps it, keeps its quotes and goes to the removed item's heir:
/// its previous sibling, else its parent, read as a kept line's holders are (D5). With no item
/// removed it keeps its holders.
fn text_held(
    text: &str,
    at: usize,
    edit: &ListEdit,
    (new, want): (&str, &[Read]),
) -> Result<(), TestCaseError> {
    let Some(last) = caret_text(text, at, edit) else {
        return Ok(());
    };
    let (items, _) = oracle(text);
    let line = line_start(text, at);
    let held = containers(text, line);
    let meant = match removed(text, &items, at) {
        Removes::Item(_) => (held.0, meant_held(text, edit, new, want, line)),
        Removes::Markup => held,
        Removes::NoItem => return Ok(()),
    };
    let to = line_start(new, landing(edit, last));
    prop_assert_eq!(
        containers(new, to),
        meant,
        "the caret's text of {:?} at {} gave {:?}",
        text,
        at,
        new
    );
    Ok(())
}

/// P0a: `edit.parsed` is the parse of the result, every kept line and the caret's text keep their
/// leaf kind, their quotes and their meant holder, and the items read as `⌫` means them (D10, R1
/// and R2).
fn committed(text: &str, at: usize, edit: &ListEdit) -> Result<(), TestCaseError> {
    let (new, _) = edited(text, edit);
    prop_assert!(
        edit.parsed == parse(&new),
        "{:?} at {} gave {:?}: a stale parse",
        text,
        at,
        new
    );
    kinds_kept(text, at, edit, &new).map_err(TestCaseError::fail)?;
    text_kind_kept(text, at, edit, &new).map_err(TestCaseError::fail)?;
    let Some(want) = meant(text, at) else {
        return Err(TestCaseError::fail(format!(
            "{text:?} at {at} meant nothing and gave {new:?}"
        )));
    };
    let new = apply(text, &edit.hunks);
    text_held(text, at, edit, (&new, &want))?;
    relaxed(text, edit, &new, &want, line_start(text, at)).map_err(TestCaseError::fail)?;
    quotes_kept(text, edit, &new).map_err(TestCaseError::fail)?;
    holders_kept(text, at, edit, &new, &want).map_err(TestCaseError::fail)
}

/// P0b: `⌫` that judges a candidate commits one, but where P0a rejects every candidate it judged
/// or a known limit names the refusal; P0a judges the edit it commits.
fn commits(text: &str, at: usize) -> Result<(), TestCaseError> {
    let (edit, judged) = judging(|| backspace_at(text, at));
    if let Some(edit) = &edit {
        return committed(text, at, edit);
    }
    if !judged.is_empty() {
        let rejects =
            |edit: &ListEdit| matches!(committed(text, at, edit), Err(TestCaseError::Fail(_)));
        prop_assert!(
            judged.iter().all(rejects) || known_limit(text, at, Key::Backspace).is_some(),
            "{:?} at {} refused",
            text,
            at
        );
    }
    Ok(())
}

/// One round of P1 at `end`: `↩`, then `⌫` on the new item, which P0a judges; the text they give,
/// the caret, and the end of the line above the new item, past the blank lines `↩` put it after.
fn round(text: &str, end: usize) -> Result<Option<(String, usize, usize)>, TestCaseError> {
    let Some(enter) = continue_list(text, &parse(text), ByteOffset::new(end)) else {
        return Ok(None);
    };
    let (entered, landed) = edited(text, &enter);
    let Some(back) = backspace_at(&entered, landed) else {
        return Err(TestCaseError::fail(format!(
            "{text:?} at {end} gave {entered:?}, where `⌫` refused"
        )));
    };
    committed(&entered, landed, &back)?;
    let (back, caret) = edited(&entered, &back);
    let passed = entered[end..line_start(&entered, landed)]
        .matches('\n')
        .count()
        - 1;
    let above = (0..passed).fold(end, |at, _| line_end(text, at + 1));
    Ok(Some((back, caret, above)))
}

/// P1: at a marker line's end past text, where `↩` commits rule 6, `⌫` on the new item commits,
/// the text comes back up to each line's lead, the caret is exact, and a second round trip gives
/// the text back byte for byte.
fn round_trip(text: &str, at: usize) -> Result<(), TestCaseError> {
    let end = line_end(text, at);
    let markdown = parse(text);
    let line = Doc {
        text,
        markdown: &markdown,
    }
    .line_at(end);
    if line.item().is_none() || line.is_blank_past(line.text_start()) {
        return Ok(());
    }
    let first = round(text, end)?;
    prop_assume!(first.is_some(), "`↩` commits no rule 6 there");
    let Some((once, caret, above)) = first else {
        unreachable!("assumed")
    };
    let past_lead = |line: &str| line.trim_start_matches([' ', '\t', '>']).to_owned();
    let texts = |text: &str| text.split('\n').map(past_lead).collect::<Vec<_>>();
    prop_assert_eq!(
        texts(text),
        texts(&once),
        "{:?} at {} gave {:?}",
        text,
        end,
        once
    );
    prop_assert_eq!(caret, above, "{:?} at {} gave {:?}", text, end, once);
    let Some((twice, caret, above)) = round(&once, end)? else {
        return Err(TestCaseError::fail(format!(
            "{once:?} at {end}: `↩` refused in a second round"
        )));
    };
    prop_assert_eq!(&twice, &once, "{:?} at {}, a second round", text, end);
    prop_assert_eq!(caret, above, "{:?} at {}, a second round", text, end);
    Ok(())
}

/// After `⌫` removes the `\n` before an empty marker line, P0a judges neither line it joins: a
/// candidate that turns the heading above into text passes it, and the judge refuses it.
#[test]
fn p0a_judges_neither_line_a_backspace_joins() {
    let text = "#\n- a";
    let joined = ListEdit {
        hunks: vec![hunk(1..4, String::new())],
        caret: ByteOffset::new(1),
        parsed: parse("#a"),
    };
    assert_eq!(kinds_kept(text, 4, &joined, "#a"), Ok(()));
    let markdown = parse(text);
    let plan = Plan {
        removed: [Removed {
            item: 0,
            heir: None,
        }]
        .into(),
        ..Plan::default()
    };
    let candidate = Candidate::new(joined.hunks, 1, plan);
    let doc = Doc {
        text,
        markdown: &markdown,
    };
    assert_eq!(first_holding(doc, [candidate]), None);
}

/// L3's `uninterruptible_below` commits: `b` over the bare `- ` reads as a setext heading until that
/// item gets text, which D8's exemption accepts.
#[test]
fn text_over_an_empty_item_commits_through_the_d8_exemption() {
    let text = "- b\n  - \n  - c";
    let edit = backspace_at(text, 2).expect("a commit");
    assert_eq!(edited(text, &edit), ("b\n- \n- c".to_owned(), 0));
    committed(text, 2, &edit).unwrap();
}

/// L3's `lazy_under_deeper` commits: rule 1's second candidate keeps the line blank, so `c` stays
/// `a`'s paragraph instead of continuing `b`'s.
#[test]
fn a_held_line_under_a_deeper_paragraph_takes_the_blank_line() {
    let text = "- a\n  - b\n- \n  c";
    let edit = backspace_at(text, 12).expect("a commit");
    assert_eq!(edited(text, &edit), ("- a\n  - b\n\n  c".to_owned(), 10));
    committed(text, 12, &edit).unwrap();
}

/// A soak's unnamed refusal: `⌫` at `at` refuses, P0a accepts a candidate it judged, and no known
/// limit names it. The next lane names it.
fn unnamed_refusal(text: &str, at: usize) {
    let (edit, judged) = judging(|| backspace_at(text, at));
    assert!(edit.is_none(), "{text:?} at {at}");
    let accepted = judged.iter().any(|edit| committed(text, at, edit).is_ok());
    assert!(accepted, "{text:?} at {at}");
    let limit = known_limit(text, at, Key::Backspace);
    assert_eq!(limit, None, "{text:?} at {at}");
}

/// With the empty item gone, the indented code above it and below it would join.
#[test]
fn unnamed_refusal_backspace_joins_indented_code_around_an_empty_item() {
    for (text, at) in [
        (
            "    x\n123) \n    x\n- > q\n  >\n  > r\n- > q\n  >\n  > r\n- > q\n  >\n  > r",
            11,
        ),
        ("- a\n123) \n    x\n- \n\n    x", 18),
        ("10. \n\n    a\n10. \n\n    ```\n    x\n    ```", 16),
        ("-     x\n  123) \n      x\n- > q\n  >\n  > r", 15),
        ("- > q\n  >\n  > r\n-     x\n  123) \n      x", 31),
    ] {
        unnamed_refusal(text, at);
    }
}

/// With the empty `- ` gone, another list's empty item below reads as text: the `a` past it joins
/// the text above, or a `- ` past it turns into that text's underline.
#[test]
fn unnamed_refusal_backspace_leaves_another_lists_empty_item_under_text() {
    unnamed_refusal("- a\n  - \n  * \n  a", 8);
    unnamed_refusal("z\n- \n1. \n- ", 4);
}

/// P0a judges the caret's text, which `⌫` keeps: `b c` may not turn into a lazy line of `1.`, and
/// `a` may not turn into a table row.
#[test]
fn p0a_judges_the_caret_text_by_its_heir_and_its_kind() {
    for (text, at, marker) in [("1. a\n* b c", 7, 5..7), ("| a |\n| - |\n9. a", 15, 12..15)] {
        let hunks = vec![hunk(marker, String::new())];
        let new = apply(text, &hunks);
        let edit = ListEdit {
            hunks,
            caret: ByteOffset::new(at),
            parsed: parse(&new),
        };
        assert!(committed(text, at, &edit).is_err(), "{text:?}");
    }
}

/// Rule 2 keeps the item, so P0a judges the caret's text by its own quotes and holder: removing
/// the box may not turn `> q` into a quote.
#[test]
fn p0a_judges_the_text_past_a_removed_box() {
    let text = "- [x] > q";
    let hunks = vec![hunk(2..6, String::new())];
    let new = apply(text, &hunks);
    let edit = ListEdit {
        hunks,
        caret: ByteOffset::new(2),
        parsed: parse(&new),
    };
    assert!(committed(text, 6, &edit).is_err(), "{new:?}");
}

/// P0a judges the holders of the lines the edit keeps: `c` stays `y`'s, which `⌫` on `a` keeps,
/// though the items, the kinds and the caret's text read as meant.
#[test]
fn p0a_judges_the_holder_of_a_kept_line() {
    let text = "- y\n  - a\n\n  c";
    let hunks = vec![hunk(6..8, String::new()), hunk(11..13, String::new())];
    let new = apply(text, &hunks);
    let edit = ListEdit {
        hunks,
        caret: ByteOffset::new(6),
        parsed: parse(&new),
    };
    assert!(committed(text, 8, &edit).is_err(), "{new:?}");
}

/// Once `99.` goes, its text's quote leads, so the item in it is a gutter item: P0a reads the line's
/// old containers through the removal (the census-4 row).
#[test]
fn p0a_reads_the_gutter_a_removed_item_leaves() {
    let text = "99. \\[x]\n    ===\n \t>- ça é";
    let edit = backspace_at(text, 4).expect("a commit");
    let new = apply(text, &edit.hunks);
    let want = meant(text, 4).expect("an item");
    assert_eq!(holders_kept(text, 4, &edit, &new, &want), Ok(()));
    committed(text, 4, &edit).unwrap();
}

/// `b` turns into a gutter item while `a`, which held it, stays: P0a still rejects the line.
#[test]
fn p0a_rejects_a_line_that_leaves_a_holder_the_edit_keeps() {
    let text = "- z\n- y\n  - a\n    > - b";
    let edit = ListEdit {
        hunks: vec![hunk(0..2, String::new()), hunk(14..18, String::new())],
        caret: ByteOffset::new(0),
        parsed: parse("z\n- y\n  - a\n> - b"),
    };
    let new = apply(text, &edit.hunks);
    let want = meant(text, 2).expect("an item");
    assert!(holders_kept(text, 2, &edit, &new, &want).is_err());
}

/// A removed item whose text holds a quote with items: those items lead once it goes, and the
/// judge reads each line's holder through the removal as P0a does.
#[test]
fn backspace_commits_over_a_quote_whose_items_lead_once_their_holder_goes() {
    for case in [
        "- |a\n  > - b\n  >   c",
        "- |a\n  > - b\nz",
        "> - |a\n>   > - b\n> - c",
        "1. |a\n   - x\n   > - b\n2. y",
        "- |\n  > - b\n  > 2. c",
    ] {
        let at = case.find('|').expect("a caret");
        let text = case.replacen('|', "", 1);
        let edit = backspace_at(&text, at).unwrap_or_else(|| panic!("{case:?} refused"));
        committed(&text, at, &edit).unwrap();
    }
}

/// pulldown-cmark ends `* a`'s list past the `> ` of `10.`'s line: P0a reads no holder from it, so
/// the quote in `10.`'s text leads once `10.` goes, and `- b` is a gutter item.
#[test]
fn p0a_reads_no_holder_from_a_list_that_ends_in_a_lines_lead() {
    for case in [
        "> * a\n> 10. |> - b",
        "> > * a\n> > 10. |> - b\n> >     >   c\n> >     > - d\n>",
    ] {
        let at = case.find('|').expect("a caret");
        let text = case.replacen('|', "", 1);
        let edit = backspace_at(&text, at).unwrap_or_else(|| panic!("{case:?} refused"));
        committed(&text, at, &edit).unwrap();
    }
}

/// P0b accepts a refusal of a candidate P0a accepts where a known limit names it, one per `Limit`.
#[test]
fn p0b_accepts_a_refusal_a_known_limit_names() {
    for case in [
        "- |b\n- ",
        "- |~~~\n```\nx\n```",
        "- p\n  - |\n    c",
        "> - |a\n>   >\t  >",
    ] {
        let at = case.find('|').expect("a caret");
        commits(&case.replacen('|', "", 1), at).unwrap();
    }
}

/// `↩` then `⌫` at the end of a marker line whose marker a tab follows: the lines it holds come
/// back one column right, so a second round trip is no fixed point (L4 batch A, older hole 2).
#[test]
fn known_hole_enter_then_backspace_moves_the_lines_past_a_tab_after_the_marker() {
    let once = round("1.\ta\n    a", 4).unwrap().map(|(once, ..)| once);
    assert_eq!(once.as_deref(), Some("1.\ta\n     a"));
    assert!(round_trip("1.\ta\n    a", 4).is_err());
}

/// `↩` then `⌫` at the end of a marker line over a zero-padded child list: `⌫` restarts the child
/// list at `1`, unpadded, so the text does not come back (L4 batch A, older hole 3).
#[test]
fn known_hole_enter_then_backspace_drops_a_child_lists_padding() {
    let once = round("- a\n  01. a", 3).unwrap().map(|(once, ..)| once);
    assert_eq!(once.as_deref(), Some("- a\n  1. a"));
    assert!(round_trip("- a\n  01. a", 3).is_err());
}

fn backspace_at(text: &str, at: usize) -> Option<ListEdit> {
    remove_markup(text, &parse(text), ByteOffset::new(at))
}

proptest! {
    #![proptest_config(ProptestConfig {
        max_global_rejects: 4096,
        max_local_rejects: 4096,
        ..ProptestConfig::with_cases(2000)
    })]

    #[test]
    fn backspace_commits_the_structure_it_means(
        (text, at) in notes::case_with_blocks(),
        start in any::<bool>(),
    ) {
        let at = if start { text_start(&text, at) } else { at };
        if let Some(edit) = backspace_at(&text, at) {
            committed(&text, at, &edit)?;
        }
    }

    #[test]
    fn backspace_refuses_only_on_a_known_limit(
        (text, at) in prop_oneof![notes::fallback_case(), notes::fallback_case_with_code()],
    ) {
        commits(&text, text_start(&text, at))?;
    }

    #[test]
    fn enter_then_backspace_changes_lead_bytes_alone((text, at) in notes::fallback_case()) {
        round_trip(&text, at)?;
    }
}
