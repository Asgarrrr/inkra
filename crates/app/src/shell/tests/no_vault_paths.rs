//! With no vault open, no pane and no feature exists: every path a user can take there must leave
//! them alone (no-vault mode spec).

use std::sync::Arc;

use gpui::{Action, TestAppContext};
use inkra_vault::mem_fs::MemFs;

use super::features::focus_root;
use super::no_vault;
use crate::pane::CORE_PANES;

/// The panel, picker and tab keys, then every action the window offers but quitting and opening a
/// vault, then each core pane's move.
#[gpui::test]
fn every_action_and_key_with_no_vault_leaves_the_shell_standing(cx: &mut TestAppContext) {
    let fs = Arc::new(MemFs::new());
    let (window, mut visual) = no_vault(cx, &fs);
    for keys in [
        "cmd-\\",
        "cmd-|",
        "cmd-p",
        "escape",
        "cmd-shift-f",
        "escape",
        "cmd-shift-p",
        "escape",
        "cmd-n",
        "ctrl-tab",
        "cmd-shift-t",
        "cmd-w",
        "cmd-[",
        "cmd-]",
    ] {
        visual.simulate_keystrokes(keys);
        visual.run_until_parked();
        focus_root(window, &mut visual);
    }
    let actions: Vec<Box<dyn Action>> = window
        .update(&mut visual, |_, window, cx| window.available_actions(cx))
        .unwrap();
    let mut ran = 0;
    for action in actions {
        if ["Quit", "OpenVault"]
            .iter()
            .any(|name| action.name().contains(name))
        {
            continue;
        }
        focus_root(window, &mut visual);
        window
            .update(&mut visual, |_, window, cx| {
                window.dispatch_action(action, cx);
            })
            .unwrap();
        visual.run_until_parked();
        ran += 1;
    }
    for pane in CORE_PANES {
        window
            .update(&mut visual, |_, window, cx| {
                window.dispatch_action(pane.move_action.build(), cx);
            })
            .unwrap();
        visual.run_until_parked();
    }

    assert!(ran > 0, "the window offers no action");
    let vault = window
        .update(&mut visual, |shell, _, _| shell.features().is_some())
        .unwrap();
    assert!(!vault);
}
