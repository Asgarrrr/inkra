//! A vault's theme at launch and on reload: its notice, its file's edits, the echo.

use std::path::Path;
use std::sync::Arc;

use futures::executor::block_on;
use gpui::{TestAppContext, VisualTestContext, WindowHandle};
use inkra_vault::Fs;
use inkra_vault::mem_fs::MemFs;

use super::notices::notice;
use super::open_vault;
use super::tab_bar::click;
use crate::settings::{Loaded, Settings, load};
use crate::shell::AppShell;
use crate::theme::{self, Appearance, Theme, builtin};

pub(super) const SETTINGS: &str = "/vault/.inkra/settings.json";
pub(super) const SOLAR: &str = "/vault/.inkra/themes/solar.json";

#[gpui::test]
fn a_missing_theme_shows_a_notice(cx: &mut TestAppContext) {
    let fs = Arc::new(MemFs::new());
    fs.insert_file("/vault/a.md", "alpha");
    fs.insert_file(SETTINGS, r#"{"theme":"Gone"}"#);
    let (window, _sidebar, _notes) = open_vault(cx, Arc::clone(&fs) as Arc<dyn Fs>);

    let loaded = launch_load(&fs);
    let notice = window
        .update(cx, |shell, window, cx| {
            shell.adopt_settings(loaded, window, cx);
            shell.notice.as_ref().map(|notice| notice.text.to_string())
        })
        .unwrap();
    assert_eq!(notice.as_deref(), Some(r#"theme "Gone" not found"#));
}

/// The settings as the launch reads them.
pub(super) fn launch_load(fs: &MemFs) -> Loaded {
    block_on(load(fs, Path::new("/vault"), &Settings::default()))
}

pub(super) fn solar(accent: &str) -> String {
    format!(r#"{{"appearance":"dark","colors":{{"accent":"{accent}"}}}}"#)
}

/// A vault launched on `solar`, as `bootstrap` adopts it.
fn open_solar(cx: &mut TestAppContext) -> (Arc<MemFs>, WindowHandle<AppShell>) {
    let fs = Arc::new(MemFs::new());
    fs.insert_file("/vault/a.md", "alpha");
    fs.insert_file(SETTINGS, r#"{"theme":"solar"}"#);
    fs.insert_file(SOLAR, solar("#111111"));
    let (window, _sidebar, _notes) = open_vault(cx, Arc::clone(&fs) as Arc<dyn Fs>);
    let loaded = launch_load(&fs);
    window
        .update(cx, |shell, window, cx| {
            shell.adopt_settings(loaded, window, cx);
        })
        .unwrap();
    cx.run_until_parked();
    (fs, window)
}

pub(super) fn current(cx: &mut TestAppContext) -> Arc<Theme> {
    cx.update(|cx| theme::current(cx).clone())
}

#[gpui::test]
fn an_edit_to_the_active_theme_reloads_it(cx: &mut TestAppContext) {
    let (fs, _window) = open_solar(cx);
    let before = current(cx);

    fs.insert_file(SOLAR, solar("#222222"));
    cx.run_until_parked();

    let edited = launch_load(&fs).settings.theme.theme.expect("solar");
    assert_ne!(*edited, *before);
    assert_eq!(*current(cx), *edited);
}

#[gpui::test]
fn an_identical_echo_keeps_the_theme(cx: &mut TestAppContext) {
    let (fs, _window) = open_solar(cx);
    let before = current(cx);
    let loads = fs.reads(Path::new(SOLAR));

    fs.insert_file(SOLAR, solar("#111111"));
    cx.run_until_parked();

    assert_eq!(fs.reads(Path::new(SOLAR)), loads + 1, "the echo reloads");
    assert!(Arc::ptr_eq(&current(cx), &before));
}

#[gpui::test]
fn an_edit_to_another_theme_reloads_and_changes_nothing(cx: &mut TestAppContext) {
    let (fs, _window) = open_solar(cx);
    let before = current(cx);
    let loads = fs.reads(Path::new(SETTINGS));

    fs.insert_file("/vault/.inkra/themes/other.json", solar("#333333"));
    cx.run_until_parked();

    assert_eq!(fs.reads(Path::new(SETTINGS)), loads + 1);
    assert!(Arc::ptr_eq(&current(cx), &before));
}

#[gpui::test]
fn a_half_typed_theme_name_keeps_the_theme(cx: &mut TestAppContext) {
    let (fs, window) = open_solar(cx);
    let before = current(cx);

    fs.insert_file(SETTINGS, r#"{"theme":"Flexo"}"#);
    cx.run_until_parked();

    assert!(Arc::ptr_eq(&current(cx), &before));
    let notice = window
        .update(cx, |shell, _, _| {
            shell.notice.as_ref().map(|notice| notice.text.to_string())
        })
        .unwrap();
    assert_eq!(notice.as_deref(), Some(r#"theme "Flexo" not found"#));
}

fn solar_skipping(keys: &[&str]) -> String {
    let colors: Vec<String> = keys
        .iter()
        .map(|key| format!(r##""{key}":"#123""##))
        .collect();
    format!(
        r#"{{"appearance":"dark","colors":{{{}}}}}"#,
        colors.join(",")
    )
}

/// The shown notice, then dismissed, as the notice's button does.
fn take_notice(window: WindowHandle<AppShell>, cx: &mut TestAppContext) -> Option<String> {
    window
        .update(cx, |shell, _, _| {
            shell.notice.take().map(|notice| notice.text.to_string())
        })
        .unwrap()
}

/// One notice per skipped key: a key read again is not told again (themes spec, Errors).
#[gpui::test]
fn a_newly_skipped_key_is_told_alone(cx: &mut TestAppContext) {
    let (fs, window) = open_solar(cx);
    fs.insert_file(SOLAR, solar_skipping(&["aaa"]));
    cx.run_until_parked();
    assert_eq!(
        take_notice(window, cx).as_deref(),
        Some(r#"theme "solar.json": skipped "aaa""#)
    );

    fs.insert_file(SOLAR, solar_skipping(&["aaa", "bbb"]));
    cx.run_until_parked();
    assert_eq!(
        take_notice(window, cx).as_deref(),
        Some(r#"theme "solar.json": skipped "bbb""#)
    );
}

#[gpui::test]
fn a_fixed_key_is_not_told_for_the_one_still_skipped(cx: &mut TestAppContext) {
    let (fs, window) = open_solar(cx);
    fs.insert_file(SOLAR, solar_skipping(&["aaa", "bbb"]));
    cx.run_until_parked();
    assert!(take_notice(window, cx).is_some());

    fs.insert_file(SOLAR, solar_skipping(&["aaa"]));
    cx.run_until_parked();

    assert_eq!(take_notice(window, cx), None);
}

#[gpui::test]
fn two_keys_skipped_at_once_are_told_one_after_the_other(cx: &mut TestAppContext) {
    let (fs, window) = open_solar(cx);

    fs.insert_file(SOLAR, solar_skipping(&["aaa", "bbb"]));
    cx.run_until_parked();

    let mut visual = VisualTestContext::from_window(window.into(), cx);
    assert_eq!(
        notice(&window, &mut visual).as_deref(),
        Some(r#"theme "solar.json": skipped "aaa""#)
    );
    click(&mut visual, "notice-dismiss");
    assert_eq!(
        notice(&window, &mut visual).as_deref(),
        Some(r#"theme "solar.json": skipped "bbb""#)
    );
}

#[gpui::test]
fn a_half_saved_theme_file_keeps_its_colours(cx: &mut TestAppContext) {
    let (fs, _window) = open_solar(cx);
    let before = current(cx);

    fs.insert_file(SOLAR, r#"{"appearance":"da"#);
    cx.run_until_parked();

    assert!(Arc::ptr_eq(&current(cx), &before));
}

#[gpui::test]
fn a_theme_file_created_after_its_name_applies(cx: &mut TestAppContext) {
    let (fs, _window) = open_solar(cx);

    fs.insert_file(SETTINGS, r#"{"theme":"new"}"#);
    cx.run_until_parked();
    fs.insert_file("/vault/.inkra/themes/new.json", solar("#444444"));
    cx.run_until_parked();

    let new = launch_load(&fs).settings.theme.theme.expect("new");
    assert_eq!(*current(cx), *new);
}

#[gpui::test]
fn a_settings_edit_switches_the_theme(cx: &mut TestAppContext) {
    let (fs, _window) = open_solar(cx);

    fs.insert_file(SETTINGS, r#"{"theme":"Flexoki Dark"}"#);
    cx.run_until_parked();

    assert!(Arc::ptr_eq(&current(cx), builtin::of(Appearance::Dark)));
    assert!(!cx.update(|cx| theme::follows_system(cx)));
}

#[gpui::test]
fn a_config_change_scans_nothing(cx: &mut TestAppContext) {
    let (fs, _window) = open_solar(cx);
    let listed = fs.read_dirs(Path::new("/vault"));

    fs.insert_file(SETTINGS, r#"{"theme":"Flexoki Dark"}"#);
    cx.run_until_parked();

    assert_eq!(fs.read_dirs(Path::new("/vault")), listed);
}

#[gpui::test]
fn a_lost_events_rescan_reloads_the_theme(cx: &mut TestAppContext) {
    let (fs, _window) = open_solar(cx);
    let loads = fs.reads(Path::new(SETTINGS));

    fs.send_rescan("/vault");
    cx.run_until_parked();

    assert_eq!(fs.reads(Path::new(SETTINGS)), loads + 1);
}
