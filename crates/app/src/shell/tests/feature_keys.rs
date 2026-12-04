//! What an off feature's keys do where a user types: the shell's key context no longer names the
//! feature, so its bindings match nothing (feature registry spec, D8).

use gpui::{Focusable, TestAppContext};

use super::features::{shell_with, switch};
use super::{editor, open, text_of};
use crate::feature::fakes::TYPED_CATALOG;
use crate::feature::{self, Registry};
use crate::settings::Switches;
use crate::test_support;

/// A binding left live would hold `z` as its chord's start and drop it once `x` ends the chord.
#[gpui::test]
fn an_off_feature_s_chord_types_into_the_editor(cx: &mut TestAppContext) {
    let (fs, window, mut visual) =
        shell_with(cx, Registry::new(&TYPED_CATALOG, &Switches::default()));
    visual.update(|_, cx| cx.bind_keys(feature::bindings(TYPED_CATALOG.manifests())));
    let notes = window
        .update(&mut visual, |shell, _, _| shell.notes.clone())
        .unwrap();
    let a = test_support::entry_id(&notes, &mut visual, "a");
    open(&window, &mut visual, a);
    switch(&fs, "typed_fake", false, &mut visual);
    let editor = editor(&window, &mut visual);
    window
        .update(&mut visual, |_, window, cx| {
            window.focus(&editor.focus_handle(cx), cx);
        })
        .unwrap();

    visual.simulate_keystrokes("z x");
    visual.run_until_parked();

    assert_eq!(text_of(&window, &mut visual, a), "alphazx");
}
