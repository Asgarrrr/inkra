//! A modal belongs to the feature that opened it: switching that feature off closes it, and
//! switching another off leaves it (feature registry spec, D9).

use gpui::{TestAppContext, VisualTestContext, WindowHandle};

use super::features::{shell_with, switch};
use super::theme_picker::theme_picker;
use crate::command_palette::CommandPaletteDelegate;
use crate::feature::Registry;
use crate::feature::fakes::wiring::{PICK_CATALOG, PickFake};
use crate::picker::letters::Letters;
use crate::settings::Switches;
use crate::shell::AppShell;
use crate::theme::picker::SelectTheme;

/// Whether the modal showing is the pick fake's picker, and whether it is the palette.
fn showing(window: WindowHandle<AppShell>, cx: &mut VisualTestContext) -> (bool, bool) {
    window
        .update(cx, |shell, _, _| {
            (
                shell.modal_is::<Letters<1>>(),
                shell.modal_is::<CommandPaletteDelegate>(),
            )
        })
        .unwrap()
}

#[gpui::test]
fn switching_a_feature_off_closes_only_the_modal_it_opened(cx: &mut TestAppContext) {
    let (fs, window, mut visual) =
        shell_with(cx, Registry::new(&PICK_CATALOG, &Switches::default()));
    visual.dispatch_action(PickFake);
    visual.run_until_parked();
    assert_eq!(showing(window, &mut visual), (true, false));

    switch(&fs, "ping_fake", false, &mut visual);
    assert_eq!(
        showing(window, &mut visual),
        (true, false),
        "another feature's"
    );

    switch(&fs, "pick_fake", false, &mut visual);
    assert_eq!(showing(window, &mut visual), (false, false));
}

#[gpui::test]
fn a_modal_that_replaces_a_features_modal_is_not_the_features(cx: &mut TestAppContext) {
    let (fs, window, mut visual) =
        shell_with(cx, Registry::new(&PICK_CATALOG, &Switches::default()));
    visual.dispatch_action(PickFake);
    visual.run_until_parked();
    visual.dispatch_action(SelectTheme);
    visual.run_until_parked();
    assert!(theme_picker(window, &mut visual).is_some());

    switch(&fs, "pick_fake", false, &mut visual);
    assert!(theme_picker(window, &mut visual).is_some());
}

#[gpui::test]
fn switching_a_feature_off_leaves_a_core_modal_open(cx: &mut TestAppContext) {
    let (fs, window, mut visual) =
        shell_with(cx, Registry::new(&PICK_CATALOG, &Switches::default()));
    visual.simulate_keystrokes("cmd-shift-p");
    visual.run_until_parked();
    assert_eq!(showing(window, &mut visual), (false, true));

    switch(&fs, "pick_fake", false, &mut visual);
    assert_eq!(showing(window, &mut visual), (false, true));
}
