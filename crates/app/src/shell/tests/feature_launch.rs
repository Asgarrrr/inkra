//! A feature that activates after the first frame: at launch, in a new vault, switched on late
//! (feature registry spec, D6).

use std::path::Path;
use std::sync::Arc;

use futures::executor::block_on;
use gpui::{TestAppContext, VisualTestContext, WindowHandle};
use inkra_vault::Fs;
use inkra_vault::mem_fs::MemFs;

use super::features::{SETTINGS, bind, focus_root, open_b};
use super::open_vault_with;
use crate::feature::{Catalog, Registry, fakes};
use crate::settings::{self, Switches};
use crate::shell::AppShell;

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
