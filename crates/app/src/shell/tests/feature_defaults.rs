//! A feature off by default: off until its vault's settings switch it on (feature registry spec,
//! B4, D7).

use gpui::{TestAppContext, VisualTestContext, WindowHandle};

use super::features::{SETTINGS, shell_with, switch};
use crate::feature::Registry;
use crate::feature::fakes::late::{LATE_CATALOG, LATE_FAKE_VIEW};
use crate::settings::Switches;
use crate::shell::AppShell;

/// Whether the key context names the late fake, and whether a tab holds its pane.
fn late_state(window: WindowHandle<AppShell>, cx: &mut VisualTestContext) -> (bool, bool) {
    window
        .update(cx, |shell, _, _| {
            (
                shell.key_context().contains("late_fake"),
                shell.tab_of(LATE_FAKE_VIEW).is_some(),
            )
        })
        .unwrap()
}

#[gpui::test]
fn a_feature_off_by_default_stays_off_until_its_switch_says_on(cx: &mut TestAppContext) {
    let (fs, window, mut visual) =
        shell_with(cx, Registry::new(&LATE_CATALOG, &Switches::default()));
    assert_eq!(late_state(window, &mut visual), (false, false));

    switch(&fs, "late_fake", true, &mut visual);

    assert_eq!(late_state(window, &mut visual), (true, true));
}

/// A settings file that names no feature leaves each at its default, as at launch.
#[gpui::test]
fn a_settings_file_without_its_key_leaves_a_feature_off_by_default_off(cx: &mut TestAppContext) {
    let (fs, window, mut visual) =
        shell_with(cx, Registry::new(&LATE_CATALOG, &Switches::default()));

    fs.insert_file(SETTINGS, r#"{"features":{}}"#);
    visual.run_until_parked();

    assert_eq!(late_state(window, &mut visual), (false, false));
}
