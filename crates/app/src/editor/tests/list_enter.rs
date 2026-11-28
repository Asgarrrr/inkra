//! `↩` continues a list, a quote or an item's text, leaves an empty item, and undoes in one step
//! (list editing spec, D2, D3, D9).

use gpui::TestAppContext;

use super::{at, dispatching, editor, state};
use crate::editor::actions::Newline;
use crate::editor::parses;

#[gpui::test]
fn enter_continues_an_item_then_leaves_the_empty_one(cx: &mut TestAppContext) {
    let (window, mut cx) = dispatching(cx, "- a");
    cx.simulate_keystrokes("enter");
    assert_eq!(state(&window, &mut cx), ("- a\n- ".to_owned(), 6..6, false));

    cx.simulate_keystrokes("enter");
    assert_eq!(state(&window, &mut cx), ("- a\n".to_owned(), 4..4, false));
}

/// Each row: the note, the caret, the text and caret after `enter`, and the caret after `cmd-z`,
/// as D9's table puts it.
#[gpui::test]
fn cmd_z_undoes_enter_in_one_step(cx: &mut TestAppContext) {
    for (note, from, entered, landed, undone) in [
        // Rule 6, one hunk: where it was.
        ("- a", 3, "- a\n- ", 6, 3),
        // Rule 2, one hunk.
        ("- a\n  b", 7, "- a\n  b\n  ", 10, 7),
        // Rule 2 with a lazy-line prefix: the end of the lowest hunk, the lazy line's start.
        ("- a\n  b\nz", 7, "- a\n  b\n  \n  z", 10, 8),
        // Rule 3.
        ("- ```rust", 9, "- ```rust\n  ", 12, 9),
        // Rule 8.
        ("> a", 3, "> a\n> ", 6, 3),
        // Rule 6 with a width shift: the end of the lowest hunk, on a line below.
        ("9. a\n   - c", 4, "9. a\n10. \n    - c", 9, 8),
        // Rule 6 after blank lines: the new marker line's start.
        ("- a\n\n  b", 3, "- a\n\n- \n  b", 7, 4),
        // Rule 7, both forms: the marker line's start.
        ("- a\n- b", 6, "- a\n- \n- b", 9, 4),
        ("para\n- abc", 7, "para\n\n- abc", 8, 5),
        // D3 at the top level: where it was.
        ("- a\n- ", 6, "- a\n", 4, 6),
        // D3 nested: after the restored blanks, or the restored marker when its kind changed.
        ("- a\n  - b\n  - ", 14, "- a\n  - b\n- ", 12, 12),
        ("1. a\n   - b\n   - ", 17, "1. a\n   - b\n2. ", 15, 16),
        // Rule 2 at the text start.
        ("- a\n  b", 6, "- a\n\n  b", 7, 6),
    ] {
        let (window, mut cx) = editor(cx, note, from);
        cx.simulate_keystrokes("enter");
        let want = (entered.to_owned(), landed..landed, false);
        assert_eq!(state(&window, &mut cx), want, "{note:?} at {from}");

        cx.simulate_keystrokes("cmd-z");
        let want = (note.to_owned(), undone..undone, false);
        assert_eq!(state(&window, &mut cx), want, "{note:?} at {from}");
    }
}

/// The parse before the edit would snap the new caret against old atoms, to 13.
#[gpui::test]
fn the_caret_lands_at_the_new_lines_text_start(cx: &mut TestAppContext) {
    let (window, mut cx) = editor(cx, "- a\n  b \n  c", 8);
    cx.simulate_keystrokes("enter");
    let want = ("- a\n  b\n  \n  c".to_owned(), 10..10, false);
    assert_eq!(state(&window, &mut cx), want);
}

/// A plain `↩` still merges with the typing around it.
#[gpui::test]
fn enter_on_a_paragraph_inserts_a_newline_in_the_typing_run(cx: &mut TestAppContext) {
    let (window, mut cx) = dispatching(cx, "");
    cx.simulate_input("ab");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("cd");
    assert_eq!(state(&window, &mut cx).0, "ab\ncd");
    cx.simulate_keystrokes("cmd-z");
    assert_eq!(state(&window, &mut cx).0, "");
}

/// A selection takes the plain key, even inside an item.
#[gpui::test]
fn enter_on_a_selection_replaces_it_with_a_newline(cx: &mut TestAppContext) {
    let (window, mut cx) = dispatching(cx, "- ab");
    cx.simulate_keystrokes("shift-left enter");
    assert_eq!(state(&window, &mut cx).0, "- a\n");
}

/// A write that skips `refresh` leaves the parse behind the text: the key edits nothing.
#[gpui::test]
fn enter_on_a_stale_parse_edits_nothing(cx: &mut TestAppContext) {
    let (window, mut cx) = dispatching(cx, "- a");
    window
        .update(&mut cx, |view, window, cx| {
            let buffer = view.buffer().clone();
            buffer.update(cx, |buffer, _| {
                buffer.transact(|txn| txn.replace(at(3)..at(3), "!"));
            });
            view.newline(&Newline, window, cx);
        })
        .unwrap();
    assert_eq!(state(&window, &mut cx).0, "- a!");
}

/// Each key reads the parse of the edit before it, with no frame between them.
#[gpui::test]
fn keys_in_a_row_each_read_the_last_edits_parse(cx: &mut TestAppContext) {
    for (note, keys, want) in [
        ("- a", "enter enter", "- a\n"),
        ("1. a", "enter b enter", "1. a\n2. b\n3. "),
    ] {
        let (window, mut cx) = dispatching(cx, note);
        cx.simulate_keystrokes(keys);
        assert_eq!(state(&window, &mut cx).0, want, "{note:?} {keys:?}");
    }
}

/// `tab` on the new empty item reads it as no item under `a` (D8); `enter` at the end of `a` then
/// continues the list, and the empty marker opens under the new item (owner decision of
/// 2026-11-28).
#[gpui::test]
fn enter_above_an_empty_marker_tab_left_continues_the_list(cx: &mut TestAppContext) {
    let (window, mut cx) = dispatching(cx, "- a");
    cx.simulate_keystrokes("enter tab");
    assert_eq!(state(&window, &mut cx).0, "- a\n  - ");

    cx.simulate_keystrokes("up end enter");
    let want = ("- a\n- \n  - ".to_owned(), 6..6, false);
    assert_eq!(state(&window, &mut cx), want);
}

/// The split would leave `9. a` under a paragraph it cannot interrupt: the judge refuses it, and
/// the key inserts the plain `\n` (list editing spec, D10, the held-heading regression).
#[gpui::test]
fn enter_where_the_judge_refuses_inserts_a_plain_newline(cx: &mut TestAppContext) {
    let (window, mut cx) = editor(cx, "10. a\n\t# h\n\t9. a", 8);
    cx.simulate_keystrokes("enter");
    let want = ("10. a\n\t#\n h\n\t9. a".to_owned(), 9..9, false);
    assert_eq!(state(&window, &mut cx), want);
}

/// A seed whose diff did not land would hand the next miss a parse of another text.
#[gpui::test]
fn an_edit_that_changes_nothing_drops_the_seed(cx: &mut TestAppContext) {
    let (window, mut cx) = editor(cx, "- a", 0);
    let buffer = window
        .update(&mut cx, |view, _, cx| {
            let buffer = view.buffer().clone();
            let base = buffer.read(cx).version();
            parses::seed(&buffer, base, (inkra_markdown::parse("- a\n- "), 6), cx);
            buffer
        })
        .unwrap();
    assert!(cx.update(|_, cx| parses::seeded(&buffer, cx)));
    cx.simulate_keystrokes("backspace");
    assert_eq!(state(&window, &mut cx).0, "- a");
    assert!(!cx.update(|_, cx| parses::seeded(&buffer, cx)));
}

/// A seed of another text, as long as the one the edit makes, would hand the miss a wrong parse.
#[gpui::test]
#[should_panic(expected = "a seed for another text")]
fn a_seed_of_another_text_fails_the_miss_that_takes_it(cx: &mut TestAppContext) {
    let (window, mut cx) = editor(cx, "- a", 3);
    window
        .update(&mut cx, |view, _, cx| {
            let buffer = view.buffer().clone();
            let base = buffer.read(cx).version();
            parses::seed(&buffer, base, (inkra_markdown::parse("# bc"), 4), cx);
        })
        .unwrap();
    cx.simulate_keystrokes("x");
}
