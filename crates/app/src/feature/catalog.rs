//! A list of manifests whose string rules held when the crate compiled (feature registry spec, D3).

use inkra_layout::ViewId;

use super::{CommandDecl, Manifest};
use crate::pane::{CORE_PANES, PaneDecl, UnitAction};

pub(crate) struct Catalog(&'static [&'static Manifest]);

impl Catalog {
    /// Evaluated in a `static`, so a broken rule fails the build.
    pub(crate) const fn new(manifests: &'static [&'static Manifest]) -> Self {
        let mut rest = manifests;
        while let [manifest, later @ ..] = rest {
            check_layers(manifest);
            check_panes(manifest, later);
            check_buttons(manifest, manifests);
            let mut others = later;
            while let [other, tail @ ..] = others {
                assert!(
                    !same(manifest.id.name(), other.id.name()),
                    "two features share an id"
                );
                others = tail;
            }
            rest = later;
        }
        Self(manifests)
    }

    pub(crate) fn manifests(&self) -> &'static [&'static Manifest] {
        self.0
    }

    /// No two of the catalog's commands and move actions share an action type: gpui runs the first
    /// listener of a type, so the second would never run. `TypeId ==` is not `const`, so this runs
    /// when a registry is built.
    pub(crate) fn assert_distinct_actions(&self) {
        let mut actions: Vec<UnitAction> = self.0.iter().copied().flat_map(actions).collect();
        actions.sort_unstable_by_key(|action| action.type_id());
        let shared = actions
            .windows(2)
            .find(|pair| pair[0].type_id() == pair[1].type_id());
        if let Some(pair) = shared {
            panic!(
                "two commands or move actions share {}",
                pair[0].build().name()
            );
        }
    }

    /// A feature's namespace, `<feature id>::`, holds exactly its manifest's actions: each one lies
    /// in it, and `registered`, every action name gpui knows, adds none to it.
    pub(crate) fn assert_namespaces(&self, registered: &[&'static str]) {
        for manifest in self.0 {
            let owner = manifest.id.name();
            let declared: Vec<&str> = actions(manifest)
                .map(|action| action.build().name())
                .collect();
            if let Some(name) = declared.iter().find(|name| !in_namespace(name, owner)) {
                panic!("{name} lies outside the namespace of its feature, {owner}::");
            }
            let undeclared = registered
                .iter()
                .find(|name| in_namespace(name, owner) && !declared.contains(name));
            if let Some(name) = undeclared {
                panic!(
                    "the manifest of {owner} does not declare {name}, which lies in its namespace"
                );
            }
        }
    }
}

fn in_namespace(name: &str, owner: &str) -> bool {
    name.strip_prefix(owner)
        .is_some_and(|rest| rest.starts_with("::"))
}

/// Each command's action, then each pane's move action.
fn actions(manifest: &'static Manifest) -> impl Iterator<Item = UnitAction> {
    let commands = manifest.commands.iter().map(CommandDecl::action);
    commands.chain(manifest.panes.iter().map(|pane| pane.move_action))
}

const fn check_layers(manifest: &Manifest) {
    assert!(
        manifest.layers.is_empty() || manifest.after_first_frame,
        "a feature with layers activates after the first frame"
    );
    let mut layers = manifest.layers;
    while let [layer, rest @ ..] = layers {
        assert!(
            same(layer.id.feature().name(), manifest.id.name()),
            "a layer is its own manifest's"
        );
        let mut others = rest;
        while let [other, tail @ ..] = others {
            assert!(
                !same(layer.id.name(), other.id.name()),
                "two layers of a feature share a name"
            );
            others = tail;
        }
        layers = rest;
    }
}

/// `manifest`'s panes against the core panes, its own others, and every pane of `later`.
const fn check_panes(manifest: &Manifest, later: &[&Manifest]) {
    let mut panes = manifest.panes;
    while let [pane, rest @ ..] = panes {
        assert!(
            !holds(CORE_PANES, pane.id),
            "a feature pane takes a core pane's view id"
        );
        let mut shared = holds(rest, pane.id);
        let mut others = later;
        while let [other, tail @ ..] = others {
            shared = shared || holds(other.panes, pane.id);
            others = tail;
        }
        assert!(!shared, "two panes share a view id");
        panes = rest;
    }
}

/// Every pane's header draws the enabled features' buttons, so a button names a pane of the core or
/// of `manifests`; on any other it would never be drawn.
const fn check_buttons(manifest: &Manifest, manifests: &[&Manifest]) {
    let mut commands = manifest.commands;
    while let [command, rest @ ..] = commands {
        let mut buttons = command.buttons();
        while let [button, tail @ ..] = buttons {
            let mut drawn = holds(CORE_PANES, button.pane);
            let mut others = manifests;
            while let [other, later @ ..] = others {
                drawn = drawn || holds(other.panes, button.pane);
                others = later;
            }
            assert!(
                drawn,
                "a button's pane is neither a core pane nor a catalog pane"
            );
            buttons = tail;
        }
        commands = rest;
    }
}

const fn holds(mut panes: &[&PaneDecl], view: ViewId) -> bool {
    while let [pane, rest @ ..] = panes {
        if same(pane.id.name(), view.name()) {
            return true;
        }
        panes = rest;
    }
    false
}

/// `==` on `str` is not `const`.
const fn same(a: &str, b: &str) -> bool {
    let (mut a, mut b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    while let ([x, a_rest @ ..], [y, b_rest @ ..]) = (a, b) {
        if *x != *y {
            return false;
        }
        (a, b) = (a_rest, b_rest);
    }
    true
}
