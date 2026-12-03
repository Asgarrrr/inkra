//! `settings.json` read under one rule: what does not read keeps what was adopted (themes spec, Data flow).

use std::sync::Arc;

use gpui::{TestAppContext, VisualTestContext, WindowHandle};

use super::features::shell_with;
use super::notices::notice;
use crate::feature::{Registry, fakes};
use crate::settings::{self, Switches};
use crate::shell::AppShell;
use crate::theme;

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
        shell_with(cx, Registry::new(fakes::CATALOG, &Switches::default()));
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

/// Each reload states the bad value again, in place of the last notice, never beside it.
#[gpui::test]
fn a_bad_value_read_twice_shows_one_notice(cx: &mut TestAppContext) {
    let (fs, window, mut visual) =
        shell_with(cx, Registry::new(fakes::CATALOG, &Switches::default()));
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
