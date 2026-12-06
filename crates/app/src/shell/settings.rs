//! The vault's settings: adopted once the window can show a notice, reloaded when `.inkra/` changes.

use gpui::{AppContext as _, Context, Entity, Window};

use super::AppShell;
use crate::settings::{self, Loaded};
use crate::theme::{self, picker::ThemeDelegate};
use crate::vault::{ConfigChanged, NoteStore};

impl AppShell {
    /// Merges `loaded` into the adopted settings and hands each reader its value; an equal one changes
    /// nothing. A new fault, or the banner's fault fixed, moves the banner on to the next untold one,
    /// or closes it; a banner from elsewhere only gives way to a new fault. A switch the catalog
    /// does not declare is one more fault of the read: `settings` does not see the catalog.
    pub(crate) fn adopt_settings(
        &mut self,
        mut loaded: Loaded,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let manifests = self.catalog.manifests();
        loaded.tell_undeclared(|id| manifests.iter().any(|manifest| manifest.id.name() == id));
        let shown = self.notice.as_ref().map(|notice| notice.text.as_ref());
        let moves_on = self.settings.adopt(loaded, shown);
        let adopted = self.settings.adopted().clone();
        self.apply_switches(&adopted.features, window, cx);
        let theme = settings::hand_out(&adopted, cx);
        // An open picker restores `before` on dismiss, so a reload must update it, not the preview.
        if let Some(picker) = self.modal_picker::<ThemeDelegate>() {
            picker.update(cx, |picker, _| picker.delegate.set_before(theme));
        } else {
            theme::install(theme, cx);
        }
        if moves_on {
            self.clear_notice(cx);
        }
    }

    /// Every change under `.inkra/` reloads; our own write's echo reloads equal colours, which `install` ignores.
    pub(super) fn config_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((fs, root)) = self.vault_root(cx) else {
            return;
        };
        let base = self.settings.file().clone();
        self.settings
            .reload(cx.spawn_in(window, async move |shell, cx| {
                let loaded = cx
                    .background_spawn(async move { settings::load(&*fs, &root, &base).await })
                    .await;
                shell
                    .update_in(cx, |shell, window, cx| {
                        shell.adopt_settings(loaded, window, cx);
                    })
                    .ok();
            }));
    }

    pub(super) fn watch_config(
        notes: &Entity<NoteStore>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.subscribe_in(
            notes,
            window,
            |shell, _notes, _: &ConfigChanged, window, cx| {
                shell.config_changed(window, cx);
            },
        )
        .detach();
    }
}
