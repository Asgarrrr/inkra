//! Which features are on in a shell, and what each active one holds.

use std::any::TypeId;
use std::rc::Rc;

use gpui::{AnyEntity, Subscription};
use inkra_layout::ViewId;

use super::{BUILTIN, Catalog, Manifest};
use crate::pane::{PaneDecl, UnitAction};
use crate::settings::Switches;
use crate::shell::FeatureCx;

pub(crate) type Handler = dyn Fn(&mut FeatureCx);

pub(crate) struct Registry {
    catalog: &'static Catalog,
    /// Index-aligned with `catalog`.
    slots: Vec<Slot>,
    /// The shell's first frame is drawn: an `after_first_frame` feature switched on activates at once.
    launched: bool,
}

/// A feature of one registry: its position in that registry's catalog. Only the registry makes one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FeatureIx(usize);

/// A dormant feature's activation under way; `finish` takes it once.
pub(crate) struct Begun(FeatureIx);

impl Begun {
    pub(crate) fn feature(&self) -> FeatureIx {
        self.0
    }
}

pub(crate) enum Slot {
    Off,
    /// On, not yet activated: its first command activates it.
    Dormant,
    Active(FeatureHandle),
}

/// What one `apply` changed for one feature.
pub(crate) enum Switched {
    On(FeatureIx),
    /// The handle it held if it was active.
    Off(FeatureIx, Option<FeatureHandle>),
}

/// Dropped when the feature is switched off, and its entities with it.
#[derive(Default)]
pub(crate) struct FeatureHandle {
    handlers: Vec<(TypeId, Rc<Handler>)>,
    entities: Vec<AnyEntity>,
    subscriptions: Vec<Subscription>,
}

impl FeatureHandle {
    pub(crate) fn on(&mut self, action: TypeId, handler: Rc<Handler>) {
        self.handlers.push((action, handler));
    }

    pub(crate) fn hold(&mut self, entity: AnyEntity) {
        self.entities.push(entity);
    }

    pub(crate) fn keep(&mut self, subscription: Subscription) {
        self.subscriptions.push(subscription);
    }
}

fn wanted(manifest: &Manifest, switches: &Switches) -> bool {
    switches
        .get(manifest.id.name())
        .unwrap_or(manifest.default_on)
}

impl Registry {
    pub(crate) fn new(catalog: &'static Catalog, switches: &Switches) -> Self {
        let registered: Vec<&'static str> = gpui::generate_list_of_all_registered_actions()
            .map(|action| action.name)
            .collect();
        catalog.assert_namespaces(&registered);
        if let Some(action) = catalog.shared_action() {
            panic!("two commands or move actions share {action}");
        }
        let slots = catalog
            .manifests()
            .iter()
            .map(|manifest| {
                if wanted(manifest, switches) {
                    Slot::Dormant
                } else {
                    Slot::Off
                }
            })
            .collect();
        Self {
            catalog,
            slots,
            launched: false,
        }
    }

    pub(crate) fn disabled(catalog: &'static Catalog) -> Self {
        Self {
            catalog,
            slots: catalog.manifests().iter().map(|_| Slot::Off).collect(),
            launched: false,
        }
    }

    pub(crate) fn catalog(&self) -> &'static Catalog {
        self.catalog
    }

    /// Each feature with its manifest and slot, in catalog order.
    fn features(&self) -> impl Iterator<Item = (FeatureIx, &'static Manifest, &Slot)> + '_ {
        let manifests = self.catalog.manifests().iter().copied();
        manifests
            .zip(&self.slots)
            .enumerate()
            .map(|(i, (manifest, slot))| (FeatureIx(i), manifest, slot))
    }

    pub(crate) fn enabled(&self) -> impl Iterator<Item = (FeatureIx, &'static Manifest)> + '_ {
        self.features()
            .filter(|(_, _, slot)| !matches!(slot, Slot::Off))
            .map(|(feature, manifest, _)| (feature, manifest))
    }

    /// Each enabled feature's panes, in catalog order.
    pub(crate) fn panes(&self) -> impl Iterator<Item = &'static PaneDecl> + '_ {
        self.enabled()
            .flat_map(|(_, manifest)| manifest.panes.iter().copied())
    }

    /// The feature that declares `view`; `None` if it is core.
    pub(crate) fn owner(&self, view: ViewId) -> Option<FeatureIx> {
        self.features()
            .find(|(_, manifest, _)| manifest.panes.iter().any(|pane| pane.id == view))
            .map(|(feature, _, _)| feature)
    }

    pub(crate) fn launch(&mut self) {
        self.launched = true;
    }

    /// The `after_first_frame` features that `begin`, once launched; none before.
    pub(crate) fn due(&self) -> Vec<Begun> {
        if !self.launched {
            return Vec::new();
        }
        self.features()
            .filter(|(_, manifest, _)| manifest.after_first_frame)
            .filter_map(|(feature, _, _)| self.begin(feature))
            .collect()
    }

    /// Each feature whose switch changed, in catalog order.
    pub(crate) fn apply(&mut self, switches: &Switches) -> Vec<Switched> {
        let mut changed = Vec::new();
        let manifests = self.catalog.manifests().iter();
        for (i, (manifest, slot)) in manifests.zip(&mut self.slots).enumerate() {
            let wanted = wanted(manifest, switches);
            if wanted == matches!(slot, Slot::Off) {
                let new = if wanted { Slot::Dormant } else { Slot::Off };
                let feature = FeatureIx(i);
                changed.push(match std::mem::replace(slot, new) {
                    Slot::Off => Switched::On(feature),
                    Slot::Dormant => Switched::Off(feature, None),
                    Slot::Active(handle) => Switched::Off(feature, Some(handle)),
                });
            }
        }
        changed
    }

    /// `None` unless the feature is dormant: an off or active feature cannot activate.
    pub(crate) fn begin(&self, feature: FeatureIx) -> Option<Begun> {
        matches!(self.slot(feature), Slot::Dormant).then_some(Begun(feature))
    }

    /// The one writer of `Active`.
    ///
    /// # Panics
    /// If the slot is no longer dormant: a second `Begun` for the feature, or a switch-off since.
    pub(crate) fn finish(&mut self, Begun(feature): Begun, handle: FeatureHandle) {
        let slot = &mut self.slots[feature.0];
        assert!(
            matches!(slot, Slot::Dormant),
            "{} is not dormant at its finish",
            self.catalog.manifests()[feature.0].id.name()
        );
        *slot = Slot::Active(handle);
    }

    pub(crate) fn manifest(&self, feature: FeatureIx) -> &'static Manifest {
        self.catalog.manifests()[feature.0]
    }

    pub(crate) fn slot(&self, feature: FeatureIx) -> &Slot {
        &self.slots[feature.0]
    }

    /// `None` unless the feature is active and handles `action`. Silent for an off feature, whose
    /// command a palette opened before the switch can still run; logged for an active one.
    pub(crate) fn handler(&self, feature: FeatureIx, action: UnitAction) -> Option<Rc<Handler>> {
        let Slot::Active(handle) = self.slot(feature) else {
            return None;
        };
        let handler = handle
            .handlers
            .iter()
            .find(|(type_id, _)| *type_id == action.type_id())
            .map(|(_, handler)| handler.clone());
        if handler.is_none() {
            let name = action.build().name();
            let id = self.manifest(feature).id;
            log::warn!("feature {} has no handler for {name}", id.name());
        }
        handler
    }
}

impl Default for Registry {
    fn default() -> Self {
        Self::new(&BUILTIN, &Switches::default())
    }
}
