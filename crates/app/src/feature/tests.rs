use std::hint::black_box;
use std::path::Path;

use futures::executor::block_on;
use gpui::KeyBindingContextPredicate;
use inkra_layout::ViewId;
use inkra_vault::mem_fs::MemFs;

use super::fakes::late::LATE_CATALOG;
use super::fakes::wiring::{COUNT_CATALOG, FOREIGN_CATALOG, HOLD_CATALOG, PICK_CATALOG};
use super::fakes::{
    CATALOG, EAGER_CATALOG, MovePaneFakeToOtherDock, PANE_CATALOG, PANE_FAKE_DECL, PANE_FAKE_VIEW,
    PING_FAKE, PingFake, SLOW_CATALOG, TODO_CATALOG, TODO_FAKE, TYPED_CATALOG,
};
use super::registry::Slot;
use super::{
    BUILTIN, Catalog, CommandDecl, FeatureHandle, FeatureId, Manifest, Registry, Switched,
};
use crate::decorations::{LayerDecl, LayerId};
use crate::pane::{PaneButton, PaneDecl, UnitAction};
use crate::settings::{self, Settings, Switches};
use crate::shell::FILES_PANE;
use crate::ui::IconName;

/// The built-in catalog and every fake one.
fn catalogs() -> [&'static Catalog; 12] {
    [
        &BUILTIN,
        &CATALOG,
        &EAGER_CATALOG,
        &SLOW_CATALOG,
        &TYPED_CATALOG,
        &LATE_CATALOG,
        &PANE_CATALOG,
        &TODO_CATALOG,
        &HOLD_CATALOG,
        &FOREIGN_CATALOG,
        &PICK_CATALOG,
        &COUNT_CATALOG,
    ]
}

/// A manifest that breaks no rule, to change one field of.
fn manifest(id: &'static str) -> Manifest {
    Manifest {
        id: FeatureId::new(id),
        default_on: true,
        after_first_frame: false,
        commands: &[],
        panes: &[],
        layers: &[],
        activate: |_| {},
    }
}

/// `manifests` checked at run time, as a `static` checks them at build time.
fn catalog(manifests: Vec<Manifest>) -> Catalog {
    let manifests: Vec<&'static Manifest> = manifests
        .into_iter()
        .map(|manifest| &*Box::leak(Box::new(manifest)))
        .collect();
    Catalog::new(manifests.leak())
}

fn panes(decls: &[&'static PaneDecl]) -> &'static [&'static PaneDecl] {
    decls.to_vec().leak()
}

fn layers(ids: &[LayerId]) -> &'static [LayerDecl] {
    ids.iter()
        .map(|&id| LayerDecl { id, open: None })
        .collect::<Vec<_>>()
        .leak()
}

/// `FeatureId::new` holds `[a-z_]+` at build time; this proves gpui reads that as one identifier.
#[test]
fn every_feature_id_is_a_key_context_identifier() {
    for manifest in catalogs().into_iter().flat_map(Catalog::manifests) {
        let context = format!("AppShell && {}", manifest.id.name());
        assert!(
            KeyBindingContextPredicate::parse(&context).is_ok(),
            "{context}"
        );
    }
}

#[derive(Clone, Default, PartialEq, Debug, gpui::Action)]
#[action(namespace = feature_tests, no_json)]
struct CarriesData(usize);

#[test]
#[should_panic(expected = "a command or move action is a unit action")]
fn an_action_with_data_is_refused() {
    UnitAction::of::<CarriesData>();
}

/// A registry on `manifests`, which checks their action types as a shell's does at launch.
fn registry(manifests: Vec<Manifest>) -> Registry {
    let catalog = Box::leak(Box::new(catalog(manifests)));
    Registry::new(catalog, &Switches::default())
}

#[test]
#[should_panic(expected = "two commands or move actions share pane_fake::MovePaneFakeToOtherDock")]
fn a_command_on_its_own_pane_s_move_action_is_refused() {
    registry(vec![Manifest {
        commands: vec![CommandDecl::new::<MovePaneFakeToOtherDock>(&[])].leak(),
        panes: panes(&[&PANE_FAKE_DECL]),
        ..manifest("pane_fake")
    }]);
}

/// The sidebar listens to `Rename` while it has focus, so the command would die there.
#[test]
#[should_panic(expected = "sidebar::Rename lies outside")]
fn a_command_on_a_core_view_s_action_is_refused() {
    registry(vec![Manifest {
        commands: vec![CommandDecl::new::<crate::sidebar::Rename>(&[])].leak(),
        ..manifest("quick_open")
    }]);
}

/// The sidebar listens to `Rename` while it has focus: a feature named after its namespace would
/// share that listener.
#[test]
#[should_panic(expected = "the manifest of sidebar does not declare sidebar::")]
fn a_feature_named_after_a_core_namespace_is_refused() {
    registry(vec![Manifest {
        commands: vec![CommandDecl::new::<crate::sidebar::Rename>(&[])].leak(),
        ..manifest("sidebar")
    }]);
}

/// `pane` only starts the namespace `pane_fake`.
#[test]
#[should_panic(expected = "pane_fake::MovePaneFakeToOtherDock lies outside")]
fn a_pane_moved_outside_its_feature_s_namespace_is_refused() {
    registry(vec![Manifest {
        panes: panes(&[&PANE_FAKE_DECL]),
        ..manifest("pane")
    }]);
}

/// `fake` only ends the namespace `pane_fake`.
#[test]
#[should_panic(expected = "pane_fake::MovePaneFakeToOtherDock lies outside")]
fn a_pane_moved_into_a_namespace_ending_with_its_feature_s_id_is_refused() {
    registry(vec![Manifest {
        panes: panes(&[&PANE_FAKE_DECL]),
        ..manifest("fake")
    }]);
}

/// `text` only starts the namespace `text_input`, whose actions gpui has registered.
#[test]
fn a_feature_whose_id_starts_another_namespace_is_accepted() {
    let registry = registry(vec![manifest("text")]);
    let ids: Vec<&str> = registry
        .enabled()
        .map(|(_, manifest)| manifest.id.name())
        .collect();
    assert_eq!(ids, ["text"]);
}

#[test]
#[should_panic(expected = "pane_fake::MovePaneFakeToOtherDock lies outside")]
fn a_second_manifest_outside_its_namespace_is_refused() {
    registry(vec![
        manifest("first"),
        Manifest {
            panes: panes(&[&PANE_FAKE_DECL]),
            ..manifest("second")
        },
    ]);
}

#[test]
#[should_panic(expected = "a feature id matches [a-z_]+")]
fn an_empty_id_is_refused() {
    FeatureId::new(black_box(""));
}

#[test]
#[should_panic(expected = "a feature id matches [a-z_]+")]
fn an_id_with_a_capital_is_refused() {
    FeatureId::new(black_box("QuickOpen"));
}

#[test]
#[should_panic(expected = "a feature id matches [a-z_]+")]
fn an_id_with_a_dash_is_refused() {
    FeatureId::new(black_box("quick-open"));
}

#[test]
#[should_panic(expected = "a feature id matches [a-z_]+")]
fn an_id_with_a_space_is_refused() {
    FeatureId::new(black_box("quick open"));
}

#[test]
#[should_panic(expected = "two features share an id")]
fn a_catalog_with_one_id_twice_is_refused() {
    catalog(vec![manifest("twin"), manifest("other"), manifest("twin")]);
}

#[test]
fn an_id_that_is_a_prefix_of_another_is_accepted() {
    catalog(vec![manifest("mark"), manifest("marks")]);
}

#[test]
#[should_panic(expected = "two panes share a view id")]
fn a_manifest_with_one_pane_twice_is_refused() {
    catalog(vec![Manifest {
        panes: panes(&[&PANE_FAKE_DECL, &PANE_FAKE_DECL]),
        ..manifest("pane_fake")
    }]);
}

#[test]
#[should_panic(expected = "a feature pane takes a core pane's view id")]
fn a_feature_pane_on_a_core_view_is_refused() {
    catalog(vec![Manifest {
        panes: panes(&[&FILES_PANE]),
        ..manifest("files_again")
    }]);
}

#[test]
#[should_panic(expected = "two panes share a view id")]
fn two_features_with_one_pane_are_refused() {
    catalog(vec![
        Manifest {
            panes: panes(&[&PANE_FAKE_DECL]),
            ..manifest("first")
        },
        manifest("between"),
        Manifest {
            panes: panes(&[&PANE_FAKE_DECL]),
            ..manifest("second")
        },
    ]);
}

/// One command, a button on `pane`.
fn button_on(pane: ViewId) -> &'static [CommandDecl] {
    let buttons = vec![PaneButton {
        pane,
        id: "button-fake",
        icon: IconName::Search,
        tooltip: "Button fake",
    }];
    vec![CommandDecl::new::<PingFake>(&[]).with_buttons(buttons.leak())].leak()
}

#[test]
#[should_panic(expected = "a button's pane is neither a core pane nor a catalog pane")]
fn a_button_on_no_pane_is_refused() {
    catalog(vec![Manifest {
        commands: button_on(ViewId::new("nowhere")),
        ..manifest("ping_fake")
    }]);
}

#[test]
fn a_button_on_a_later_feature_s_pane_is_accepted() {
    catalog(vec![
        Manifest {
            commands: button_on(PANE_FAKE_VIEW),
            ..manifest("ping_fake")
        },
        Manifest {
            panes: panes(&[&PANE_FAKE_DECL]),
            ..manifest("pane_fake")
        },
    ]);
}

#[test]
#[should_panic(expected = "two layers of a feature share a name")]
fn two_layers_with_one_name_are_refused() {
    let feature = FeatureId::new("marker");
    let marks = LayerId::new(feature, "marks");
    catalog(vec![Manifest {
        after_first_frame: true,
        layers: layers(&[marks, LayerId::new(feature, "other"), marks]),
        ..manifest("marker")
    }]);
}

#[test]
fn two_layers_with_distinct_names_are_accepted() {
    let feature = FeatureId::new("marker");
    catalog(vec![Manifest {
        after_first_frame: true,
        layers: layers(&[
            LayerId::new(feature, "marks"),
            LayerId::new(feature, "other"),
        ]),
        ..manifest("marker")
    }]);
}

#[test]
#[should_panic(expected = "a layer is its own manifest's")]
fn a_layer_of_another_feature_is_refused() {
    let theirs = LayerId::new(FeatureId::new("theirs"), "marks");
    catalog(vec![Manifest {
        after_first_frame: true,
        layers: layers(&[theirs]),
        ..manifest("mine")
    }]);
}

#[test]
#[should_panic(expected = "a feature with layers activates after the first frame")]
fn a_feature_with_layers_waiting_for_a_command_is_refused() {
    let marks = LayerId::new(FeatureId::new("marker"), "marks");
    catalog(vec![Manifest {
        layers: layers(&[marks]),
        ..manifest("marker")
    }]);
}

/// The switches `features` sets, as `settings.json` holds them.
fn switches(features: &str) -> Switches {
    let fs = MemFs::new();
    let json = format!(r#"{{"features":{features}}}"#);
    fs.insert_file("/vault/.inkra/settings.json", json);
    let loaded = block_on(settings::load(
        &fs,
        Path::new("/vault"),
        &Settings::default(),
    ));
    loaded.settings.features
}

#[test]
fn only_a_dormant_feature_begins_and_finish_makes_it_active() {
    let mut registry = Registry::new(&TODO_CATALOG, &Switches::default());
    let [(ping, _), (todo, _)] = registry.enabled().collect::<Vec<_>>()[..] else {
        panic!("both fakes start on");
    };
    registry.apply(&switches(r#"{"todo_fake":false}"#));
    assert!(registry.begin(todo).is_none(), "an off feature");

    let begun = registry.begin(ping).expect("a dormant feature begins");
    assert!(matches!(registry.slot(ping), Slot::Dormant));
    registry.finish(begun, FeatureHandle::default());
    assert!(matches!(registry.slot(ping), Slot::Active(_)));
    assert!(registry.begin(ping).is_none(), "an active feature");
}

/// A switch that lands before the launch task must not activate a feature before the first frame.
#[test]
fn no_feature_is_due_before_the_launch() {
    let mut registry = Registry::new(&EAGER_CATALOG, &switches(r#"{"eager_fake":false}"#));
    registry.apply(&Switches::default());
    assert!(registry.due().is_empty());

    registry.launch();
    assert_eq!(registry.due().len(), 1);
}

#[test]
fn apply_says_which_way_each_feature_switched() {
    let mut registry = Registry::new(&TODO_CATALOG, &Switches::default());
    let [(ping, _), (todo, _)] = registry.enabled().collect::<Vec<_>>()[..] else {
        panic!("both fakes start on");
    };
    let begun = registry.begin(ping).expect("ping is dormant");
    registry.finish(begun, FeatureHandle::default());
    let off = switches(r#"{"ping_fake":false,"todo_fake":false}"#);

    let switched = registry.apply(&off);
    assert!(
        matches!(&switched[..], [Switched::Off(a, _), Switched::Off(b, _)] if (*a, *b) == (ping, todo))
    );
    assert!(registry.apply(&off).is_empty());

    let switched = registry.apply(&switches(r#"{"todo_fake":true}"#));
    assert!(
        matches!(&switched[..], [Switched::On(a), Switched::On(b)] if (a.id, b.id) == (PING_FAKE.id, TODO_FAKE.id))
    );
    assert!(registry.apply(&Switches::default()).is_empty());
}
