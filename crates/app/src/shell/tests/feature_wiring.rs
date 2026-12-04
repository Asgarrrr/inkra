//! What an activation wires: kept once `activate` returns, only what its manifest declares,
//! released when the feature is switched off (feature registry spec, D3, D6, D9).

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use gpui::{Entity, TestAppContext, VisualTestContext, WindowHandle};
use inkra_vault::mem_fs::MemFs;
use inkra_vault::{EntryId, Fs};

use super::features::{shell_with, switch};
use super::{open, open_vault_with, showing};
use crate::feature::fakes::late::{FirstLateFake, LATE_CATALOG, SecondLateFake, late_ran};
use crate::feature::fakes::wiring::{
    self, COUNT_CATALOG, FOREIGN_CATALOG, Foreign, HOLD_CATALOG, HOLD_FAKE_VIEW, Held, ONCE, Rang,
    Times,
};
use crate::feature::{FeatureHandle, Registry, fakes};
use crate::keymap::key_bindings;
use crate::settings::Switches;
use crate::shell::AppShell;
use crate::test_support;

/// `a.md` showing and `b.md`, behind a shell with the hold fake on and dormant.
fn hold_shell(
    cx: &mut TestAppContext,
) -> (
    Arc<MemFs>,
    WindowHandle<AppShell>,
    VisualTestContext,
    EntryId,
    EntryId,
) {
    let fs = Arc::new(MemFs::new());
    fs.insert_file("/vault/a.md", "alpha");
    fs.insert_file("/vault/b.md", "beta");
    cx.update(|cx| cx.bind_keys(key_bindings()));
    let features = Registry::new(&HOLD_CATALOG, &Switches::default());
    let (window, _sidebar, notes) = open_vault_with(cx, Arc::clone(&fs) as Arc<dyn Fs>, features);
    let mut visual = VisualTestContext::from_window(window.into(), cx);
    visual.run_until_parked();
    let a = test_support::entry_id(&notes, &mut visual, "a");
    let b = test_support::entry_id(&notes, &mut visual, "b");
    open(&window, &mut visual, a);
    (fs, window, visual, a, b)
}

/// Wakes the hold fake's pane, as showing it does; `false` if its activation panicked.
fn wake(window: WindowHandle<AppShell>, cx: &mut VisualTestContext) -> bool {
    let woke = window
        .update(cx, |shell, window, cx| {
            catch_unwind(AssertUnwindSafe(|| {
                shell.wake_pane(HOLD_FAKE_VIEW, window, cx);
            }))
            .is_ok()
        })
        .unwrap();
    cx.run_until_parked();
    woke
}

fn ring(held: &Entity<Held>, cx: &mut VisualTestContext) {
    held.update(cx, |_, cx| cx.emit(Rang));
    cx.run_until_parked();
}

/// Whether the hold fake's pane has an entry, so its dock draws its body.
fn has_entry(window: WindowHandle<AppShell>, cx: &mut VisualTestContext) -> bool {
    window
        .update(cx, |shell, _, _| {
            shell
                .panes
                .as_ref()
                .is_some_and(|panes| panes.entries.contains_key(&HOLD_FAKE_VIEW))
        })
        .unwrap()
}

#[gpui::test]
fn a_panic_in_activate_leaves_the_feature_dormant_and_holding_nothing(cx: &mut TestAppContext) {
    let (_fs, window, mut visual, _a, b) = hold_shell(cx);
    wiring::set_panic(true);
    assert!(!wake(window, &mut visual));

    assert!(!has_entry(window, &mut visual));
    assert_eq!(wiring::held_alive(), [false]);

    wiring::set_panic(false);
    assert!(
        wake(window, &mut visual),
        "still dormant, so it activates again"
    );
    assert!(has_entry(window, &mut visual));
    open(&window, &mut visual, b);
    assert_eq!(wiring::held_alive(), [false, true]);
    assert_eq!(
        wiring::shown_heard(),
        1,
        "the panicked one's listener is gone"
    );
}

#[gpui::test]
fn switching_off_releases_what_the_activation_wired(cx: &mut TestAppContext) {
    let (fs, window, mut visual, a, b) = hold_shell(cx);
    assert!(wake(window, &mut visual));
    open(&window, &mut visual, b);
    let held = wiring::last_held().expect("the activation made it");
    ring(&held, &mut visual);
    assert_eq!(
        (wiring::held_alive(), wiring::shown_heard(), wiring::rung()),
        (vec![true], 1, 1)
    );

    switch(&fs, "hold_fake", false, &mut visual);
    ring(&held, &mut visual);
    assert_eq!(wiring::rung(), 1, "the subscription went with the handle");
    drop(held);
    assert_eq!(wiring::held_alive(), [false], "only the handle held it");

    switch(&fs, "hold_fake", true, &mut visual);
    assert!(wake(window, &mut visual));
    open(&window, &mut visual, a);
    assert_eq!(
        (wiring::held_alive(), wiring::shown_heard()),
        (vec![false, true], 2),
        "one listener: the first activation's is gone"
    );
}

/// The switch-off itself shows `a` again, where the hold fake's centre tab was: the listener it
/// released never hears that change.
#[gpui::test]
fn a_switch_off_s_own_note_change_reaches_no_listener_it_released(cx: &mut TestAppContext) {
    let (fs, window, mut visual, a, _b) = hold_shell(cx);
    window
        .update(&mut visual, |shell, window, cx| {
            shell.move_view(HOLD_FAKE_VIEW, shell.layout.last_center(), 1, window, cx);
        })
        .unwrap();
    visual.run_until_parked();
    assert_eq!(showing(&window, &mut visual), None, "the pane is shown");
    let heard = wiring::shown_heard();

    switch(&fs, "hold_fake", false, &mut visual);

    assert_eq!(showing(&window, &mut visual), Some(a));
    assert_eq!(wiring::shown_heard(), heard);
}

/// Each command runs the handler its activation wired for it, whichever was wired first.
#[gpui::test]
fn each_command_runs_its_own_handler(cx: &mut TestAppContext) {
    let (fs, _window, mut visual) =
        shell_with(cx, Registry::new(&LATE_CATALOG, &Switches::default()));
    switch(&fs, "late_fake", true, &mut visual);

    visual.dispatch_action(SecondLateFake);
    visual.run_until_parked();
    assert_eq!(late_ran(), [0, 1]);

    visual.dispatch_action(FirstLateFake);
    visual.run_until_parked();
    assert_eq!(late_ran(), [1, 1]);
}

#[test]
#[should_panic(expected = "ping_fake is not dormant at its finish")]
fn a_second_begun_for_one_feature_panics_at_its_finish() {
    let mut registry = Registry::new(&fakes::CATALOG, &Switches::default());
    let (ping, _) = registry.enabled().next().expect("ping starts on");
    let (first, second) = (registry.begin(ping), registry.begin(ping));
    registry.finish(first.expect("dormant"), FeatureHandle::default());
    registry.finish(second.expect("dormant"), FeatureHandle::default());
}

#[gpui::test]
#[should_panic(expected = "ping_fake is not dormant at its finish")]
fn a_finish_after_a_switch_off_panics(cx: &mut TestAppContext) {
    let (fs, window, mut visual) =
        shell_with(cx, Registry::new(&fakes::CATALOG, &Switches::default()));
    let begun = window
        .update(&mut visual, |shell, _, _| {
            let features = &shell.panes().features;
            let (ping, _) = features.enabled().next().expect("ping starts on");
            features.begin(ping)
        })
        .unwrap()
        .expect("dormant");
    switch(&fs, "ping_fake", false, &mut visual);

    window
        .update(&mut visual, |shell, _, _| {
            let panes = shell.panes.as_mut().expect("a vault is open");
            panes.features.finish(begun, FeatureHandle::default());
        })
        .unwrap();
}

/// A shell whose one feature wires `foreign` when the first frame is drawn.
fn wire_foreign(foreign: Foreign, cx: &mut TestAppContext) {
    wiring::set_foreign(foreign);
    let features = Registry::new(&FOREIGN_CATALOG, &Switches::default());
    let (_fs, _window, visual) = shell_with(cx, features);
    visual.run_until_parked();
}

#[gpui::test]
#[should_panic(expected = "PingFake is not a command of foreign_fake")]
fn a_command_outside_the_manifest_is_refused(cx: &mut TestAppContext) {
    wire_foreign(Foreign::Command, cx);
}

#[gpui::test]
#[should_panic(expected = "is not a pane of foreign_fake")]
fn a_pane_outside_the_manifest_is_refused(cx: &mut TestAppContext) {
    wire_foreign(Foreign::Pane, cx);
}

#[gpui::test]
#[should_panic(expected = "is not a layer of foreign_fake")]
fn a_layer_outside_the_manifest_is_refused(cx: &mut TestAppContext) {
    wire_foreign(Foreign::Layer, cx);
}

/// A shell whose one feature wires its manifest's items `times` when the first frame is drawn.
fn wire_count(times: Times, cx: &mut TestAppContext) {
    wiring::set_times(times);
    let features = Registry::new(&COUNT_CATALOG, &Switches::default());
    let (_fs, _window, visual) = shell_with(cx, features);
    visual.run_until_parked();
}

#[gpui::test]
#[should_panic(expected = "count_fake does not wire its command count_fake::CountFake")]
fn an_activation_missing_a_declared_command_is_refused(cx: &mut TestAppContext) {
    wire_count(
        Times {
            commands: 0,
            ..ONCE
        },
        cx,
    );
}

#[gpui::test]
#[should_panic(expected = "count_fake does not register its pane count_fake")]
fn an_activation_missing_a_declared_pane_is_refused(cx: &mut TestAppContext) {
    wire_count(Times { panes: 0, ..ONCE }, cx);
}

#[gpui::test]
#[should_panic(expected = "count_fake does not listen to its layer marks")]
fn an_activation_missing_a_declared_layer_is_refused(cx: &mut TestAppContext) {
    wire_count(Times { layers: 0, ..ONCE }, cx);
}

#[gpui::test]
#[should_panic(expected = "count_fake wires its command count_fake::CountFake twice")]
fn a_command_wired_twice_is_refused(cx: &mut TestAppContext) {
    wire_count(
        Times {
            commands: 2,
            ..ONCE
        },
        cx,
    );
}

#[gpui::test]
#[should_panic(expected = "count_fake registers its pane count_fake twice")]
fn a_pane_registered_twice_is_refused(cx: &mut TestAppContext) {
    wire_count(Times { panes: 2, ..ONCE }, cx);
}

#[gpui::test]
#[should_panic(expected = "count_fake listens to its layer marks twice")]
fn a_layer_listened_to_twice_is_refused(cx: &mut TestAppContext) {
    wire_count(Times { layers: 2, ..ONCE }, cx);
}
