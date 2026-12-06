//! Every step a user can take leaves no end of the selection inside an atom of the text as it
//! stands: each key bound in the editor, a click, a drag, a search landing, a composition, a save
//! and a restore.

use std::cell::RefCell;
use std::collections::HashSet;

use gpui::{
    ClipboardItem, KeyContext, Keystroke, Modifiers, MouseButton, Pixels, Point, TestAppContext,
    VisualTestContext, point,
};
use inkra_text::Bias;
use proptest::prelude::*;
use proptest::sample::Index;
use proptest::test_runner::{Config, TestCaseError, TestRunner};

use super::super::{Handle, at, close, editor, state};
use crate::editor::ViewState;
use crate::keymap::key_bindings;
use crate::text_input::InputHost;

const TOKENS: &[&str] = &[
    "- ", "- [ ] ", "1. ", "> ", "  ", "    ", "\t", "a", "a  ", "\n", "\n- a", "\n\n", "```",
];

const KEYS: &[&str] = &[
    "left",
    "right",
    "shift-left",
    "shift-right",
    "backspace",
    "delete",
    "home",
    "end",
    "cmd-left",
    "cmd-right",
    "ctrl-a",
    "ctrl-e",
    "cmd-a",
    "up",
    "down",
    "shift-up",
    "shift-down",
    "cmd-up",
    "cmd-down",
    "enter",
    "x",
    "space",
    "tab",
    "shift-tab",
    "cmd-l",
    "cmd-c",
    "cmd-x",
    "cmd-v",
    "cmd-z",
    "cmd-shift-z",
    "cmd-enter",
    "cmd-shift-enter",
    "cmd-alt-enter",
];

/// A key bound in the editor later fails here until it joins the steps.
#[test]
fn every_key_bound_in_the_editor_is_a_step() {
    let focus = [KeyContext::parse("EditorView TextInput").unwrap()];
    let key = |keystroke: &Keystroke| (keystroke.key.clone(), keystroke.modifiers);
    let steps: HashSet<_> = KEYS
        .iter()
        .map(|source| key(&Keystroke::parse(source).unwrap()))
        .collect();
    let missing: Vec<_> = key_bindings()
        .iter()
        .filter(|binding| {
            binding
                .predicate()
                .is_some_and(|predicate| predicate.depth_of(&focus).is_some())
        })
        .flat_map(|binding| {
            binding
                .keystrokes()
                .iter()
                .map(|stroke| key(stroke.inner()))
        })
        .filter(|bound| !steps.contains(bound))
        .collect();
    assert!(missing.is_empty(), "not a step: {missing:?}");
}

/// What follows a key: a view saved or restored as a tab switch or back and forward do, or a step
/// no key takes. A point is a fraction of the drawn text's width and height.
#[derive(Clone, Copy, Debug)]
enum Then {
    Nothing,
    Save,
    Restore,
    Click(f32, f32, bool),
    Drag(f32, f32, f32, f32),
    Land(Index, Index),
    Compose,
}

fn then() -> impl Strategy<Value = Then> {
    let index = any::<Index>;
    let fraction = || 0.0f32..=1.0;
    prop_oneof![
        8 => Just(Then::Nothing),
        2 => Just(Then::Save),
        2 => Just(Then::Restore),
        2 => (fraction(), fraction(), any::<bool>()).prop_map(|(x, y, shift)| Then::Click(x, y, shift)),
        1 => (fraction(), fraction(), fraction(), fraction()).prop_map(|(x, y, to_x, to_y)| Then::Drag(x, y, to_x, to_y)),
        1 => (index(), index()).prop_map(|(from, to)| Then::Land(from, to)),
        1 => Just(Then::Compose),
    ]
}

/// The window point at fractions `x` and `y` of the drawn text.
fn point_at(window: &Handle, cx: &mut VisualTestContext, x: f32, y: f32) -> Point<Pixels> {
    window
        .update(cx, |view, _, _| {
            let bounds = view.text_bounds().unwrap();
            let height = view.input.last_layout().unwrap().height();
            bounds.origin + point(bounds.size.width * x, height * y)
        })
        .unwrap()
}

fn take(window: &Handle, cx: &mut VisualTestContext, then: Then, saved: &mut ViewState) {
    match then {
        Then::Nothing => {}
        Then::Save => {
            *saved = window
                .update(cx, |view, _, cx| view.view_state(cx))
                .unwrap();
        }
        Then::Restore => window
            .update(cx, |view, _, cx| view.restore(saved.clone(), cx))
            .unwrap(),
        Then::Click(x, y, shift) => {
            let modifiers = if shift {
                Modifiers::shift()
            } else {
                Modifiers::none()
            };
            let spot = point_at(window, cx, x, y);
            cx.simulate_click(spot, modifiers);
        }
        Then::Drag(x, y, to_x, to_y) => {
            let (from, to) = (point_at(window, cx, x, y), point_at(window, cx, to_x, to_y));
            cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
            cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
            cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
        }
        Then::Land(from, to) => window
            .update(cx, |view, window, cx| {
                let len = view.buffer().read(cx).len().get() + 1;
                let (from, to) = (from.index(len), to.index(len));
                view.select_range(at(from.min(to))..at(from.max(to)), window, cx);
            })
            .unwrap(),
        Then::Compose => window
            .update(cx, |view, window, cx| {
                view.replace_and_mark_text_in_range(None, "か", Some(0..1), window, cx);
            })
            .unwrap(),
    }
}

/// After every step, neither end of the selection lies inside an atom of the text as it stands.
fn check(
    cx: &mut TestAppContext,
    text: &str,
    caret: usize,
    keys: &[&str],
    thens: &[Then],
) -> Result<(), TestCaseError> {
    let (window, mut cx) = editor(cx, text, caret);
    cx.write_to_clipboard(ClipboardItem::new_string("\n- c\n  ".to_owned()));
    let mut saved = window
        .update(&mut cx, |view, _, cx| view.view_state(cx))
        .unwrap();
    for (key, &then) in keys.iter().zip(thens) {
        cx.simulate_keystrokes(key);
        take(&window, &mut cx, then, &mut saved);
        let (text, selection, _) = state(&window, &mut cx);
        let markdown = inkra_markdown::parse(&text);
        for end in [selection.start, selection.end] {
            let rests = markdown.snap(at(end), Bias::Left) == at(end);
            prop_assert!(rests, "{text:?}: {selection:?} after {key} then {then:?}");
        }
    }
    close(&mut cx);
    Ok(())
}

#[gpui::test]
fn no_step_leaves_an_end_of_the_selection_inside_an_atom(cx: &mut TestAppContext) {
    let cx = RefCell::new(cx);
    let config = Config {
        cases: 512,
        source_file: Some(file!()),
        ..Config::default()
    };
    let text = prop::collection::vec(prop::sample::select(TOKENS), 0..12)
        .prop_map(|tokens| tokens.concat());
    let keys = prop::collection::vec(prop::sample::select(KEYS), 1..10);
    let thens = prop::collection::vec(then(), 9);
    let strategy = (text, any::<Index>(), keys, thens);
    let result = TestRunner::new(config).run(&strategy, |(text, caret, keys, thens)| {
        check(
            &mut cx.borrow_mut(),
            &text,
            caret.index(text.len() + 1),
            &keys,
            &thens,
        )
    });
    if let Err(failure) = result {
        panic!("{failure}");
    }
}
