//! The theme picker: preview, restore, the written choice, and its races with a reload.

use std::path::Path;
use std::sync::Arc;

use futures::executor::block_on;
use gpui::{TestAppContext, VisualTestContext, WindowHandle};
use inkra_vault::mem_fs::MemFs;

use super::themes::{SETTINGS, SOLAR, current, launch_load, solar};
use super::{no_vault, shell_focused};
use crate::picker::PickerDelegate as _;
use crate::settings;
use crate::shell::AppShell;
use crate::theme::picker::ThemeDelegate;
use crate::theme::{self, Appearance, Theme, builtin, store::list};

/// The open theme picker's row labels and selected row; `None` when it is not open.
pub(super) fn theme_picker(
    window: WindowHandle<AppShell>,
    cx: &mut VisualTestContext,
) -> Option<(Vec<String>, Option<usize>)> {
    window
        .update(cx, |shell, _, cx| {
            let picker = shell.modal_picker::<ThemeDelegate>()?.read(cx);
            let labels = (0..picker.delegate.match_count())
                .map(|ix| picker.delegate.row_label(ix).to_string())
                .collect();
            Some((labels, picker.selected()))
        })
        .expect("the shell is open")
}

/// From the palette, as a person picks it.
pub(super) fn open_theme_picker(cx: &mut VisualTestContext) {
    cx.simulate_keystrokes("cmd-shift-p");
    cx.simulate_input("theme");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
}

#[gpui::test]
fn down_previews_and_escape_restores(cx: &mut TestAppContext) {
    let fs = Arc::new(MemFs::new());
    fs.insert_file("/vault/a.md", "alpha");
    let (window, _notes, mut visual) = shell_focused(cx, &fs);
    visual.update(|_, cx| theme::install(None, cx));
    let light = builtin::of(Appearance::Light);

    open_theme_picker(&mut visual);
    let (_, selected) = theme_picker(window, &mut visual).expect("the theme picker is open");
    assert_eq!(selected, Some(0), "System");
    assert!(Arc::ptr_eq(&current(&mut visual), light));

    visual.simulate_keystrokes("down");
    visual.run_until_parked();
    assert!(Arc::ptr_eq(
        &current(&mut visual),
        builtin::of(Appearance::Dark)
    ));

    visual.simulate_keystrokes("escape");
    visual.run_until_parked();
    assert!(theme_picker(window, &mut visual).is_none());
    assert!(Arc::ptr_eq(&current(&mut visual), light));
    assert!(visual.update(|_, cx| theme::follows_system(cx)));
}

#[gpui::test]
fn without_a_vault_the_rows_are_the_builtins(cx: &mut TestAppContext) {
    let (window, mut visual) = no_vault(cx, &Arc::new(MemFs::new()));

    open_theme_picker(&mut visual);

    let (labels, _) = theme_picker(window, &mut visual).expect("the theme picker is open");
    assert_eq!(labels, ["System", "Flexoki Dark", "Flexoki Light"]);
}

/// A vault holding `solar.json` (accent #123456) and `settings`, keys bound, the root focused.
fn solar_vault(
    cx: &mut TestAppContext,
    settings: &str,
) -> (Arc<MemFs>, WindowHandle<AppShell>, VisualTestContext) {
    let fs = Arc::new(MemFs::new());
    fs.insert_file("/vault/a.md", "alpha");
    fs.insert_file(SOLAR, solar("#123456"));
    fs.insert_file(SETTINGS, settings);
    let (window, _notes, visual) = shell_focused(cx, &fs);
    (fs, window, visual)
}

fn solar_theme(fs: &MemFs) -> Arc<Theme> {
    let listed = block_on(list(fs, Path::new("/vault")));
    let (_, solar) = listed
        .into_iter()
        .find(|(name, _)| name == "solar")
        .expect("solar");
    solar
}

fn pick_solar(window: WindowHandle<AppShell>, cx: &mut VisualTestContext) {
    open_theme_picker(cx);
    let (labels, _) = theme_picker(window, cx).expect("the theme picker is open");
    assert!(labels.iter().any(|label| label == "solar"), "{labels:?}");
    cx.simulate_input("solar");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
}

#[gpui::test]
fn enter_writes_the_choice_and_keeps_other_keys(cx: &mut TestAppContext) {
    let (fs, window, mut visual) = solar_vault(cx, r#"{"font":3}"#);

    pick_solar(window, &mut visual);

    let written = fs.read_to_string(Path::new(SETTINGS)).expect("settings");
    let settings: serde_json::Value = serde_json::from_str(&written).expect("JSON");
    assert_eq!(settings, serde_json::json!({"theme": "solar", "font": 3}));
    assert!(theme_picker(window, &mut visual).is_none());
    assert_eq!(*current(&mut visual), *solar_theme(&fs));
}

#[gpui::test]
fn an_unwritable_settings_file_keeps_the_theme(cx: &mut TestAppContext) {
    let (fs, window, mut visual) = solar_vault(cx, "{}");
    fs.make_unwritable(SETTINGS);

    pick_solar(window, &mut visual);

    let notice = window
        .update(&mut visual, |shell, _, _| {
            shell.notice.as_ref().map(|notice| notice.text.to_string())
        })
        .expect("the shell is open")
        .expect("a notice");
    assert!(
        notice.starts_with("Couldn't save the theme choice:"),
        "{notice}"
    );
    assert_eq!(*current(&mut visual), *solar_theme(&fs));
}

#[gpui::test]
fn a_broken_file_after_a_pick_keeps_the_picked_theme(cx: &mut TestAppContext) {
    let (fs, window, mut visual) = solar_vault(cx, "{}");
    fs.make_unwritable(SETTINGS);
    pick_solar(window, &mut visual);

    fs.insert_file(SETTINGS, "{");
    visual.run_until_parked();

    assert_eq!(*current(&mut visual), *solar_theme(&fs));
}

#[gpui::test]
fn a_failed_pick_survives_a_reload_of_another_key(cx: &mut TestAppContext) {
    let (fs, window, mut visual) = solar_vault(cx, "{}");
    fs.make_unwritable(SETTINGS);
    pick_solar(window, &mut visual);

    fs.insert_file(SETTINGS, r#"{"features":{"quick_open":false}}"#);
    visual.run_until_parked();

    assert_eq!(*current(&mut visual), *solar_theme(&fs));
    let quick_open = window
        .update(&mut visual, |shell, _, _| {
            shell.key_context().contains("quick_open")
        })
        .unwrap();
    assert!(!quick_open, "the switch applies");
}

#[gpui::test]
fn a_reload_under_the_open_picker_is_what_escape_restores(cx: &mut TestAppContext) {
    let fs = Arc::new(MemFs::new());
    fs.insert_file("/vault/a.md", "alpha");
    fs.insert_file(SETTINGS, r#"{"theme":"solar"}"#);
    fs.insert_file(SOLAR, solar("#111111"));
    let (window, _notes, mut visual) = shell_focused(cx, &fs);
    let loaded = launch_load(&fs);
    window
        .update(&mut visual, |shell, window, cx| {
            shell.adopt_settings(loaded, window, cx);
        })
        .unwrap();
    open_theme_picker(&mut visual);
    visual.simulate_keystrokes("up");
    visual.run_until_parked();

    fs.insert_file(SOLAR, solar("#222222"));
    visual.run_until_parked();
    visual.simulate_keystrokes("escape");
    visual.run_until_parked();

    let edited = launch_load(&fs).settings.theme.theme.expect("solar");
    assert_eq!(*current(&mut visual), *edited);
}

#[gpui::test]
fn a_theme_file_named_system_is_not_a_row(cx: &mut TestAppContext) {
    let fs = Arc::new(MemFs::new());
    fs.insert_file("/vault/a.md", "alpha");
    fs.insert_file("/vault/.inkra/themes/system.json", solar("#123456"));
    fs.insert_file(SETTINGS, "{}");
    let (window, _notes, mut visual) = shell_focused(cx, &fs);

    open_theme_picker(&mut visual);

    let (labels, _) = theme_picker(window, &mut visual).expect("the theme picker is open");
    assert_eq!(labels, ["System", "Flexoki Dark", "Flexoki Light"]);
}

pub(super) fn pick(name: &str, window: WindowHandle<AppShell>, cx: &mut VisualTestContext) {
    open_theme_picker(cx);
    assert!(
        theme_picker(window, cx).is_some(),
        "the theme picker is open"
    );
    cx.simulate_input(name);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
}

/// The race the merge accepts (settings design): an outside edit read before a pick lands after it.
#[gpui::test]
fn an_edit_read_before_a_pick_shows_until_the_picks_echo(cx: &mut TestAppContext) {
    let (fs, window, mut visual) = solar_vault(cx, "{}");
    let reload = fs.block_read_bytes(SETTINGS);
    fs.insert_file(SETTINGS, r#"{"theme":"Flexoki Dark"}"#);
    visual.run_until_parked();
    let write = fs.block_read_bytes(SETTINGS);
    let solar = solar_theme(&fs);

    pick("solar", window, &mut visual);
    assert_eq!(*current(&mut visual), *solar, "the pick shows at once");

    reload.release();
    visual.run_until_parked();
    assert!(
        Arc::ptr_eq(&current(&mut visual), builtin::of(Appearance::Dark)),
        "the edit shows once its reload lands"
    );

    write.release();
    visual.run_until_parked();
    assert_eq!(
        *current(&mut visual),
        *solar,
        "the pick is back after its echo"
    );
}

#[gpui::test]
fn two_quick_picks_write_the_last(cx: &mut TestAppContext) {
    let (fs, window, mut visual) = solar_vault(cx, "{}");
    let first = fs.block_read_bytes(SETTINGS);

    pick("flexoki dark", window, &mut visual);
    pick("solar", window, &mut visual);
    first.release();
    visual.run_until_parked();

    let written = fs.read_to_string(Path::new(SETTINGS)).expect("settings");
    let settings: serde_json::Value = serde_json::from_str(&written).expect("JSON");
    assert_eq!(settings["theme"], "solar");
    assert_eq!(
        *current(&mut visual),
        *solar_theme(&fs),
        "the last pick shows"
    );
}

/// The base of a reload is the file's last read, not the adopted settings: `{}` matches it.
#[gpui::test]
fn a_failed_pick_survives_a_broken_file_and_its_repair(cx: &mut TestAppContext) {
    let (fs, window, mut visual) = solar_vault(cx, "{}");
    fs.make_unwritable(SETTINGS);
    pick_solar(window, &mut visual);

    fs.insert_file(SETTINGS, "{");
    visual.run_until_parked();
    fs.insert_file(SETTINGS, "{}");
    visual.run_until_parked();

    assert_eq!(*current(&mut visual), *solar_theme(&fs));
}

#[gpui::test]
fn a_reload_while_a_pick_is_written_keeps_the_pick(cx: &mut TestAppContext) {
    let (fs, window, mut visual) = solar_vault(cx, "{}");
    let write = fs.block_replace(SETTINGS);
    let solar = solar_theme(&fs);

    pick("solar", window, &mut visual);
    fs.insert_file(SETTINGS, r#"{"code_block_wrap":true}"#);
    visual.run_until_parked();
    assert_eq!(*current(&mut visual), *solar, "the pick stays");
    assert!(
        visual.update(|_, cx| settings::code_block_wrap(cx)),
        "the edit applies"
    );

    write.release();
    visual.run_until_parked();
    assert_eq!(*current(&mut visual), *solar, "after the pick's echo");
}
