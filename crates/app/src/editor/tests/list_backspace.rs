//! `⌫` at a marker line's text start removes one step of list markup, undoes in one step, and
//! takes the plain key where no rule applies or the judge refuses (list editing spec, D5, D9).

use gpui::TestAppContext;

use super::{at, dispatching, editor, state};
use crate::editor::parses;
use crate::text_input::InputHost;
use crate::text_input::actions::backspace;

#[gpui::test]
fn backspace_removes_an_empty_item_with_its_line(cx: &mut TestAppContext) {
    let (window, mut cx) = editor(cx, "- a\n- ", 6);
    cx.simulate_keystrokes("backspace");
    assert_eq!(state(&window, &mut cx), ("- a".to_owned(), 3..3, false));
}

/// Each row: the note, the caret, and the text and caret after `backspace`. `cmd-z` gives the note
/// and the caret back: an edit of one hunk puts the caret back where it was (D9).
#[gpui::test]
fn cmd_z_undoes_backspace_in_one_step(cx: &mut TestAppContext) {
    for (note, from, removed, landed) in [
        // Rule 1.
        ("- a\n- ", 6, "- a", 3),
        // Rule 2.
        ("- [ ] abc", 6, "- abc", 2),
        // Rule 3.
        ("- a\n- b", 6, "- a\n  b", 6),
        ("- a", 2, "a", 0),
    ] {
        let (window, mut cx) = editor(cx, note, from);
        cx.simulate_keystrokes("backspace");
        let want = (removed.to_owned(), landed..landed, false);
        assert_eq!(state(&window, &mut cx), want, "{note:?} at {from}");

        cx.simulate_keystrokes("cmd-z");
        let want = (note.to_owned(), from..from, false);
        assert_eq!(state(&window, &mut cx), want, "{note:?} at {from}");
    }
}

/// Each row: the note, the caret, the text and caret after `backspace`, and the caret after
/// `cmd-z`: at the end of the lowest hunk's restored text, on a line below (D9).
#[gpui::test]
fn cmd_z_after_backspace_that_moves_lines_lands_on_the_lowest_hunk(cx: &mut TestAppContext) {
    for (note, from, removed, landed, undone) in [
        // Rule 1, a renumbering.
        ("- a\n- \n  3. c", 6, "- a\n  1. c", 3, 11),
        // Rule 3, a held line moved.
        ("9. a\n10. b\n    c", 9, "9. a\n   b\n   c", 8, 15),
    ] {
        let (window, mut cx) = editor(cx, note, from);
        cx.simulate_keystrokes("backspace");
        let want = (removed.to_owned(), landed..landed, false);
        assert_eq!(state(&window, &mut cx), want, "{note:?} at {from}");

        cx.simulate_keystrokes("cmd-z");
        let want = (note.to_owned(), undone..undone, false);
        assert_eq!(state(&window, &mut cx), want, "{note:?} at {from}");
    }
}

/// A child list right below the removed marker line restarts at `1` under the text above (D5).
#[gpui::test]
fn backspace_renumbers_the_child_list_it_hands_over(cx: &mut TestAppContext) {
    let (window, mut cx) = editor(cx, "- a\n- \n  3. c", 6);
    cx.simulate_keystrokes("backspace");
    assert_eq!(
        state(&window, &mut cx),
        ("- a\n  1. c".to_owned(), 3..3, false)
    );
}

/// Until L4 renumbers, the judge refuses to leave `2. b` as text: the key deletes a grapheme.
#[gpui::test]
fn backspace_where_the_judge_refuses_deletes_a_grapheme(cx: &mut TestAppContext) {
    let (window, mut cx) = editor(cx, "1. a\n2. b", 3);
    cx.simulate_keystrokes("backspace");
    assert_eq!(
        state(&window, &mut cx),
        ("1.a\n2. b".to_owned(), 2..2, false)
    );
}

#[gpui::test]
fn backspace_off_a_text_start_deletes_a_grapheme(cx: &mut TestAppContext) {
    for (note, from, want, landed) in [("- ab", 4, "- a", 3), ("a\nb", 2, "ab", 1)] {
        let (window, mut cx) = editor(cx, note, from);
        cx.simulate_keystrokes("backspace");
        let want = (want.to_owned(), landed..landed, false);
        assert_eq!(state(&window, &mut cx), want, "{note:?} at {from}");
    }
}

/// A selection whose head is at a text start deletes the selection (D5).
#[gpui::test]
fn backspace_on_a_selection_deletes_it(cx: &mut TestAppContext) {
    let (window, mut cx) = editor(cx, "- a\n- b", 4);
    cx.simulate_keystrokes("shift-right shift-right backspace");
    assert_eq!(state(&window, &mut cx), ("- a\nb".to_owned(), 4..4, false));
}

/// Marked text at the text start belongs to the input method: `⌫` takes the plain key (D5).
#[gpui::test]
fn backspace_under_marked_text_takes_the_plain_key(cx: &mut TestAppContext) {
    let (window, mut cx) = editor(cx, "- a\n- ", 6);
    window
        .update(&mut cx, |view, window, cx| {
            view.replace_and_mark_text_in_range(None, "か", Some(0..0), window, cx);
        })
        .unwrap();
    assert_eq!(
        state(&window, &mut cx),
        ("- a\n- か".to_owned(), 6..6, false)
    );
    cx.simulate_keystrokes("backspace");
    assert_eq!(state(&window, &mut cx).0, "- a\n-か");
}

/// `enter` then `backspace` gives the note back, each reading the last edit's parse.
#[gpui::test]
fn enter_then_backspace_gives_the_note_back(cx: &mut TestAppContext) {
    let (window, mut cx) = dispatching(cx, "- a");
    cx.simulate_keystrokes("enter backspace");
    assert_eq!(state(&window, &mut cx), ("- a".to_owned(), 3..3, false));
}

/// The judge's parse is the new version's: the editor parses nothing more (D10).
#[gpui::test]
fn a_committed_backspace_parses_nothing_in_the_editor(cx: &mut TestAppContext) {
    let (window, mut cx) = editor(cx, "- a\n- ", 6);
    let misses = parses::parse_count();
    cx.simulate_keystrokes("backspace");
    assert_eq!(state(&window, &mut cx).0, "- a");
    assert_eq!(parses::parse_count() - misses, 0);
}

/// A write that skips `refresh` leaves the parse behind the text: the key edits nothing.
#[gpui::test]
fn backspace_on_a_stale_parse_edits_nothing(cx: &mut TestAppContext) {
    let (window, mut cx) = editor(cx, "- a\n- ", 6);
    window
        .update(&mut cx, |view, window, cx| {
            let buffer = view.buffer().clone();
            buffer.update(cx, |buffer, _| {
                buffer.transact(|txn| txn.replace(at(0)..at(0), "!"));
            });
            backspace(view, window, cx);
        })
        .unwrap();
    assert_eq!(state(&window, &mut cx).0, "!- a\n- ");
}
