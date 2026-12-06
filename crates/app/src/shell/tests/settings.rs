//! `settings.json` read under one rule: what does not read keeps what was adopted (themes spec, Data flow).

use std::io::ErrorKind;
use std::path::Path;
use std::sync::Arc;

use gpui::{TestAppContext, VisualTestContext, WindowHandle};

use super::features::shell_with;
use super::notices::notice;
use super::session_writes::wait;
use super::tab_bar::click;
use super::{ab_focused, open};
use crate::feature::fakes::late::LATE_CATALOG;
use crate::feature::{Registry, fakes};
use crate::settings::{self, Switches};
use crate::shell::AppShell;
use crate::theme;
use crate::vault::AUTOSAVE_DELAY;

const SETTINGS: &str = "/vault/.inkra/settings.json";

/// (ping named, follows the system theme, code blocks wrap)
fn adopted(window: WindowHandle<AppShell>, cx: &mut VisualTestContext) -> (bool, bool, bool) {
    let ping = window
        .update(cx, |shell, _, _| shell.key_context().contains("ping_fake"))
        .unwrap();
    let (system, wrap) =
        cx.update(|_, cx| (theme::follows_system(cx), settings::code_block_wrap(cx)));
    (ping, system, wrap)
}

#[gpui::test]
fn a_broken_settings_file_keeps_every_setting(cx: &mut TestAppContext) {
    let (fs, window, mut visual) =
        shell_with(cx, Registry::new(&fakes::CATALOG, &Switches::default()));
    fs.insert_file(
        SETTINGS,
        r#"{"theme":"Flexoki Dark","code_block_wrap":true,"features":{"ping_fake":false}}"#,
    );
    visual.run_until_parked();
    let before = adopted(window, &mut visual);
    assert_eq!(before, (false, false, true), "the valid file is adopted");
    let theme = visual.update(|_, cx| theme::current(cx).clone());

    fs.insert_file(SETTINGS, "{");
    visual.run_until_parked();

    assert_eq!(adopted(window, &mut visual), before);
    assert!(Arc::ptr_eq(
        &visual.update(|_, cx| theme::current(cx).clone()),
        &theme
    ));
    let notice = notice(&window, &mut visual).expect("a notice");
    assert!(
        notice.starts_with(".inkra/settings.json: line 1:"),
        "{notice}"
    );
}

/// (the pane fake has a tab, follows the system theme, code blocks wrap)
fn with_pane(window: WindowHandle<AppShell>, cx: &mut VisualTestContext) -> (bool, bool, bool) {
    let tab = window
        .update(cx, |shell, _, _| {
            shell.tab_of(fakes::PANE_FAKE_VIEW).is_some()
        })
        .unwrap();
    let (_, system, wrap) = adopted(window, cx);
    (tab, system, wrap)
}

/// A removed file is a missing one: it reads as the base, silently, so nothing changes.
#[gpui::test]
fn a_removed_file_keeps_every_setting_until_an_empty_one(cx: &mut TestAppContext) {
    let (fs, window, mut visual) = shell_with(
        cx,
        Registry::new(&fakes::PANE_CATALOG, &Switches::default()),
    );
    fs.insert_file(
        SETTINGS,
        r#"{"theme":"Flexoki Dark","code_block_wrap":true,"features":{"pane_fake":false}}"#,
    );
    visual.run_until_parked();
    let before = with_pane(window, &mut visual);
    assert_eq!(before, (false, false, true), "the file is adopted");

    fs.remove(Path::new(SETTINGS));
    visual.run_until_parked();
    assert_eq!(with_pane(window, &mut visual), before);
    assert_eq!(notice(&window, &mut visual), None);

    fs.insert_file(SETTINGS, "{}");
    visual.run_until_parked();
    assert_eq!(with_pane(window, &mut visual), (true, true, false));
}

/// A bad value read again leaves its one notice, never a second beside it.
#[gpui::test]
fn a_bad_value_read_twice_shows_one_notice(cx: &mut TestAppContext) {
    let (fs, window, mut visual) =
        shell_with(cx, Registry::new(&fakes::CATALOG, &Switches::default()));
    fs.insert_file(SETTINGS, r#"{"code_block_wrap":3}"#);
    visual.run_until_parked();
    let first = notice(&window, &mut visual).expect("a notice");
    assert_eq!(first.matches("code_block_wrap").count(), 1, "{first}");

    fs.insert_file(SETTINGS, r#"{"code_block_wrap":3,"theme":"Flexoki Dark"}"#);
    visual.run_until_parked();
    fs.insert_file(SETTINGS, r#"{"code_block_wrap":3,"theme":"Flexoki Light"}"#);
    visual.run_until_parked();

    assert_eq!(notice(&window, &mut visual), Some(first));
}

const OTHER: &str = "/vault/.inkra/notes.txt";

/// A reload speaks only of faults the last read did not have (themes spec, Errors).
#[gpui::test]
fn a_dismissed_fault_stays_dismissed_when_another_config_file_changes(cx: &mut TestAppContext) {
    let (fs, window, mut visual) =
        shell_with(cx, Registry::new(&fakes::CATALOG, &Switches::default()));
    fs.insert_file(SETTINGS, r#"{"code_block_wrap":3}"#);
    visual.run_until_parked();
    assert!(notice(&window, &mut visual).is_some());
    click(&mut visual, "notice-dismiss");

    fs.insert_file(OTHER, "a note to self");
    visual.run_until_parked();

    assert_eq!(notice(&window, &mut visual), None);
}

#[gpui::test]
fn a_save_failure_stays_when_another_config_file_changes(cx: &mut TestAppContext) {
    let (fs, window, mut visual, a, _b) = ab_focused(cx);
    fs.insert_file(SETTINGS, r#"{"code_block_wrap":3}"#);
    visual.run_until_parked();
    fs.make_unwritable("/vault/a.md");
    open(&window, &mut visual, a);
    visual.simulate_input("x");
    wait(&mut visual, AUTOSAVE_DELAY);
    let failed = notice(&window, &mut visual).expect("a notice");
    assert!(failed.starts_with("Couldn't save"), "{failed}");

    fs.insert_file(OTHER, "a note to self");
    visual.run_until_parked();

    assert_eq!(notice(&window, &mut visual), Some(failed));
}

#[gpui::test]
fn a_fault_fixed_then_broken_again_speaks_again(cx: &mut TestAppContext) {
    let (fs, window, mut visual) =
        shell_with(cx, Registry::new(&fakes::CATALOG, &Switches::default()));
    fs.insert_file(SETTINGS, r#"{"code_block_wrap":3}"#);
    visual.run_until_parked();
    let fault = notice(&window, &mut visual).expect("a notice");
    click(&mut visual, "notice-dismiss");
    fs.insert_file(SETTINGS, r#"{"code_block_wrap":true}"#);
    visual.run_until_parked();

    fs.insert_file(SETTINGS, r#"{"code_block_wrap":3}"#);
    visual.run_until_parked();

    assert_eq!(notice(&window, &mut visual), Some(fault));
}

const THEME_FAULT: &str = r#".inkra/settings.json: "theme" is not a name"#;
const WRAP_FAULT: &str = r#".inkra/settings.json: "code_block_wrap" is not true or false"#;

/// The banner holds one fault; a dismiss shows the next (themes spec, Errors).
#[gpui::test]
fn two_faults_of_one_read_show_one_at_a_time(cx: &mut TestAppContext) {
    let (fs, window, mut visual) =
        shell_with(cx, Registry::new(&fakes::CATALOG, &Switches::default()));
    fs.insert_file(SETTINGS, r#"{"theme":3,"code_block_wrap":3}"#);
    visual.run_until_parked();
    assert_eq!(notice(&window, &mut visual).as_deref(), Some(THEME_FAULT));

    click(&mut visual, "notice-dismiss");
    assert_eq!(notice(&window, &mut visual).as_deref(), Some(WRAP_FAULT));

    click(&mut visual, "notice-dismiss");
    assert_eq!(notice(&window, &mut visual), None);
}

#[gpui::test]
fn the_next_fault_shows_when_the_shown_one_is_fixed(cx: &mut TestAppContext) {
    let (fs, window, mut visual) =
        shell_with(cx, Registry::new(&fakes::CATALOG, &Switches::default()));
    fs.insert_file(SETTINGS, r#"{"theme":3,"code_block_wrap":3}"#);
    visual.run_until_parked();

    fs.insert_file(SETTINGS, r#"{"code_block_wrap":3}"#);
    visual.run_until_parked();

    assert_eq!(notice(&window, &mut visual).as_deref(), Some(WRAP_FAULT));
}

#[gpui::test]
fn a_waiting_fault_fixed_before_its_turn_never_shows(cx: &mut TestAppContext) {
    let (fs, window, mut visual) =
        shell_with(cx, Registry::new(&fakes::CATALOG, &Switches::default()));
    fs.insert_file(SETTINGS, r#"{"theme":3,"code_block_wrap":3}"#);
    visual.run_until_parked();
    fs.insert_file(SETTINGS, r#"{"theme":3}"#);
    visual.run_until_parked();

    click(&mut visual, "notice-dismiss");

    assert_eq!(notice(&window, &mut visual), None);
}

#[gpui::test]
fn a_reload_that_fixes_nothing_keeps_the_shown_fault_and_the_waiting_one(cx: &mut TestAppContext) {
    let (fs, window, mut visual) =
        shell_with(cx, Registry::new(&fakes::CATALOG, &Switches::default()));
    fs.insert_file(SETTINGS, r#"{"theme":3,"code_block_wrap":3}"#);
    visual.run_until_parked();

    fs.insert_file(OTHER, "a note to self");
    visual.run_until_parked();
    assert_eq!(notice(&window, &mut visual).as_deref(), Some(THEME_FAULT));

    click(&mut visual, "notice-dismiss");
    assert_eq!(notice(&window, &mut visual).as_deref(), Some(WRAP_FAULT));
}

/// The banner's text is no settings fault, so a reload cannot have fixed it.
#[gpui::test]
fn a_save_failure_stays_over_a_waiting_fault_when_config_changes(cx: &mut TestAppContext) {
    let (fs, window, mut visual, a, _b) = ab_focused(cx);
    fs.insert_file(SETTINGS, r#"{"theme":3,"code_block_wrap":3}"#);
    visual.run_until_parked();
    fs.make_unwritable("/vault/a.md");
    open(&window, &mut visual, a);
    visual.simulate_input("x");
    wait(&mut visual, AUTOSAVE_DELAY);
    let failed = notice(&window, &mut visual).expect("a notice");
    assert!(failed.starts_with("Couldn't save"), "{failed}");

    fs.insert_file(OTHER, "a note to self");
    visual.run_until_parked();

    assert_eq!(notice(&window, &mut visual), Some(failed));
}

#[gpui::test]
fn a_waiting_fault_shows_when_a_landed_save_clears_the_banner(cx: &mut TestAppContext) {
    let (fs, window, mut visual, a, _b) = ab_focused(cx);
    fs.insert_file(SETTINGS, r#"{"theme":3,"code_block_wrap":3}"#);
    visual.run_until_parked();
    fs.fail_next_saves("/vault/a.md", 1, ErrorKind::PermissionDenied);
    open(&window, &mut visual, a);
    visual.simulate_input("x");
    wait(&mut visual, AUTOSAVE_DELAY);
    let failed = notice(&window, &mut visual).expect("a notice");
    assert!(failed.starts_with("Couldn't save"), "{failed}");

    visual.simulate_input("y");
    wait(&mut visual, AUTOSAVE_DELAY);

    assert_eq!(notice(&window, &mut visual).as_deref(), Some(WRAP_FAULT));
}

#[gpui::test]
fn a_fixed_fault_with_none_waiting_closes_its_banner(cx: &mut TestAppContext) {
    let (fs, window, mut visual) =
        shell_with(cx, Registry::new(&fakes::CATALOG, &Switches::default()));
    fs.insert_file(SETTINGS, r#"{"theme":3}"#);
    visual.run_until_parked();
    assert_eq!(notice(&window, &mut visual).as_deref(), Some(THEME_FAULT));

    fs.insert_file(SETTINGS, "{}");
    visual.run_until_parked();

    assert_eq!(notice(&window, &mut visual), None);
}

/// Two keys that share a long start are two faults: equal text is the same fault (themes spec, Errors).
#[gpui::test]
fn a_long_switch_typed_after_another_with_its_start_is_told(cx: &mut TestAppContext) {
    let (fs, window, mut visual) =
        shell_with(cx, Registry::new(&fakes::CATALOG, &Switches::default()));
    fs.insert_file(
        SETTINGS,
        r#"{"features":{"a_very_long_feature_name_one":false}}"#,
    );
    visual.run_until_parked();
    click(&mut visual, "notice-dismiss");

    fs.insert_file(
        SETTINGS,
        r#"{"features":{"a_very_long_feature_name_two":false}}"#,
    );
    visual.run_until_parked();

    assert_eq!(
        notice(&window, &mut visual).as_deref(),
        Some(r#".inkra/settings.json: "features.a_very_long_feature_name_two" names no feature"#)
    );
}

/// A typo reads as a boolean, so only the catalog can tell it names nothing (feature registry spec, D7).
#[gpui::test]
fn a_switch_that_names_no_feature_is_told(cx: &mut TestAppContext) {
    let (fs, window, mut visual) =
        shell_with(cx, Registry::new(&fakes::CATALOG, &Switches::default()));
    fs.insert_file(SETTINGS, r#"{"features":{"ping_fak":false}}"#);
    visual.run_until_parked();

    let told = notice(&window, &mut visual).expect("a notice");
    assert!(told.contains(r#""features.ping_fak""#), "{told}");
    assert!(adopted(window, &mut visual).0, "ping keeps its default");
}

#[gpui::test]
fn a_switch_on_a_core_item_is_told(cx: &mut TestAppContext) {
    let (fs, window, mut visual) = shell_with(cx, Registry::default());
    fs.insert_file(SETTINGS, r#"{"features":{"files":false}}"#);
    visual.run_until_parked();

    let told = notice(&window, &mut visual).expect("a notice");
    assert!(told.contains(r#""features.files""#), "{told}");
}

#[gpui::test]
fn an_unknown_switch_read_again_is_told_once(cx: &mut TestAppContext) {
    let (fs, window, mut visual) =
        shell_with(cx, Registry::new(&fakes::CATALOG, &Switches::default()));
    fs.insert_file(SETTINGS, r#"{"features":{"ping_fak":false}}"#);
    visual.run_until_parked();
    assert!(notice(&window, &mut visual).is_some());
    click(&mut visual, "notice-dismiss");

    fs.insert_file(
        SETTINGS,
        r#"{"features":{"ping_fak":false},"code_block_wrap":true}"#,
    );
    visual.run_until_parked();
    assert!(adopted(window, &mut visual).2, "the reload landed");
    fs.insert_file(
        SETTINGS,
        r#"{"features":{"ping_fak":false},"code_block_wrap":false}"#,
    );
    visual.run_until_parked();

    assert!(!adopted(window, &mut visual).2, "the reload landed");
    assert_eq!(notice(&window, &mut visual), None);
}

#[gpui::test]
fn an_unknown_switch_fixed_then_typed_again_speaks_again(cx: &mut TestAppContext) {
    let (fs, window, mut visual) =
        shell_with(cx, Registry::new(&fakes::CATALOG, &Switches::default()));
    fs.insert_file(SETTINGS, r#"{"features":{"ping_fak":false}}"#);
    visual.run_until_parked();
    let fault = notice(&window, &mut visual).expect("a notice");
    click(&mut visual, "notice-dismiss");
    fs.insert_file(SETTINGS, r#"{"features":{"ping_fake":false}}"#);
    visual.run_until_parked();

    fs.insert_file(SETTINGS, r#"{"features":{"ping_fak":false}}"#);
    visual.run_until_parked();

    assert_eq!(notice(&window, &mut visual), Some(fault));
}

/// `late_fake` is off by default: the catalog, not what is on, decides what a switch may name.
#[gpui::test]
fn a_switch_on_a_declared_feature_is_not_told(cx: &mut TestAppContext) {
    let (fs, window, mut visual) =
        shell_with(cx, Registry::new(&LATE_CATALOG, &Switches::default()));
    for on in [true, false] {
        fs.insert_file(SETTINGS, format!(r#"{{"features":{{"late_fake":{on}}}}}"#));
        visual.run_until_parked();
        assert_eq!(notice(&window, &mut visual), None, "late_fake: {on}");
    }
}
