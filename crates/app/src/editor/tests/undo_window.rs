//! Input is stamped by the executor clock, so `advance_clock` drives `GROUP_INTERVAL`: a pause that
//! long splits an undo step, a shorter one does not.

use std::time::Duration;

use gpui::TestAppContext;
use inkra_text::GROUP_INTERVAL;

use super::{editor, state};

/// Each row: the note, the caret, and a gesture made twice; `None` keys type the text instead.
const GESTURES: [(&str, usize, Option<&str>, &str); 5] = [
    ("ab", 2, None, "x"),
    ("abcd", 4, Some("backspace"), ""),
    ("abcd", 0, Some("delete"), ""),
    ("ab", 2, Some("enter"), ""),
    ("ab", 2, Some("tab"), ""),
];

/// The text after the first gesture, and after `cmd-z` once the second came `pause` later.
fn undo_after_pause(cx: &mut TestAppContext, pause: Duration) -> Vec<(String, String)> {
    GESTURES
        .iter()
        .map(|&(note, caret, keys, text)| {
            let (window, mut cx) = editor(cx, note, caret);
            let gesture = |cx: &mut gpui::VisualTestContext| match keys {
                Some(keys) => cx.simulate_keystrokes(keys),
                None => cx.simulate_input(text),
            };
            gesture(&mut cx);
            let first = state(&window, &mut cx).0;
            cx.executor().advance_clock(pause);
            gesture(&mut cx);
            cx.simulate_keystrokes("cmd-z");
            (first, state(&window, &mut cx).0)
        })
        .collect()
}

#[gpui::test]
fn a_pause_of_group_interval_splits_the_undo_step(cx: &mut TestAppContext) {
    let (first, undone): (Vec<_>, Vec<_>) =
        undo_after_pause(cx, GROUP_INTERVAL).into_iter().unzip();
    assert_eq!(undone, first);
}

#[gpui::test]
fn a_shorter_pause_keeps_one_undo_step(cx: &mut TestAppContext) {
    let pause = GROUP_INTERVAL.saturating_sub(Duration::from_millis(1));
    for ((note, ..), (first, undone)) in GESTURES.iter().zip(undo_after_pause(cx, pause)) {
        assert_ne!(first, *note);
        assert_eq!(undone, *note);
    }
}
