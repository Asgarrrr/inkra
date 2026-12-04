//! Features in a real shell: the switch, the gated key, the palette entry, the release (feature registry spec).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use futures::executor::block_on;
use gpui::{App, Focusable, Keystroke, TestAppContext, VisualTestContext, WindowHandle};
use inkra_vault::Fs;
use inkra_vault::mem_fs::MemFs;

use super::theme_picker::pick;
use super::{ab_focused, editor, open, open_vault_with, tab_files};
use crate::feature::{self, CommandDecl, Registry, fakes, over_budget};
use crate::keymap::key_bindings;
use crate::quick_open::QuickOpenDelegate;
use crate::settings::{self, Switches};
use crate::shell::{AppShell, Left, NoteStore};
use crate::theme;

const SETTINGS: &str = "/vault/.inkra/settings.json";

fn bind(cx: &mut App) {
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

fn focus_root(window: WindowHandle<AppShell>, cx: &mut VisualTestContext) {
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
fn open_b(window: WindowHandle<AppShell>, cx: &mut VisualTestContext) {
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

/// `/vault/a.md` behind a shell with the eager catalog, switched by `settings`; nothing has run since the window opened.
fn eager_shell(
    cx: &mut TestAppContext,
    settings: Option<&str>,
) -> (Arc<MemFs>, WindowHandle<AppShell>, VisualTestContext) {
    let fs = Arc::new(MemFs::new());
    fs.insert_file("/vault/a.md", "alpha");
    if let Some(settings) = settings {
        fs.insert_file(SETTINGS, settings);
    }
    let switches = block_on(settings::load(
        &*fs,
        Path::new("/vault"),
        &settings::Settings::default(),
    ))
    .settings
    .features;
    cx.update(bind);
    let (window, _sidebar, _notes) = open_vault_with(
        cx,
        Arc::clone(&fs) as Arc<dyn Fs>,
        Registry::new(&fakes::EAGER_CATALOG, &switches),
    );
    let visual = VisualTestContext::from_window(window.into(), cx);
    (fs, window, visual)
}

#[gpui::test]
fn eager_feature_activates_after_the_first_draw(cx: &mut TestAppContext) {
    let (_fs, _window, visual) = eager_shell(cx, None);
    assert_eq!(
        fakes::eager_count(),
        0,
        "not inside the shell's build or first draw"
    );

    visual.run_until_parked();
    assert_eq!(fakes::eager_count(), 1);
}

#[gpui::test]
fn the_new_vault_never_activates_an_eager_feature_it_disables(cx: &mut TestAppContext) {
    let (fs, window, mut visual) = eager_shell(cx, None);
    focus_root(window, &mut visual);
    assert_eq!(fakes::eager_count(), 1);
    fs.insert_file("/b/x.md", "x");
    fs.insert_file(
        "/b/.inkra/settings.json",
        r#"{"features":{"eager_fake":false}}"#,
    );

    open_b(window, &mut visual);
    assert_eq!(fakes::eager_count(), 1);
    let named = window
        .update(&mut visual, |shell, _, _| {
            shell.key_context().contains("eager_fake")
        })
        .unwrap();
    assert!(!named);
}

#[gpui::test]
fn eager_feature_switched_on_after_launch_activates_at_once(cx: &mut TestAppContext) {
    let (fs, _window, visual) = eager_shell(cx, Some(r#"{"features":{"eager_fake":false}}"#));
    visual.run_until_parked();
    assert_eq!(fakes::eager_count(), 0);

    fs.insert_file(SETTINGS, r#"{"features":{"eager_fake":true}}"#);
    visual.run_until_parked();
    assert_eq!(fakes::eager_count(), 1);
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
