//! A feature that activates after the first frame: at launch, in a new vault, switched on late
//! (feature registry spec, D6).

use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{TestAppContext, VisualTestContext, WindowHandle};
use inkra_vault::Fs;
use inkra_vault::mem_fs::MemFs;

use super::features::{SETTINGS, bind, focus_root, open_b};
use super::{open_vault_with, vault_switches};
use crate::feature::{BUILTIN, Catalog, FeatureId, Manifest, Registry, fakes};
use crate::settings::Switches;
use crate::shell::AppShell;
use crate::timeline::Timeline;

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
    let switches = vault_switches(&*fs);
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

/// The launch line names each feature the launch activated, so `bench-compare.sh` shows its cost.
#[gpui::test]
fn the_launch_line_names_the_feature_it_activated(cx: &mut TestAppContext) {
    let (_fs, _window, mut visual) = eager_shell(cx, None);
    visual.update(|_, cx| cx.set_global(Timeline::new(Instant::now())));

    visual.run_until_parked();

    let line = visual.update(|_, cx| cx.global::<Timeline>().line());
    assert!(line.contains("activated eager_fake "), "{line}");
}

/// The launch turn runs every due activation at once, so the launch budget's figure covers it.
#[gpui::test]
fn the_launch_turn_counts_in_the_longest_turn(cx: &mut TestAppContext) {
    // Far above a one-note vault's index turns, which count in the same figure.
    const WORK: Duration = Duration::from_millis(10);
    static SLOW_EAGER_FAKE: Manifest = Manifest {
        id: FeatureId::new("slow_eager_fake"),
        default_on: true,
        after_first_frame: true,
        commands: &[],
        panes: &[],
        layers: &[],
        activate: |_| std::thread::sleep(WORK),
    };
    static SLOW_EAGER: Catalog = Catalog::new(&[&SLOW_EAGER_FAKE]);
    let fs = Arc::new(MemFs::new());
    fs.insert_file("/vault/a.md", "alpha");
    let features = Registry::new(&SLOW_EAGER, &Switches::default());
    let (window, _sidebar, _notes) = open_vault_with(cx, fs as Arc<dyn Fs>, features);
    let mut visual = VisualTestContext::from_window(window.into(), cx);
    visual.update(|_, cx| cx.set_global(Timeline::new(Instant::now())));

    visual.run_until_parked();

    let longest = visual.update(|_, cx| cx.global::<Timeline>().longest_turn());
    assert!(longest >= WORK, "longest turn {longest:?}");
}

/// Registry spec, D11's first gate, on the built-in catalog: its panes and its `after_first_frame`
/// features all wait for the launch task.
#[gpui::test]
fn no_built_in_feature_activates_before_the_first_frame(cx: &mut TestAppContext) {
    let fs = Arc::new(MemFs::new());
    fs.insert_file("/vault/a.md", "alpha");
    let on: Vec<_> = BUILTIN
        .manifests()
        .iter()
        .map(|manifest| format!(r#""{}":true"#, manifest.id.name()))
        .collect();
    fs.insert_file(SETTINGS, format!(r#"{{"features":{{{}}}}}"#, on.join(",")));
    let features = Registry::new(&BUILTIN, &vault_switches(&*fs));
    assert_eq!(features.enabled().count(), BUILTIN.manifests().len());
    cx.update(|cx| cx.set_global(Timeline::new(Instant::now())));
    let (window, _sidebar, _notes) = open_vault_with(cx, Arc::clone(&fs) as Arc<dyn Fs>, features);
    let mut visual = VisualTestContext::from_window(window.into(), cx);
    let none = |visual: &mut VisualTestContext| {
        visual.update(|_, cx| cx.global::<Timeline>().line().ends_with("activated -"))
    };
    assert!(
        none(&mut visual),
        "a feature activated before the first frame"
    );

    visual.run_until_parked();

    assert!(!none(&mut visual), "the launch task activated nothing");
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
fn another_switch_leaves_an_active_eager_feature_alone(cx: &mut TestAppContext) {
    static EAGER_AND_PING: Catalog = Catalog::new(&[&fakes::EAGER_FAKE, &fakes::PING_FAKE]);
    let fs = Arc::new(MemFs::new());
    fs.insert_file("/vault/a.md", "alpha");
    cx.update(bind);
    let features = Registry::new(&EAGER_AND_PING, &Switches::default());
    let (window, _sidebar, _notes) = open_vault_with(cx, Arc::clone(&fs) as Arc<dyn Fs>, features);
    let visual = VisualTestContext::from_window(window.into(), cx);
    visual.run_until_parked();
    assert_eq!(fakes::eager_count(), 1);

    fs.insert_file(SETTINGS, r#"{"features":{"ping_fake":false}}"#);
    visual.run_until_parked();
    assert_eq!(fakes::eager_count(), 1);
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
