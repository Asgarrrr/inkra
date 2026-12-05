//! Backlinks as a feature: switched off and on, restored without it, idle while hidden (feature
//! registry spec, D6, D9, D11).

use std::path::Path;
use std::sync::Arc;

use futures::executor::block_on;
use gpui::{Entity, Focusable, TestAppContext, VisualTestContext, WindowHandle};
use inkra_layout::{GroupId, Side, SplitDirection};
use inkra_vault::Vault;
use inkra_vault::mem_fs::MemFs;

use super::dock_menu::side_of;
use super::dragging::drag;
use super::pane_features::{SETTINGS, right_dock, switch};
use super::restore_lands::{
    backlinks_left, launch, launch_as, notes_group, save_docks, save_text, vault,
};
use super::session_writes::{SESSION, tab};
use super::splits::{centre, check_layout, close};
use super::tab_bar::click;
use super::{keys, open, shell_focused, vault_switches};
use crate::backlinks::{BACKLINKS, BacklinksPanel};
use crate::bootstrap::Launch;
use crate::feature::{BUILTIN, Catalog, Registry};
use crate::restore::Session;
use crate::settings::Switches;
use crate::shell::docks::{MoveFilesToOtherDock, SplitView};
use crate::shell::{AppShell, FILES};
use crate::test_support;

/// `a.md` links to `b.md`; the shell's root focused, backlinks active.
fn linked_shell(
    cx: &mut TestAppContext,
) -> (Arc<MemFs>, WindowHandle<AppShell>, VisualTestContext) {
    let fs = Arc::new(MemFs::new());
    fs.insert_file("/vault/a.md", "alpha [[b]]");
    fs.insert_file("/vault/b.md", "beta");
    let (window, _notes, cx) = shell_focused(cx, &fs);
    (fs, window, cx)
}

fn open_named(window: &WindowHandle<AppShell>, cx: &mut VisualTestContext, name: &str) {
    let notes = window
        .update(cx, |shell, _, _| shell.notes.clone())
        .unwrap();
    let id = test_support::entry_id(&notes, cx, name);
    open(window, cx, id);
}

fn panel(window: &WindowHandle<AppShell>, cx: &mut VisualTestContext) -> Entity<BacklinksPanel> {
    window
        .update(cx, |shell, _, _| shell.backlinks_panel())
        .unwrap()
        .expect("backlinks is active")
}

fn group_of(window: &WindowHandle<AppShell>, cx: &mut VisualTestContext) -> Option<GroupId> {
    window
        .update(cx, |shell, _, _| {
            shell.tab_of(BACKLINKS).map(|(group, _)| group)
        })
        .unwrap()
}

fn sources(window: &WindowHandle<AppShell>, cx: &mut VisualTestContext) -> Vec<String> {
    panel(window, cx).read_with(cx, |panel, _| panel.source_names())
}

/// Backlinks is in no tab and registers no view, and the layout holds.
fn assert_gone(window: &WindowHandle<AppShell>, cx: &mut VisualTestContext) {
    window
        .update(cx, |shell, _, cx| {
            assert_eq!(shell.tab_of(BACKLINKS), None);
            assert!(shell.backlinks_panel().is_none());
            shell.check_layout(cx);
        })
        .unwrap();
}

/// The launch activates backlinks after the first frame; with no scan, watch or other feature left
/// to redraw the shell, its body still draws.
#[gpui::test]
fn backlinks_activated_by_the_launch_draws_its_body(cx: &mut TestAppContext) {
    static BACKLINKS_ONLY: Catalog = Catalog::new(&[&crate::backlinks::MANIFEST]);
    let fs = vault();
    fs.make_unwatchable("/vault");
    let scanned = block_on(Vault::scan(&*fs, Path::new("/vault"))).unwrap();
    let launched = Launch::Vault(scanned, None, None);
    let features = Registry::new(&BACKLINKS_ONLY, &Switches::default());

    let (_window, mut cx) = launch_as(cx, &fs, launched, features);
    cx.run_until_parked();

    assert!(cx.debug_bounds("backlinks-message").is_some());
}

#[gpui::test]
fn disable_backlinks_while_alone_in_its_group(cx: &mut TestAppContext) {
    let (fs, window, mut cx) = linked_shell(cx);
    cx.dispatch_action(MoveFilesToOtherDock);
    cx.dispatch_action(SplitView {
        view: BACKLINKS,
        direction: SplitDirection::Down,
    });
    cx.run_until_parked();
    let group = group_of(&window, &mut cx).expect("split off");
    assert_eq!(right_dock(window, &mut cx).0, [FILES]);
    click(&mut cx, "dock-right-group-1");

    switch(&fs, "backlinks", false, &mut cx);

    assert_gone(&window, &mut cx);
    window
        .update(&mut cx, |shell, window, cx| {
            assert!(shell.layout.groups().all(|held| held != group));
            assert!(shell.focus_handle(cx).is_focused(window));
        })
        .unwrap();
}

#[gpui::test]
fn closed_backlinks_tab_does_not_reopen_after_disable(cx: &mut TestAppContext) {
    let (fs, window, mut cx) = linked_shell(cx);
    open_named(&window, &mut cx, "a");
    drag(&mut cx, "dock-icon-backlinks", "group-strip");
    let group = group_of(&window, &mut cx).expect("dragged into a tab");
    assert!(centre(&window, &mut cx).contains(&group));
    keys(&mut cx, "cmd-w");
    assert_eq!(side_of(&window, &mut cx, BACKLINKS), Some(Side::Right));

    switch(&fs, "backlinks", false, &mut cx);
    keys(&mut cx, "cmd-shift-t");

    assert_gone(&window, &mut cx);
}

#[gpui::test]
fn restart_with_backlinks_disabled_restores_without_it(cx: &mut TestAppContext) {
    let fs = vault();
    save_docks(&fs, backlinks_left());
    fs.insert_file(SETTINGS, r#"{"features":{"backlinks":false}}"#);
    let switches = vault_switches(&*fs);
    let launched = Launch::Vault(Vault::new(Path::new("/vault")), Some(SESSION.into()), None);

    let (window, mut cx) = launch_as(cx, &fs, launched, Registry::new(&BUILTIN, &switches));
    cx.run_until_parked();

    assert_gone(&window, &mut cx);
    assert_eq!(side_of(&window, &mut cx, FILES), Some(Side::Left));
}

#[gpui::test]
fn reenabled_backlinks_returns_to_its_dock(cx: &mut TestAppContext) {
    let (fs, window, mut cx) = linked_shell(cx);
    cx.dispatch_action(MoveFilesToOtherDock);
    cx.run_until_parked();
    switch(&fs, "backlinks", false, &mut cx);

    switch(&fs, "backlinks", true, &mut cx);

    assert_eq!(
        right_dock(window, &mut cx),
        (vec![FILES, BACKLINKS], Some(FILES))
    );
    check_layout(&window, &mut cx);
}

/// Alone in the right dock, backlinks took its group with it: switched on, it returns in a new one.
#[gpui::test]
fn reenabled_backlinks_alone_on_its_side_returns_in_a_new_group(cx: &mut TestAppContext) {
    let (fs, window, mut cx) = linked_shell(cx);
    let right_groups = |cx: &mut VisualTestContext| {
        window
            .update(cx, |shell, _, _| {
                let groups = shell.layout.dock_groups(Side::Right).into_iter();
                groups
                    .map(|group| shell.group(group).views().map(|(_, view)| view).collect())
                    .collect::<Vec<Vec<_>>>()
            })
            .unwrap()
    };
    switch(&fs, "backlinks", false, &mut cx);
    assert_eq!(
        right_groups(&mut cx),
        Vec::<Vec<inkra_layout::ViewId>>::new()
    );

    switch(&fs, "backlinks", true, &mut cx);

    assert_eq!(right_groups(&mut cx), [[BACKLINKS]]);
    check_layout(&window, &mut cx);
}

#[gpui::test]
fn disabled_backlinks_panel_is_released(cx: &mut TestAppContext) {
    let (fs, window, mut cx) = linked_shell(cx);
    let weak = panel(&window, &mut cx).downgrade();

    switch(&fs, "backlinks", false, &mut cx);

    assert!(weak.upgrade().is_none());
}

#[gpui::test]
fn backlinks_shown_after_hidden_open_lists_the_rows(cx: &mut TestAppContext) {
    let (_fs, window, mut cx) = linked_shell(cx);
    keys(&mut cx, "cmd-|");
    open_named(&window, &mut cx, "b");

    keys(&mut cx, "cmd-|");

    assert_eq!(sources(&window, &mut cx), ["a"]);
}

#[gpui::test]
fn hidden_backlinks_rebuild_zero_times_then_once_on_show(cx: &mut TestAppContext) {
    let (fs, window, mut cx) = linked_shell(cx);
    open_named(&window, &mut cx, "b");
    keys(&mut cx, "cmd-|");
    let rebuilds =
        |cx: &mut VisualTestContext| panel(&window, cx).read_with(cx, |p, _| p.rebuilds());
    let before = rebuilds(&mut cx);

    fs.insert_file("/vault/c.md", "gamma [[b]]");
    cx.run_until_parked();
    assert_eq!(rebuilds(&mut cx), before);

    keys(&mut cx, "cmd-|");

    assert_eq!(rebuilds(&mut cx), before + 1);
    assert_eq!(sources(&window, &mut cx), ["a", "c"]);
}

#[gpui::test]
fn backlinks_switched_on_while_a_note_shows_lists_its_backlinks(cx: &mut TestAppContext) {
    let (fs, window, mut cx) = linked_shell(cx);
    switch(&fs, "backlinks", false, &mut cx);
    open_named(&window, &mut cx, "b");

    switch(&fs, "backlinks", true, &mut cx);

    assert_eq!(sources(&window, &mut cx), ["a"]);
}

#[gpui::test]
fn restored_hidden_backlinks_list_the_shown_note_once_revealed(cx: &mut TestAppContext) {
    let fs = Arc::new(MemFs::new());
    fs.insert_file("/vault/a.md", "alpha [[b]]");
    fs.insert_file("/vault/b.md", "beta");
    let center = notes_group(vec![tab("b.md", 0, 0)], 0);
    let session = Session::new(
        "/vault".into(),
        0,
        center,
        Some(backlinks_left()),
        None,
        [false, true],
    );
    save_text(&fs, session.encode().unwrap());
    let (window, mut cx) = launch(cx, &fs);
    cx.run_until_parked();

    keys(&mut cx, "cmd-\\");

    assert_eq!(sources(&window, &mut cx), ["a"]);
}

#[gpui::test]
fn reopening_the_shown_note_rebuilds_backlinks_zero_times(cx: &mut TestAppContext) {
    let (_fs, window, mut cx) = linked_shell(cx);
    open_named(&window, &mut cx, "b");
    let rebuilds =
        |cx: &mut VisualTestContext| panel(&window, cx).read_with(cx, |p, _| p.rebuilds());
    let before = rebuilds(&mut cx);

    open_named(&window, &mut cx, "b");
    open_named(&window, &mut cx, "b");

    assert_eq!(rebuilds(&mut cx), before);
    assert_eq!(sources(&window, &mut cx), ["a"]);
}

#[gpui::test]
fn moving_between_groups_showing_one_note_rebuilds_backlinks_zero_times(cx: &mut TestAppContext) {
    let (_fs, window, mut cx) = linked_shell(cx);
    open_named(&window, &mut cx, "b");
    keys(&mut cx, "cmd-k right");
    let rebuilds =
        |cx: &mut VisualTestContext| panel(&window, cx).read_with(cx, |p, _| p.rebuilds());
    let before = rebuilds(&mut cx);

    keys(&mut cx, "cmd-k cmd-left");
    keys(&mut cx, "cmd-k cmd-right");
    keys(&mut cx, "cmd-k cmd-left");

    assert_eq!(rebuilds(&mut cx), before);
    assert_eq!(sources(&window, &mut cx), ["a"]);
    close(&mut cx);
}

#[gpui::test]
fn reloading_the_shown_note_lists_its_new_self_link(cx: &mut TestAppContext) {
    let (fs, window, mut cx) = linked_shell(cx);
    open_named(&window, &mut cx, "b");

    fs.insert_file("/vault/b.md", "beta [[b]]");
    cx.run_until_parked();

    assert_eq!(sources(&window, &mut cx), ["a", "b"]);
}

#[gpui::test]
fn palette_drops_backlinks_move_when_disabled(cx: &mut TestAppContext) {
    let (fs, window, mut cx) = linked_shell(cx);
    let lists_move = |cx: &mut VisualTestContext| {
        keys(cx, "cmd-shift-p");
        let names = window
            .update(cx, |shell, _, cx| shell.palette_names(cx))
            .unwrap()
            .expect("the palette is open");
        keys(cx, "escape");
        names
            .iter()
            .any(|name| name == "Move backlinks to other dock")
    };
    assert!(lists_move(&mut cx));

    switch(&fs, "backlinks", false, &mut cx);

    assert!(!lists_move(&mut cx));
}
