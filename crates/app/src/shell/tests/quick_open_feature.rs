//! Quick open as a feature: its key and palette entry follow the switch, and off closes its picker
//! (feature registry spec, D8, D9).

use gpui::{Focusable, Keystroke, TestAppContext, VisualTestContext, WindowHandle};

use super::features::{palette_lists, shell_with, switch};
use super::{ab_focused, editor, open, tab_files};
use crate::feature::Registry;
use crate::quick_open::QuickOpenDelegate;
use crate::shell::AppShell;

fn quick_open_shown(window: WindowHandle<AppShell>, cx: &mut VisualTestContext) -> bool {
    window
        .update(cx, |shell, _, _| shell.modal_is::<QuickOpenDelegate>())
        .unwrap()
}

#[gpui::test]
fn quick_open_on_off_on_by_keystroke(cx: &mut TestAppContext) {
    let (fs, window, mut visual) = shell_with(cx, Registry::default());
    visual.simulate_keystrokes("cmd-p");
    assert!(quick_open_shown(window, &mut visual));
    visual.simulate_keystrokes("cmd-p");

    switch(&fs, "quick_open", false, &mut visual);
    visual.simulate_keystrokes("cmd-p");
    assert!(!quick_open_shown(window, &mut visual));
    assert!(!palette_lists("Quick open", window, &mut visual));

    switch(&fs, "quick_open", true, &mut visual);
    visual.simulate_keystrokes("cmd-p");
    assert!(quick_open_shown(window, &mut visual));
}

#[gpui::test]
fn disabling_quick_open_closes_its_picker_mid_query(cx: &mut TestAppContext) {
    let (fs, window, mut visual, a, _b) = ab_focused(cx);
    open(&window, &mut visual, a);
    let editor = editor(&window, &mut visual);
    window
        .update(&mut visual, |_, window, cx| {
            window.focus(&editor.focus_handle(cx), cx);
        })
        .unwrap();
    visual.simulate_keystrokes("cmd-p");
    let picker = window
        .update(&mut visual, |shell, _, _| {
            shell.modal_picker::<QuickOpenDelegate>()
        })
        .unwrap()
        .expect("quick open is open")
        .downgrade();
    // An excerpt read of the match, if one starts, stays outstanding across the switch.
    let excerpt = fs.block_load("/vault/b.md");

    visual.dispatch_keystroke(window.into(), Keystroke::parse("b").unwrap());
    switch(&fs, "quick_open", false, &mut visual);
    excerpt.release();
    visual.run_until_parked();

    let (modal, editor_focused) = window
        .update(&mut visual, |shell, window, cx| {
            (
                shell.modal.is_some(),
                editor.focus_handle(cx).is_focused(window),
            )
        })
        .unwrap();
    assert!(!modal);
    assert!(editor_focused, "focus is back on the editor it left");
    assert!(picker.upgrade().is_none(), "nothing holds the picker");
    assert_eq!(tab_files(&window, &mut visual), (vec![Some(a)], 0));
}
