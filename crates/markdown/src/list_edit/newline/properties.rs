//! Properties of `↩` over generated notes, checked against a pulldown-cmark oracle of their own
//! (list editing spec, Tests: P0a, P0b, P1's continue half, P4, P5).

mod skips;

use std::ops::Range;

use inkra_text::{ByteOffset, Hunk};
use proptest::prelude::*;

use super::continue_list;
use crate::list_edit::check::COPIES;
use crate::list_edit::notes;
use crate::list_edit::oracle::{
    FRESH, Read, blocks, caret_item, containers, empty_above_blank, is_empty_marker,
    is_fallback_line, joined_lists, last_byte, line_kind, oracle, outdented, quotes_kept, shape,
    transient,
};
use crate::spans::{line_end, line_start};
use crate::testing::{edited, landing};
use crate::{ListEdit, Markdown, parse};
use skips::{
    blank_under_empty_marker, code_below, fallback_below, fallback_child_holds_below,
    paragraph_below_fallback, splits_fence, splits_opener, splits_unread_box, unheld_quoted_code,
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

/// Whether the edit is rule 8's exit: one hunk that deletes a quote line's last `>`.
fn exits(text: &str, edit: &ListEdit) -> bool {
    matches!(&edit.hunks[..], [hunk]
        if hunk.text.is_empty() && text.as_bytes()[hunk.range.start.get()] == b'>')
}

/// The line right below the caret's, when `↩` there leaves an empty new item above it and it is a
/// fallback line: it then continues no paragraph, so it opens as the new item's first child (D8).
fn fallback_child(text: &str, items: &[Read], caret: usize) -> Option<usize> {
    let (line, end) = (line_start(text, caret), line_end(text, caret));
    let opens = items
        .iter()
        .any(|item| line_start(text, item.marker) == line);
    let below = end + 1;
    (opens
        && text[caret..end].trim().is_empty()
        && end < text.len()
        && is_fallback_line(text, items, &blocks(text), below))
    .then_some(below)
}

/// P0: the items keep their depth, list and order, but the one the command adds or removes, and
/// every quote still opens.
fn intended_structure(
    text: &str,
    caret: usize,
    edit: &ListEdit,
    new: &str,
) -> Result<(), TestCaseError> {
    let (old_items, _) = oracle(text);
    let (new_items, _) = oracle(new);
    let line = line_start(text, caret);
    let (old_shape, new_shape) = (shape(&old_items), shape(&new_items));
    let fail = || TestCaseError::fail(format!("{text:?} at {caret} gave {new:?}"));
    let index = old_items
        .iter()
        .rposition(|item| line_start(text, item.marker) == line);
    // A nested empty item moves up one level, as `⇧⇥` moves it (D3).
    let outdents = index
        .filter(|&index| old_items[index].depth > 0)
        .filter(|_| !edit.hunks.iter().any(|hunk| hunk.text.contains('\n')));
    let fallback = index.is_none() && is_fallback_line(text, &old_items, &blocks(text), line);
    let want = if fallback {
        // A fallback item opens beside its holder, which keeps its other children; with none, the
        // line leaves every list (D8).
        let mut want = old_items.clone();
        if let Some(holder) = caret_item(text, &old_items, line) {
            let at = old_items.partition_point(|item| item.marker < line);
            want.insert(at, old_items[holder]);
        }
        shape(&want)
    } else if new_shape.len() == old_shape.len() {
        let want = outdents.and_then(|index| outdented(text, &old_items, index));
        let mut want = want.unwrap_or_else(|| old_items.clone());
        // Rule 8's exit ends its quote, and each list that crosses the line starts again below.
        if exits(text, edit) {
            let below = want.iter_mut().filter(|item| item.marker > caret);
            below.for_each(|item| item.list += old_items.len());
        }
        shape(&want)
    } else {
        let index = index.ok_or_else(fail)?;
        let mut want = old_items.clone();
        if new_shape.len() > old_shape.len() {
            want.insert(index, old_items[index]);
            if fallback_child(text, &old_items, caret).is_some() {
                let child = Read {
                    depth: old_items[index].depth + 1,
                    list: FRESH,
                    ..old_items[index]
                };
                want.insert(index + 2, child);
            }
        } else {
            want.remove(index);
            // The lists around a list's one item join once it goes.
            if let Some((above, below)) = joined_lists(text, &old_items, index) {
                let joined = want.iter_mut().filter(|item| item.list == below);
                joined.for_each(|item| item.list = above);
            }
        }
        shape(&want)
    };
    prop_assert_eq!(&new_shape, &want, "{:?} at {} gave {:?}", text, caret, new);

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

/// Whether no hunk writes on the line from `line` to `end` past its blanks and `>`s, as the oracle
/// reads a kept line.
fn kept(text: &str, edit: &ListEdit, line: usize, end: usize) -> bool {
    let lead =
        line + text[line..end].len() - text[line..end].trim_start_matches([' ', '\t', '>']).len();
    edit.hunks.iter().all(|hunk| {
        let (start, stop) = (hunk.range.start.get(), hunk.range.end.get());
        stop < line || start > end || (start >= line && stop <= lead)
    })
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

    let (mut old_blocks, mut new_blocks) = (blocks(text), blocks(&new));
    let (old_items, new_items) = (oracle(text).0, oracle(&new).0);
    let (old_left, new_left) = (
        transient(text, &old_items, &mut old_blocks),
        transient(&new, &new_items, &mut new_blocks),
    );
    let caret_line = line_start(text, caret);
    let child = fallback_child(text, &old_items, caret);
    let mut start = 0;
    while start < text.len() {
        let end = line_end(text, start);
        let fail = || format!("line {start} of {text:?} at {caret} gave {new:?}");
        if let Some(last) = last_byte(text, start).filter(|_| kept(text, edit, start, end))
            && start != caret_line
            && !text[start..end].trim_matches([' ', '\t', '>']).is_empty()
        {
            let to = landing(edit, last);
            // A fallback line is an empty marker line, left out where the result reads one too.
            let fallback = |left: &[Range<usize>], at| left.iter().any(|range| range.contains(&at));
            let empty = |text: &str, items: &[Read], left: &[Range<usize>], at: usize| {
                fallback(left, at) || is_empty_marker(text, items, line_start(text, at))
            };
            let left =
                empty(text, &old_items, &old_left, last) && empty(&new, &new_items, &new_left, to);
            prop_assert!(
                left || line_kind(text, &old_blocks, start)
                    == line_kind(&new, &new_blocks, line_start(&new, to)),
                "{}: its leaf kind changed",
                fail()
            );
        }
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
            let opened = usize::from(child == Some(start));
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

/// P0b and P1's continue half: `↩` refuses only on a Known limit, and at a marker line's end
/// past text it commits rule 6, whose new item P4 checks.
fn commits(text: &str, caret: usize) -> Result<(), TestCaseError> {
    let markdown = parse(text);
    COPIES.set(0);
    let edit = continue_list(text, &markdown, ByteOffset::new(caret));
    let past_text = past_text_at_end(text, &markdown, caret);
    let Some(edit) = edit else {
        let (items, _) = oracle(text);
        let line = line_start(text, caret);
        // A fallback item above a blank line is an empty item above one too.
        let blank_below = text.get(line_end(text, line) + 1..).is_some_and(|below| {
            below[..line_end(below, 0)]
                .trim_matches([' ', '\t', '>'])
                .is_empty()
        });
        let empty = items
            .iter()
            .rposition(|item| line_start(text, item.marker) == line)
            .is_some_and(|at| empty_above_blank(text, &items, at))
            || blank_below && is_fallback_line(text, &items, &blocks(text), line);
        let known = splits_opener(text, caret)
            || splits_fence(text, &markdown, caret)
            || blank_under_empty_marker(text, &markdown, caret)
            || unheld_quoted_code(text, &markdown, caret)
            || empty;
        // Where `↩` leaves an empty marker line above a fallback line or its paragraph; P1 holds
        // elsewhere.
        let opens_below = fallback_below(text, &markdown, caret)
            || fallback_child_holds_below(text, &markdown, caret)
            || paragraph_below_fallback(text, &markdown, caret)
            || code_below(text, &markdown, caret)
            || splits_unread_box(text, &markdown, caret);
        prop_assert!(
            COPIES.get() == 0 || known && !past_text || opens_below,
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

/// P0a and P0b on the lists a quote boundary keeps apart: the generator writes one quote prefix per
/// note, so it rarely reaches them.
#[test]
fn enter_between_lists_across_a_quote_boundary_commits_what_it_means() {
    for case in [
        "> 1. a\n\n- |\n\n1. b",
        "- a\n\n> - |\n\n- b",
        "> - a\n\n- |\n\n> - b",
        "> 1. a\n>\n> - |\n>\n> 1. b",
    ] {
        let caret = case.find('|').expect("a caret");
        commits(&case.replacen('|', "", 1), caret).unwrap_or_else(|error| panic!("{error}"));
    }
}

/// P0a, P0b and P4 on rule 6 above a fallback line: the fallback child the plan names opens (owner
/// decision of 2026-11-28).
#[test]
fn enter_above_a_fallback_line_commits_its_child() {
    for case in ["- a|\n  - ", "1. a|\n   1. ", "- a\n  - b|\n    - "] {
        let caret = case.find('|').expect("a caret");
        commits(&case.replacen('|', "", 1), caret).unwrap_or_else(|error| panic!("{error}"));
    }
}

/// P0a on an outdent whose new child lists, one in a quote, stay apart: two lists merge only in
/// one quote.
#[test]
fn enter_outdenting_above_a_quoted_list_commits_what_it_means() {
    let text = "2. \n      -\n   - \n   > - - ";
    commits(text, 11).unwrap_or_else(|error| panic!("{error}"));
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
