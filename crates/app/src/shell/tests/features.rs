//! Features in a real shell: the switch, the gated key, the palette entry, the release (feature registry spec).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use futures::executor::block_on;
use gpui::{App, Focusable, TestAppContext, VisualTestContext, WindowHandle};
use inkra_vault::Fs;
use inkra_vault::mem_fs::MemFs;

use super::theme_picker::pick;
use super::{editor, no_vault, open, open_vault_with};
use crate::feature::fakes::PingFake;
use crate::feature::{self, CommandDecl, Registry, fakes, over_budget};
use crate::keymap::key_bindings;
use crate::pane::UnitAction;
use crate::settings::{self, Switches};
use crate::shell::{AppShell, Left, NoteStore};
use crate::{decorations, theme};

pub(super) const SETTINGS: &str = "/vault/.inkra/settings.json";

pub(super) fn bind(cx: &mut App) {
    cx.bind_keys(key_bindings());
    cx.bind_keys(feature::bindings(fakes::CATALOG.manifests()));
}

fn fakes_on() -> Registry {
    Registry::new(&fakes::CATALOG, &Switches::default())
}

/// `/vault/a.md` behind a shell with the fake catalog, its root focused.
fn ping_shell(cx: &mut TestAppContext) -> (Arc<MemFs>, WindowHandle<AppShell>, VisualTestContext) {
    shell_with(cx, fakes_on())
}

/// `/vault/a.md` behind a shell with `features`, its root focused.
pub(super) fn shell_with(
    cx: &mut TestAppContext,
    features: Registry,
) -> (Arc<MemFs>, WindowHandle<AppShell>, VisualTestContext) {
    let fs = Arc::new(MemFs::new());
    fs.insert_file("/vault/a.md", "alpha");
    cx.update(bind);
    let (window, _sidebar, _notes) = open_vault_with(cx, Arc::clone(&fs) as Arc<dyn Fs>, features);
    let mut visual = VisualTestContext::from_window(window.into(), cx);
    focus_root(window, &mut visual);
    (fs, window, visual)
}

pub(super) fn focus_root(window: WindowHandle<AppShell>, cx: &mut VisualTestContext) {
    window
        .update(cx, |shell, window, cx| {
            window.focus(&shell.focus_handle, cx);
        })
        .unwrap();
    cx.run_until_parked();
}

pub(super) fn switch(fs: &MemFs, feature: &str, on: bool, cx: &mut VisualTestContext) {
    fs.insert_file(SETTINGS, format!(r#"{{"features":{{"{feature}":{on}}}}}"#));
    cx.run_until_parked();
}

fn switch_ping(fs: &MemFs, on: bool, cx: &mut VisualTestContext) {
    switch(fs, "ping_fake", on, cx);
}

fn ping(cx: &mut VisualTestContext) -> Option<usize> {
    cx.update(|_, cx| fakes::ping_count(cx))
}

fn press_ping(cx: &mut VisualTestContext) {
    cx.simulate_keystrokes("ctrl-alt-p");
    cx.run_until_parked();
}

fn names_ping(window: WindowHandle<AppShell>, cx: &mut VisualTestContext) -> bool {
    window
        .update(cx, |shell, _, _| shell.key_context().contains("ping_fake"))
        .unwrap()
}

/// `⌘O` to `/b`, the shell rebuilt on it.
pub(super) fn open_b(window: WindowHandle<AppShell>, cx: &mut VisualTestContext) {
    cx.simulate_keystrokes("cmd-o");
    cx.run_until_parked();
    cx.simulate_path_prompt_response(|_| Some(vec![PathBuf::from("/b")]));
    cx.run_until_parked();
    let root = window
        .update(cx, |shell, _, cx| {
            shell.vault_root(cx).map(|(_, root)| root)
        })
        .unwrap();
    assert_eq!(root, Some(PathBuf::from("/b")));
}

fn palette_lists_ping(window: WindowHandle<AppShell>, cx: &mut VisualTestContext) -> bool {
    palette_lists("Ping fake", window, cx)
}

pub(super) fn palette_lists(
    name: &str,
    window: WindowHandle<AppShell>,
    cx: &mut VisualTestContext,
) -> bool {
    cx.simulate_keystrokes("cmd-shift-p");
    cx.run_until_parked();
    let names = window
        .update(cx, |shell, _, cx| shell.palette_names(cx))
        .unwrap()
        .expect("the palette is open");
    cx.simulate_keystrokes("cmd-shift-p");
    focus_root(window, cx);
    names.iter().any(|label| {
        label
            .split_once(", ")
            .map_or(label.as_str(), |(label, _)| label)
            == name
    })
}

#[gpui::test]
fn ping_on_off_on_by_keystroke(cx: &mut TestAppContext) {
    let (fs, _window, mut visual) = ping_shell(cx);
    assert_eq!(ping(&mut visual), None, "dormant until its first command");

    press_ping(&mut visual);
    press_ping(&mut visual);
    assert_eq!(ping(&mut visual), Some(2));

    switch_ping(&fs, false, &mut visual);
    press_ping(&mut visual);
    switch_ping(&fs, true, &mut visual);
    press_ping(&mut visual);
    assert_eq!(ping(&mut visual), Some(1), "the key did nothing while off");
}

/// A palette opened before the switch went off runs the command it listed.
#[gpui::test]
fn a_command_on_an_off_feature_activates_and_runs_nothing(cx: &mut TestAppContext) {
    let (fs, window, mut visual) = ping_shell(cx);
    let (feature, _) = window
        .update(&mut visual, |shell, _, _| {
            shell.panes().features.enabled().next()
        })
        .unwrap()
        .expect("ping starts on");
    switch_ping(&fs, false, &mut visual);

    window
        .update(&mut visual, |shell, window, cx| {
            shell.run_command(feature, UnitAction::of::<PingFake>(), window, cx);
        })
        .unwrap();
    visual.run_until_parked();
    assert_eq!(ping(&mut visual), None);
}

#[gpui::test]
fn ping_palette_entry_follows_the_switch(cx: &mut TestAppContext) {
    let (fs, window, mut visual) = ping_shell(cx);
    assert!(palette_lists_ping(window, &mut visual));

    switch_ping(&fs, false, &mut visual);
    assert!(!palette_lists_ping(window, &mut visual));

    switch_ping(&fs, true, &mut visual);
    assert!(palette_lists_ping(window, &mut visual));
}

#[gpui::test]
fn disabled_ping_entity_is_released(cx: &mut TestAppContext) {
    let (fs, _window, mut visual) = ping_shell(cx);
    press_ping(&mut visual);
    assert_eq!(ping(&mut visual), Some(1));

    switch_ping(&fs, false, &mut visual);
    assert_eq!(ping(&mut visual), None, "off drops the handle that held it");
}

#[gpui::test]
fn key_context_names_enabled_features_only(cx: &mut TestAppContext) {
    let (fs, window, mut visual) = ping_shell(cx);
    let context = window
        .update(&mut visual, |shell, _, _| shell.key_context())
        .unwrap();
    assert!(context.contains("AppShell"));
    assert!(context.contains("ping_fake"), "dormant is enabled");

    switch_ping(&fs, false, &mut visual);
    let context = window
        .update(&mut visual, |shell, _, _| shell.key_context())
        .unwrap();
    assert!(context.contains("AppShell"));
    assert!(!context.contains("ping_fake"));
}

#[gpui::test]
fn no_vault_renders_no_feature(cx: &mut TestAppContext) {
    let fs = Arc::new(MemFs::new()) as Arc<dyn Fs>;
    cx.update(bind);
    let notes = cx.update(|cx| gpui::AppContext::new(cx, |cx| NoteStore::new(fs, None, cx)));
    let window = cx.add_window(move |window, cx| {
        AppShell::new(
            None,
            notes,
            None,
            None,
            Left::default(),
            fakes_on(),
            window,
            cx,
        )
    });
    let mut visual = VisualTestContext::from_window(window.into(), cx);
    focus_root(window, &mut visual);

    assert!(!names_ping(window, &mut visual));
    assert!(!palette_lists_ping(window, &mut visual));
    press_ping(&mut visual);
    assert_eq!(ping(&mut visual), None);

    // A switch that turns ping on, as a vault's settings would, finds no feature to revive.
    window
        .update(&mut visual, |shell, window, cx| {
            shell.apply_switches(&Switches::default(), window, cx);
        })
        .unwrap();
    visual.run_until_parked();
    assert!(!names_ping(window, &mut visual));
    assert!(!palette_lists_ping(window, &mut visual));
    press_ping(&mut visual);
    assert_eq!(ping(&mut visual), None);
}

/// A `FeatureIx` comes only from a vault's registry, so a shell with no vault refuses one.
#[gpui::test]
#[should_panic(expected = "the shell has no vault")]
fn a_command_on_a_shell_with_no_vault_panics(cx: &mut TestAppContext) {
    let (window, mut visual) = no_vault(cx, &Arc::new(MemFs::new()));
    let (ping, _) = fakes_on().enabled().next().expect("ping starts on");
    window
        .update(&mut visual, |shell, window, cx| {
            shell.run_command(ping, UnitAction::of::<PingFake>(), window, cx);
        })
        .unwrap();
}

#[gpui::test]
fn the_new_vault_switches_off_a_feature_its_settings_disable(cx: &mut TestAppContext) {
    let (fs, window, mut visual) = ping_shell(cx);
    fs.insert_file("/b/x.md", "x");
    fs.insert_file(
        "/b/.inkra/settings.json",
        r#"{"features":{"ping_fake":false}}"#,
    );
    assert!(names_ping(window, &mut visual));

    open_b(window, &mut visual);

    press_ping(&mut visual);
    assert_eq!(ping(&mut visual), None);
    assert!(!names_ping(window, &mut visual));
}

/// Quick open's match count for `query`, the picker closed again.
fn quick_open_matches(
    query: &str,
    window: WindowHandle<AppShell>,
    cx: &mut VisualTestContext,
) -> usize {
    cx.simulate_keystrokes("cmd-p");
    cx.simulate_keystrokes(query);
    cx.run_until_parked();
    let (_, matches) = window
        .update(cx, |shell, _, cx| shell.quick_open_state(cx))
        .unwrap()
        .expect("quick open is open");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    matches
}

#[gpui::test]
fn after_cmd_o_a_feature_reads_the_new_vault_s_index(cx: &mut TestAppContext) {
    let (fs, window, mut visual) = shell_with(cx, Registry::default());
    fs.insert_file("/b/xylo.md", "x");
    assert_eq!(quick_open_matches("a", window, &mut visual), 1);
    let old = window
        .update(&mut visual, |shell, _, _| shell.panes().links.downgrade())
        .unwrap();

    open_b(window, &mut visual);
    focus_root(window, &mut visual);
    assert_eq!(quick_open_matches("a", window, &mut visual), 0);
    assert_eq!(quick_open_matches("x", window, &mut visual), 1);
    assert!(old.upgrade().is_none(), "the old vault's index is released");
}

/// Highlighting is on by default and its layer has an open function, so `openers` would list it.
#[gpui::test]
fn a_shell_with_no_vault_turns_no_layer_on(cx: &mut TestAppContext) {
    let (_window, mut visual) = no_vault(cx, &Arc::new(MemFs::new()));
    let on = visual.update(|_, cx| decorations::openers(cx).len());
    assert_eq!(on, 0);
}

#[test]
fn over_budget_is_strictly_above_two_ms() {
    assert!(!over_budget(Duration::from_millis(2)));
    assert!(over_budget(
        Duration::from_millis(2) + Duration::from_micros(1)
    ));
}

#[gpui::test]
fn a_theme_pick_keeps_a_switch_reload_in_flight(cx: &mut TestAppContext) {
    let (fs, window, mut visual) = ping_shell(cx);
    fs.make_unwritable(SETTINGS);
    let reload = fs.block_read_bytes(SETTINGS);
    fs.insert_file(SETTINGS, r#"{"features":{"ping_fake":false}}"#);
    visual.run_until_parked();

    pick("flexoki dark", window, &mut visual);
    reload.release();
    visual.run_until_parked();

    assert!(!names_ping(window, &mut visual));
    let dark = visual.update(|_, cx| Arc::ptr_eq(theme::current(cx), theme::builtin::dark()));
    assert!(dark, "the pick stays");
}

/// `Registry::new` keeps a feature's actions in its own namespace; this pins the core's half: with
/// every feature off, no listener on the editor's path takes one of their types.
#[gpui::test]
fn no_feature_action_is_a_core_action(cx: &mut TestAppContext) {
    let fs = Arc::new(MemFs::new());
    fs.insert_file("/vault/a.md", "alpha");
    let off: Vec<_> = feature::BUILTIN
        .manifests()
        .iter()
        .map(|manifest| format!(r#""{}":false"#, manifest.id.name()))
        .collect();
    fs.insert_file(SETTINGS, format!(r#"{{"features":{{{}}}}}"#, off.join(",")));
    let switches = block_on(settings::load(
        &*fs,
        Path::new("/vault"),
        &settings::Settings::default(),
    ))
    .settings
    .features;
    cx.update(bind);
    let (window, _sidebar, notes) = open_vault_with(
        cx,
        Arc::clone(&fs) as Arc<dyn Fs>,
        Registry::new(&feature::BUILTIN, &switches),
    );
    let mut visual = VisualTestContext::from_window(window.into(), cx);
    let a = crate::test_support::entry_id(&notes, &mut visual, "a");
    open(&window, &mut visual, a);
    let editor = editor(&window, &mut visual);
    window
        .update(&mut visual, |_, window, cx| {
            window.focus(&editor.focus_handle(cx), cx);
        })
        .unwrap();
    visual.run_until_parked();
    let available = |action: &dyn gpui::Action, visual: &mut VisualTestContext| {
        window
            .update(visual, |_, window, cx| {
                window.is_action_available(action, cx)
            })
            .unwrap()
    };
    assert!(
        available(&crate::sidebar::NewNote, &mut visual),
        "the frame is drawn: a core action is available"
    );

    let actions = feature::BUILTIN.manifests().iter().flat_map(|manifest| {
        let commands = manifest.commands.iter().map(CommandDecl::action);
        commands.chain(manifest.panes.iter().map(|pane| pane.move_action))
    });
    for action in actions {
        let action = action.build();
        assert!(
            !available(&*action, &mut visual),
            "{} has a core listener",
            action.name()
        );
    }
}
