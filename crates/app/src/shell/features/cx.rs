//! `FeatureCx`: what a feature reaches once active, in a command, a pick or an event.

use std::ops::Range;

use gpui::{Context, Entity, EventEmitter, Window};
use inkra_text::ByteOffset;
use inkra_vault::{EntryId, Vault};

use super::Call;
use crate::feature::FeatureIx;
use crate::index::IndexSync;
use crate::open::Open;
use crate::picker::{Picker, PickerDelegate};
use crate::shell::AppShell;

/// Reads and acts; nothing here adds to the feature's handle.
pub(crate) struct FeatureCx<'a, 'b> {
    pub(super) shell: &'a mut AppShell,
    pub(super) window: &'a mut Window,
    pub(super) cx: &'a mut Context<'b, AppShell>,
    pub(super) feature: FeatureIx,
    /// The shell's vault's, cloned where the context is built: a feature exists only with a vault.
    pub(super) index: Entity<IndexSync>,
    pub(super) vault: Entity<Vault>,
}

impl FeatureCx<'_, '_> {
    pub(crate) fn update<T: 'static, R>(
        &mut self,
        entity: &Entity<T>,
        f: impl FnOnce(&mut T, &mut Context<T>) -> R,
    ) -> R {
        entity.update(self.cx, f)
    }

    pub(crate) fn index(&self) -> Entity<IndexSync> {
        self.index.clone()
    }

    pub(crate) fn vault(&self) -> Entity<Vault> {
        self.vault.clone()
    }

    /// What the last `NoteShown` carried.
    pub(crate) fn shown(&self) -> Option<EntryId> {
        self.shell.shown_file
    }

    pub(crate) fn recent(&self) -> Vec<EntryId> {
        self.shell.recent.clone()
    }

    /// Deferred out of the window's lease, so opening the note showing can select `at` and focus it (`show_file`).
    pub(crate) fn open(&mut self, file: EntryId, at: Option<Range<ByteOffset>>, open: Open) {
        let shell = self.cx.weak_entity();
        self.cx.defer(move |cx| {
            shell
                .update(cx, |shell, cx| shell.open(file, at, open, cx))
                .ok();
        });
    }

    /// Opens a modal owned by the feature, or closes one of the same kind; switching the feature off
    /// closes it. Each `E` reaches `on_pick` while it is on.
    pub(crate) fn toggle_picker<D, E: 'static>(
        &mut self,
        delegate: impl FnOnce(&mut Context<Picker<D>>) -> D,
        on_pick: impl Fn(&E, &mut FeatureCx) + 'static,
    ) where
        D: PickerDelegate,
        Picker<D>: EventEmitter<E>,
    {
        let feature = self.feature;
        self.shell.toggle_picker(
            self.window,
            self.cx,
            Some(feature),
            delegate,
            move |shell, event: &E, window, cx| {
                shell.timed(feature, Call::OnPick, window, cx, |mut fcx| {
                    on_pick(event, &mut fcx);
                });
            },
        );
    }
}
