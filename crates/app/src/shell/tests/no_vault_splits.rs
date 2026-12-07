//! With no vault the layout holds no dock, and the centre splits as it does with one.

use std::sync::Arc;

use gpui::{MouseButton, TestAppContext, VisualTestContext, WindowHandle, point};
use inkra_layout::Side;
use inkra_vault::mem_fs::MemFs;

use super::dock_menu::drawn;
use super::dragging::drag_to;
use super::splits::{centre, check_layout, close, current, last, tabs_in};
use super::tab_bar::{click, press};
use super::{detached, keys, no_vault};
use crate::shell::AppShell;

fn launched_on_a_note(cx: &mut TestAppContext) -> (WindowHandle<AppShell>, VisualTestContext) {
    let fs = Arc::new(MemFs::new());
    fs.insert_file("/notes/a.md", "alpha");
    detached(cx, &fs)
}

fn holds_a_dock(window: &WindowHandle<AppShell>, cx: &mut VisualTestContext) -> bool {
    window
        .update(cx, |shell, _, _| {
            [Side::Left, Side::Right]
                .into_iter()
                .any(|side| shell.layout.dock(side).is_some())
        })
        .unwrap()
}

#[gpui::test]
fn the_empty_state_holds_no_dock_and_its_toggles_add_none(cx: &mut TestAppContext) {
    let (window, mut cx) = no_vault(cx, &Arc::new(MemFs::new()));
    assert!(!holds_a_dock(&window, &mut cx));

    keys(&mut cx, "cmd-\\");
    keys(&mut cx, "cmd-|");

    assert!(!holds_a_dock(&window, &mut cx));
    assert!(!drawn(&mut cx, "dock-left"));
    assert!(!drawn(&mut cx, "dock-right"));
}

#[gpui::test]
fn a_note_launch_holds_no_dock(cx: &mut TestAppContext) {
    let (window, mut cx) = launched_on_a_note(cx);

    assert!(!holds_a_dock(&window, &mut cx));
    close(&mut cx);
}

#[gpui::test]
fn each_split_key_splits_a_note_launch(cx: &mut TestAppContext) {
    let (window, mut cx) = launched_on_a_note(cx);
    let note = current(&window, &mut cx);
    assert!(note.is_some());

    for (n, split) in ["cmd-k right", "cmd-k down", "cmd-k left", "cmd-k up"]
        .into_iter()
        .enumerate()
    {
        let before = centre(&window, &mut cx);
        keys(&mut cx, split);
        assert_eq!(centre(&window, &mut cx).len(), n + 2, "{split}");
        assert!(!before.contains(&last(&window, &mut cx)), "{split}");
        assert_eq!(current(&window, &mut cx), note, "{split}");
    }
    check_layout(&window, &mut cx);
    close(&mut cx);
}

#[gpui::test]
fn the_pane_keys_and_close_work_in_a_split_note_launch(cx: &mut TestAppContext) {
    let (window, mut cx) = launched_on_a_note(cx);
    keys(&mut cx, "cmd-k right");
    let groups = centre(&window, &mut cx);
    assert_eq!(groups.len(), 2);

    keys(&mut cx, "cmd-k cmd-left");
    assert_eq!(last(&window, &mut cx), groups[0]);
    keys(&mut cx, "cmd-k cmd-right");
    assert_eq!(last(&window, &mut cx), groups[1]);
    keys(&mut cx, "cmd-w");

    assert_eq!(centre(&window, &mut cx), [groups[0]]);
    check_layout(&window, &mut cx);
    close(&mut cx);
}

#[gpui::test]
fn split_right_from_the_tab_menu_splits_a_note_launch(cx: &mut TestAppContext) {
    let (window, mut cx) = launched_on_a_note(cx);

    press(&mut cx, "tab-0", MouseButton::Right);
    click(&mut cx, "context-menu-item-0");

    assert_eq!(centre(&window, &mut cx).len(), 2);
    check_layout(&window, &mut cx);
    close(&mut cx);
}

#[gpui::test]
fn dropping_a_tab_near_an_edge_splits_a_note_launch(cx: &mut TestAppContext) {
    let (window, mut cx) = launched_on_a_note(cx);
    let note = current(&window, &mut cx);
    keys(&mut cx, "cmd-t");
    let column = cx.debug_bounds("note-column").expect("drawn");
    let edge = point(column.left() + column.size.width * 0.95, column.center().y);

    drag_to(&mut cx, "tab-0", edge);

    assert_eq!(centre(&window, &mut cx).len(), 2);
    assert_eq!(tabs_in(&window, &mut cx, 1), [note]);
    check_layout(&window, &mut cx);
    close(&mut cx);
}
