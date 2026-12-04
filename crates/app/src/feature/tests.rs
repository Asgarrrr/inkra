use std::hint::black_box;

use gpui::KeyBindingContextPredicate;

use super::fakes::{
    CATALOG, CLASH_FAKE, EAGER_CATALOG, PANE_CATALOG, PANE_FAKE_DECL, TODO_CATALOG,
};
use super::{BUILTIN, Catalog, FeatureId, Manifest};
use crate::decorations::{LayerDecl, LayerId};
use crate::pane::PaneDecl;
use crate::shell::FILES_PANE;

/// Every catalog a shell is built from.
fn catalogs() -> [&'static Catalog; 5] {
    [
        &BUILTIN,
        &CATALOG,
        &EAGER_CATALOG,
        &PANE_CATALOG,
        &TODO_CATALOG,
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
        buttons: &[],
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

#[test]
fn every_feature_command_is_a_unit_action() {
    let manifests = catalogs().into_iter().flat_map(Catalog::manifests);
    for manifest in manifests.copied().chain([&CLASH_FAKE]) {
        for decl in manifest.commands {
            let action = (decl.action)();
            assert_eq!(
                std::mem::size_of_val(&*action),
                0,
                "{}: {}",
                manifest.id.name(),
                action.name()
            );
        }
    }
}

#[test]
fn every_contributed_button_runs_a_command_of_its_feature() {
    for manifest in BUILTIN.manifests() {
        for contributed in manifest.buttons {
            let action = (contributed.button.action)().as_any().type_id();
            assert!(
                manifest
                    .commands
                    .iter()
                    .any(|decl| (decl.action)().as_any().type_id() == action),
                "{}: {}",
                manifest.id.name(),
                contributed.button.id
            );
        }
    }
}

#[test]
#[should_panic(expected = "a feature id matches [a-z_]+")]
fn an_id_outside_the_key_context_form_is_refused() {
    FeatureId::new(black_box("Quick open"));
}

#[test]
#[should_panic(expected = "two features share an id")]
fn a_catalog_with_one_id_twice_is_refused() {
    catalog(vec![manifest("twin"), manifest("other"), manifest("twin")]);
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
