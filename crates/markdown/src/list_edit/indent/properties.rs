//! Properties of `⇥` and `⇧⇥` at a caret over generated notes, checked against the pulldown-cmark
//! oracle (list editing spec, Tests: P0a, P2, P3; invariant (i)).

use std::ops::Range;

use inkra_text::ByteOffset;
use proptest::prelude::*;

use super::{indent_items, outdent_items};
use crate::list_edit::notes;
use crate::list_edit::oracle::{
    Read, blocks, caret_item, empty_above_blank, holders_kept, indented, is_fallback_line,
    kinds_kept, numbered, oracle, outdented, parent, previous_sibling, quotes_kept, regular,
    relaxed, subtree, text_starts,
};
use crate::spans::{line_end, line_start};
use crate::testing::{apply, edited, landing};
use crate::{ItemEdit, ListEdit, Markdown, parse};

type Command = fn(&str, &Markdown, Range<ByteOffset>) -> Option<ItemEdit>;

/// What a key means at a caret, as P0a checks it: the items it means.
type Means = fn(&str, usize, &ListEdit) -> Result<Vec<Read>, TestCaseError>;

pub(super) fn caret(at: usize) -> Range<ByteOffset> {
    ByteOffset::new(at)..ByteOffset::new(at)
}

/// Whether the line starting at `line` is blank.
fn is_blank(text: &str, line: usize) -> bool {
    text[line..line_end(text, line)]
        .trim_matches([' ', '\t', '>'])
        .is_empty()
}

/// The edit `command` commits at `at`; `None` when it writes nothing, a refusal included.
fn committed(command: Command, text: &str, at: usize) -> Option<ListEdit> {
    match command(text, &parse(text), caret(at)) {
        Some(ItemEdit::Edit(edit)) => Some(edit),
        _ => None,
    }
}

/// What holds whatever the edit means: `edit.parsed` is the parse of the result, and every kept
/// line keeps its leaf kind. Returns the oracle's items and the caret item among them.
fn kept(
    text: &str,
    at: usize,
    edit: &ListEdit,
) -> Result<(Vec<Read>, Option<usize>), TestCaseError> {
    let (new, _) = edited(text, edit);
    prop_assert!(
        edit.parsed == parse(&new),
        "{:?} at {} gave {:?}: a stale parse",
        text,
        at,
        new
    );
    kinds_kept(text, at, edit, &new).map_err(TestCaseError::fail)?;
    let (items, _) = oracle(text);
    let item = caret_item(text, &items, line_start(text, at));
    Ok((items, item))
}

/// P0a: the items keep their depth, and where a hunk writes a marker its list, but those the
/// command moves; every quote still opens (D10, R1 and R2). Returns the items it means.
fn structure(
    text: &str,
    at: usize,
    edit: &ListEdit,
    want: Option<Vec<Read>>,
) -> Result<Vec<Read>, TestCaseError> {
    let Some(want) = want else {
        return Err(TestCaseError::fail(format!(
            "{text:?} at {at} meant nothing and gave {:?}",
            edit.hunks
        )));
    };
    let new = apply(text, &edit.hunks);
    relaxed(text, edit, &new, &want, line_start(text, at)).map_err(TestCaseError::fail)?;
    quotes_kept(text, edit, &new).map_err(TestCaseError::fail)?;
    holders_kept(text, at, edit, &new, &want).map_err(TestCaseError::fail)?;
    Ok(want)
}

/// P0a's numbers: the result writes the numbers D6 gives the items `want` means (D6).
fn numbers_kept(text: &str, edit: &ListEdit, want: &[Read]) -> Result<(), TestCaseError> {
    numbered(text, &apply(text, &edit.hunks), want).map_err(TestCaseError::fail)
}

/// Q17's class, where `numbered` asks `1` and the key keeps the number: the caret item, which the
/// key moves, reads as no item in the result and holds an ordered list past 1 that keeps it (D6).
fn keeps_under_a_moved_fallback(text: &str, at: usize, edit: &ListEdit) -> bool {
    let (items, _) = oracle(text);
    let Some(item) = caret_item(text, &items, line_start(text, at)) else {
        return false;
    };
    let new = apply(text, &edit.hunks);
    let kept = |child: &Read| {
        child.number.is_some_and(|number| {
            let written = &text[child.marker..=child.marker + number.digits];
            number.value > 1 && new[landing(edit, child.marker)..].starts_with(written)
        })
    };
    let (new_items, _) = oracle(&new);
    let moved = line_start(&new, landing(edit, items[item].marker));
    subtree(&items, item)
        .skip(1)
        .filter(|&at| items[at].depth == items[item].depth + 1)
        .any(|at| previous_sibling(&items, at).is_none() && kept(&items[at]))
        && is_fallback_line(&new, &new_items, (&blocks(&new), &text_starts(&new)), moved)
}

/// P0a at `at`: what `command` commits holds the structure `means` checks and D6's numbers.
fn commits_what_it_means(
    command: Command,
    means: Means,
    text: &str,
    at: usize,
) -> Result<(), TestCaseError> {
    if let Some(edit) = committed(command, text, at) {
        let want = means(text, at, &edit)?;
        if !keeps_under_a_moved_fallback(text, at, &edit) {
            numbers_kept(text, &edit, &want)?;
        }
    }
    Ok(())
}

/// Invariant (i): on a note whose ordered lists are all in sequence, what `command` commits on
/// `selection` leaves every ordered list in sequence.
pub(super) fn stays_regular(
    command: Command,
    text: &str,
    selection: Range<ByteOffset>,
) -> Result<(), TestCaseError> {
    if let Some(ItemEdit::Edit(edit)) = command(text, &parse(text), selection.clone()) {
        let new = apply(text, &edit.hunks);
        regular(&new)
            .map_err(|error| TestCaseError::fail(format!("{text:?} at {selection:?}: {error}")))?;
    }
    Ok(())
}

/// `⇥` makes the caret item a child of its previous sibling, with its descendants.
pub(super) fn indents(text: &str, at: usize, edit: &ListEdit) -> Result<Vec<Read>, TestCaseError> {
    let (items, item) = kept(text, at, edit)?;
    let Some(item) = item else {
        return Err(TestCaseError::fail(format!(
            "{text:?} at {at}: no caret item"
        )));
    };
    // An empty item above a blank line holds no child: nothing moves (owner decision, 2026-11-25).
    let above = previous_sibling(&items, item);
    let want = indented(text, &items, item)
        .filter(|_| !above.is_some_and(|above| empty_above_blank(text, &items, above)));
    structure(text, at, edit, want)
}

/// `⇧⇥` makes the caret item a sibling of its parent, and the siblings below it its children; a
/// fallback item opens beside its holder (D8).
pub(super) fn outdents(text: &str, at: usize, edit: &ListEdit) -> Result<Vec<Read>, TestCaseError> {
    let (items, item) = kept(text, at, edit)?;
    // P3: with no item, nothing.
    let Some(item) = item else {
        return Err(TestCaseError::fail(format!(
            "{text:?} at {at}: no caret item"
        )));
    };
    let line = line_start(text, at);
    let fallback = is_fallback_line(text, &items, (&blocks(text), &text_starts(text)), line);
    // P3: no non-blank byte outside the markers it rewrites.
    let blank = |text: &str| text.bytes().all(|byte| matches!(byte, b' ' | b'\t'));
    let marker = |text: &str| {
        let digits = text.trim_end_matches(['.', ')']);
        matches!(text, "-" | "*" | "+")
            || (digits.len() + 1 == text.len() && digits.bytes().all(|byte| byte.is_ascii_digit()))
    };
    for hunk in &edit.hunks {
        let range = hunk.range.start.get()..hunk.range.end.get();
        let removed = &text[range.clone()];
        let read = items.iter().any(|old| old.marker == range.start);
        let rewrites = marker(removed)
            && marker(&hunk.text)
            && (read || fallback && line_start(text, range.start) == line);
        prop_assert!(
            removed != hunk.text,
            "{:?} at {} wrote {:?}",
            text,
            at,
            hunk
        );
        prop_assert!(
            (blank(removed) && blank(&hunk.text)) || rewrites,
            "{:?} at {} wrote {:?}",
            text,
            at,
            hunk
        );
    }
    let want = if fallback {
        // The oracle reads no item on the line, so its caret item is the holder.
        let mut want = items.clone();
        want.insert(
            items.partition_point(|read| read.marker < line),
            items[item],
        );
        Some(want)
    } else {
        let shared = parent(&items, item).is_some_and(|parent| {
            line_start(text, items[parent].marker) == line_start(text, items[item].marker)
        });
        outdented(text, &items, item).filter(|_| !shared)
    };
    structure(text, at, edit, want)
}

/// `⇥` at `at`, then `⇧⇥` at the caret it lands at: the text between and the text after, `None`
/// for a `⇧⇥` that leaves no edit to apply; nothing where `⇥` commits nothing.
fn there_and_back(
    text: &str,
    at: usize,
) -> Result<Option<(String, Option<String>)>, TestCaseError> {
    let line = line_start(text, at);
    if is_blank(text, line) {
        return Ok(None);
    }
    let Some(ItemEdit::Edit(edit)) = indent_items(text, &parse(text), caret(at)) else {
        return Ok(None);
    };
    let (indented, landed) = edited(text, &edit);
    // Read as no item, the transient item leaves the lines below it at the columns `⇥` gave them:
    // `⇧⇥` moves its fallback item alone (D8, Known limits).
    let (items, _) = oracle(text);
    if let Some(item) = caret_item(text, &items, line) {
        let (marker, end) = (items[item].marker, items[item].end.min(text.len()));
        let held = !text[line_end(text, marker).min(end)..end].trim().is_empty();
        let moved = line_start(&indented, landing(&edit, marker));
        let (new_items, _) = oracle(&indented);
        prop_assume!(
            !held
                || !is_fallback_line(
                    &indented,
                    &new_items,
                    (&blocks(&indented), &text_starts(&indented)),
                    moved
                )
        );
    }
    let back = match outdent_items(&indented, &parse(&indented), caret(landed)) {
        Some(ItemEdit::Edit(back)) => Some(apply(&indented, &back.hunks)),
        Some(ItemEdit::Nothing) => Some(indented.clone()),
        None => None,
    };
    Ok(Some((indented, back)))
}

/// P2: on a bullet list, `⇥` then `⇧⇥` gives the text back.
fn round_trip(text: &str, at: usize) -> Result<(), TestCaseError> {
    if let Some((indented, back)) = there_and_back(text, at)? {
        prop_assert_eq!(
            back.as_deref(),
            Some(text),
            "{:?} at {} gave {:?}",
            text,
            at,
            indented
        );
    }
    Ok(())
}

/// P2 on a regular note: `⇥` then `⇧⇥` gives each line back past its lead bytes, as P1 compares
/// (Q16): a walk's width shift moves the lines an item holds.
fn ordered_round_trip(text: &str, at: usize) -> Result<(), TestCaseError> {
    if let Some((indented, back)) = there_and_back(text, at)? {
        let past_lead = |line: &str| line.trim_start_matches([' ', '\t', '>']).to_owned();
        let lines = |text: &str| text.split('\n').map(past_lead).collect::<Vec<_>>();
        prop_assert_eq!(
            back.as_deref().map(lines),
            Some(lines(text)),
            "{:?} at {} gave {:?}, then {:?}",
            text,
            at,
            indented,
            back
        );
    }
    Ok(())
}

/// P0a judges a blank caret line by its holder, the item the key moves (D1): a blank line past an
/// item's last line is its parent's (the round-3 census's blank-line commits).
#[test]
fn p0a_judges_a_blank_caret_line_by_its_holder() {
    let tab = "9. a\n9. a\n   1) [ ] a\n\n   9. [ ] \n   99. b c";
    let edit = committed(indent_items, tab, 22).expect("a commit");
    indents(tab, 22, &edit).unwrap();
    let shift_tab = "* [x] a\n  - [x] b c\n\n    99. b c\n\n    > > q\n    > z";
    let edit = committed(outdent_items, shift_tab, 33).expect("a commit");
    outdents(shift_tab, 33, &edit).unwrap();
}

/// Production keeps the number, the number check asks `1`: Q17, where D6 keeps it.
#[test]
fn number_oracle_disagrees_tab_keeps_a_list_under_a_moved_fallback() {
    let (text, at) = ("1. [ ] a\n| a |\n| - |\n1. \n   9. ", 21);
    let edit = committed(indent_items, text, at).expect("a commit");
    let new = apply(text, &edit.hunks);
    assert_eq!(new, "1. [ ] a\n| a |\n| - |\n   1. \n      9. ");
    let want = indents(text, at, &edit).unwrap();
    assert!(numbered(text, &new, &want).is_err());
    assert!(keeps_under_a_moved_fallback(text, at, &edit));
}

proptest! {
    #![proptest_config(ProptestConfig {
        max_global_rejects: 4096,
        max_local_rejects: 4096,
        ..ProptestConfig::with_cases(2000)
    })]

    #[test]
    fn tab_commits_the_structure_it_means((text, at) in notes::case_with_blocks()) {
        commits_what_it_means(indent_items, indents, &text, at)?;
    }

    #[test]
    fn shift_tab_commits_the_structure_it_means((text, at) in notes::case_with_blocks()) {
        commits_what_it_means(outdent_items, outdents, &text, at)?;
    }

    #[test]
    fn tab_commits_the_numbers_it_means((text, at) in notes::numbered_case()) {
        commits_what_it_means(indent_items, indents, &text, at)?;
    }

    #[test]
    fn shift_tab_commits_the_numbers_it_means((text, at) in notes::numbered_case()) {
        commits_what_it_means(outdent_items, outdents, &text, at)?;
    }

    #[test]
    fn tab_then_shift_tab_gives_a_bullet_list_back((text, at) in notes::bullet_case()) {
        round_trip(&text, at)?;
    }
}

proptest! {
    #![proptest_config(ProptestConfig {
        max_global_rejects: 65536,
        max_local_rejects: 65536,
        ..ProptestConfig::with_cases(2000)
    })]

    #[test]
    fn tab_then_shift_tab_gives_a_regular_note_back(
        (text, at) in notes::numbered_case().prop_filter("regular", |(text, _)| regular(text).is_ok())
    ) {
        ordered_round_trip(&text, at)?;
    }
}

proptest! {
    #![proptest_config(ProptestConfig {
        max_global_rejects: 65536,
        max_local_rejects: 65536,
        ..ProptestConfig::with_cases(2000)
    })]

    /// Invariant (i) for `⇧⇥`.
    #[test]
    fn shift_tab_keeps_a_regular_note_regular(
        (text, at) in notes::numbered_case()
            .prop_filter("regular", |(text, _)| regular(text).is_ok())
    ) {
        stays_regular(outdent_items, &text, caret(at))?;
    }

    /// Invariant (i) for `⇥`.
    #[test]
    fn tab_keeps_a_regular_note_regular(
        (text, at) in notes::numbered_case()
            .prop_filter("regular", |(text, _)| regular(text).is_ok())
    ) {
        stays_regular(indent_items, &text, caret(at))?;
    }
}
