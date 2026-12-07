//! Properties of `↩` over generated notes, checked against a pulldown-cmark oracle of their own
//! (list editing spec, Tests: P0a, P0b, P1's continue half, P4, P5).

mod cases;
mod skips;

use inkra_text::{ByteOffset, Hunk};
use proptest::prelude::*;

use super::continue_list;
use crate::list_edit::check::judging;
use crate::list_edit::notes;
use crate::list_edit::oracle::{
    blocks, caret_item, containers, is_fallback_line, kinds_kept, opens_fallback, oracle,
    outdented, quotes_kept, relaxed, required, text_starts,
};
use crate::spans::{line_end, line_start};
use crate::testing::{edited, landing};
use crate::{ListEdit, Markdown, parse};
use skips::{
    blank_under_empty_marker, code_below, fallback_opens_above_held, splits_fence, splits_opener,
    splits_unread_box, unheld_quoted_code,
};

/// Each `\n` the hunks insert, as an offset in the edited text.
fn inserted_newlines(hunks: &[Hunk]) -> Vec<usize> {
    let mut grown = 0isize;
    let mut out = Vec::new();
    for hunk in hunks {
        let start = hunk.range.start.get().saturating_add_signed(grown);
        out.extend(hunk.text.match_indices('\n').map(|(at, _)| start + at));
        grown += hunk.growth();
    }
    out
}

/// The caret's line is a marker line, the caret at its end right past text (D2, rule 6).
fn past_text_at_end(text: &str, markdown: &Markdown, caret: usize) -> bool {
    let line = line_start(text, caret);
    let Some(gutter) = markdown.gutter_on(ByteOffset::new(line)) else {
        return false;
    };
    let typed = &text[gutter.range.end.get().min(caret)..caret];
    gutter.item.as_ref().is_some_and(|item| item.marked)
        && caret == line_end(text, line)
        && !typed.trim().is_empty()
        && !typed.ends_with([' ', '\t'])
}

/// P0: the items keep their depth, and where a hunk writes a marker its list, but the one the
/// command adds or removes; every quote still opens (D10, R1 and R2).
fn intended_structure(
    text: &str,
    caret: usize,
    edit: &ListEdit,
    new: &str,
) -> Result<(), TestCaseError> {
    let (old_items, _) = oracle(text);
    let line = line_start(text, caret);
    let fail = || TestCaseError::fail(format!("{text:?} at {caret} gave {new:?}"));
    let index = old_items
        .iter()
        .rposition(|item| line_start(text, item.marker) == line);
    // A nested empty item moves up one level, as `⇧⇥` moves it (D3).
    let outdents = index
        .filter(|&index| old_items[index].depth > 0)
        .filter(|_| !edit.hunks.iter().any(|hunk| hunk.text.contains('\n')));
    let fallback = index.is_none()
        && is_fallback_line(text, &old_items, (&blocks(text), &text_starts(text)), line);
    let count = required(text, edit, new, line).len();
    let mut want = old_items.clone();
    if fallback {
        // A fallback item opens beside its holder, which keeps its other children; with none, the
        // line leaves every list (D8).
        if let Some(holder) = caret_item(text, &old_items, line) {
            let at = old_items.partition_point(|item| item.marker < line);
            want.insert(at, old_items[holder]);
        }
    } else if count == old_items.len() {
        if let Some(outdented) = outdents.and_then(|index| outdented(text, &old_items, index)) {
            want = outdented;
        }
    } else {
        let index = index.ok_or_else(fail)?;
        if count > old_items.len() {
            want.insert(index, old_items[index]);
        } else {
            want.remove(index);
        }
    }
    relaxed(text, edit, new, &want, line)
        .map_err(|error| TestCaseError::fail(format!("{error} at {caret}")))?;
    quotes_kept(text, edit, new).map_err(|error| TestCaseError::fail(format!("{error} at {caret}")))
}

/// P4 and P1's continue half: the new line holds a gutter item, a task when the caret item was
/// one; without it, the text and the caret come back, up to the blanks and `>` before a line the
/// command shifted or gave a prefix.
fn continued(
    text: &str,
    markdown: &Markdown,
    caret: usize,
    edit: &ListEdit,
    (new, at): (&str, usize),
) -> Result<(), TestCaseError> {
    let parsed = parse(new);
    let new_line = ByteOffset::new(line_start(new, at));
    let item = parsed
        .gutter_on(new_line)
        .and_then(|gutter| gutter.item.as_ref());
    prop_assert!(
        item.is_some_and(|item| item.marked),
        "{:?} at {} gave {:?}",
        text,
        caret,
        new
    );
    let task = markdown
        .task_at(ByteOffset::new(line_start(text, caret)))
        .is_some();
    prop_assert_eq!(
        parsed.task_at(new_line).is_some(),
        task,
        "{:?} at {} gave {:?}",
        text,
        caret,
        new
    );

    let from = new_line.get() - 1;
    let restored = format!("{}{}", &new[..from], &new[at..]);
    let bare = |text: &str| {
        text.lines()
            .map(|line| line.trim_start_matches([' ', '\t', '>']).to_owned())
            .collect::<Vec<_>>()
    };
    if edit.hunks.len() == 1 {
        prop_assert_eq!(&restored, text, "{:?} at {} gave {:?}", text, caret, new);
    } else {
        prop_assert_eq!(
            bare(&restored),
            bare(text),
            "{:?} at {} gave {:?}",
            text,
            caret,
            new
        );
    }
    // Past blank lines, the new line goes below them and the caret with it.
    let past_blanks = edit.hunks[0].range.start.get() > caret;
    prop_assert!(
        from == caret || past_blanks,
        "{:?} at {} gave {:?}",
        text,
        caret,
        new
    );
    Ok(())
}

/// P0a: a committed edit gives the structure `↩` means, every kept line keeps its leaf kind and
/// its containers, and `edit.parsed` is the parse of the result; then P5.
fn committed(
    text: &str,
    markdown: &Markdown,
    caret: usize,
    edit: &ListEdit,
) -> Result<String, TestCaseError> {
    // Disjoint and in order, or `edited` panics.
    let (new, landed) = edited(text, edit);
    prop_assert!(landed <= new.len(), "caret {} past {:?}", landed, new);
    prop_assert!(
        edit.parsed == parse(&new),
        "{:?} at {} gave {:?}: a stale parse",
        text,
        caret,
        new
    );
    intended_structure(text, caret, edit, &new)?;
    kinds_kept(text, caret, edit, &new).map_err(TestCaseError::fail)?;

    let caret_line = line_start(text, caret);
    let mut start = 0;
    while start < text.len() {
        let end = line_end(text, start);
        let fail = || format!("line {start} of {text:?} at {caret} gave {new:?}");
        // Every other line keeps its quotes and the count of items holding it.
        let touched = edit.hunks.iter().any(|hunk| {
            let range = hunk.range.start.get()..hunk.range.end.get();
            range.contains(&start) && range.start < start
        });
        if start != caret_line
            && !text[start..end].trim_matches([' ', '\t', '>']).is_empty()
            && !touched
        {
            let to = line_start(&new, landing(edit, start));
            let (quotes, held) = containers(text, start);
            // A fallback line may open an item, under its holder (R2).
            let opened = usize::from(opens_fallback(text, edit, &new, start));
            prop_assert_eq!(containers(&new, to), (quotes, held + opened), "{}", fail());
        }
        start = end + 1;
    }
    // P5: each inserted `\n` starts a line in the caret line's quotes and items.
    if !unheld_quoted_code(text, markdown, caret) {
        let held = containers(text, caret_line);
        for newline in inserted_newlines(&edit.hunks) {
            prop_assert_eq!(
                containers(&new, newline + 1),
                held,
                "{:?} at {} gave {:?}",
                text,
                caret,
                new
            );
        }
    }
    Ok(new)
}

/// P0b and P1's continue half: `↩` refuses only where P0a rejects every candidate or a Known
/// limit's predicate names the refusal, and at a marker line's end past text it commits rule 6,
/// whose new item P4 checks.
fn commits(text: &str, caret: usize) -> Result<(), TestCaseError> {
    let markdown = parse(text);
    let (edit, judged) = judging(|| continue_list(text, &markdown, ByteOffset::new(caret)));
    let past_text = past_text_at_end(text, &markdown, caret);
    let Some(edit) = edit else {
        let unsound = judged.iter().all(|edit| {
            matches!(
                committed(text, &markdown, caret, edit),
                Err(TestCaseError::Fail(_))
            )
        });
        let known = unsound
            || splits_opener(text, caret)
            || splits_fence(text, &markdown, caret)
            || blank_under_empty_marker(text, &markdown, caret)
            || unheld_quoted_code(text, &markdown, caret);
        // Where `↩` leaves an empty marker line above a fallback line or its paragraph; P1 holds
        // elsewhere.
        let opens_below = fallback_opens_above_held(text, &markdown, caret)
            || code_below(text, &markdown, caret)
            || splits_unread_box(text, &markdown, caret);
        prop_assert!(
            judged.is_empty() || known && !past_text || opens_below,
            "{:?} at {} refused",
            text,
            caret
        );
        return Ok(());
    };
    let new = committed(text, &markdown, caret, &edit)?;
    if past_text {
        let landed = landing(&edit, edit.caret.get());
        continued(text, &markdown, caret, &edit, (&new, landed))?;
    }
    Ok(())
}

/// P0a judges no line the edit splits, neither its head nor its tail: the known hole's commits in
/// quoted code pass it, as on the lane base (Known limits).
#[test]
fn p0a_judges_no_line_the_edit_splits() {
    for (text, caret) in [
        ("> 10. \nz\n>     > q\n>     >\n>     > r", 34),
        (">\n> 10. \nz\n>     >q\n>     >r", 27),
    ] {
        commits(text, caret).unwrap();
    }
}

/// `↩` on an empty item nested under `999999999.` would outdent it as `1000000000.`, which reads as
/// text, so the judge refuses; P0a accepts the candidate, since `↩` on an empty item may remove it.
/// No `↩` predicate names the refusal (L4 batch A, older hole 1).
#[test]
fn known_hole_enter_outdents_an_empty_item_past_nine_digits() {
    let (text, caret) = ("999999999. a\n\n           - ", 27);
    let markdown = parse(text);
    let (edit, judged) = judging(|| continue_list(text, &markdown, ByteOffset::new(caret)));
    assert!(edit.is_none());
    assert!(
        judged
            .iter()
            .any(|edit| committed(text, &markdown, caret, edit).is_ok())
    );
    assert!(commits(text, caret).is_err());
}

proptest! {
    #![proptest_config(ProptestConfig {
        max_global_rejects: 4096,
        max_local_rejects: 4096,
        ..ProptestConfig::with_cases(2000)
    })]

    #[test]
    fn enter_commits_the_structure_it_means((text, caret) in notes::case_with_blocks()) {
        let markdown = parse(&text);
        if let Some(edit) = continue_list(&text, &markdown, ByteOffset::new(caret)) {
            committed(&text, &markdown, caret, &edit)?;
        }
    }

    #[test]
    fn enter_refuses_only_on_a_known_limit((text, caret) in notes::fallback_case()) {
        commits(&text, caret)?;
    }
}
