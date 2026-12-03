//! The vault's settings: adopted once the window can show a notice, reloaded when `.inkra/` changes.

use gpui::{AppContext as _, Context, Entity, Window};

use super::AppShell;
use crate::settings::{self, Loaded, Settings};
use crate::theme::{self, picker::ThemeDelegate};
use crate::vault::{ConfigChanged, NoteStore};

impl AppShell {
    /// Merges `loaded` into the adopted settings and hands each reader its value; an equal one changes
    /// nothing, and only a fault the last read did not have shows a notice.
    pub(crate) fn adopt_settings(
        &mut self,
        loaded: Loaded,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let faults = self.settings.adopt(loaded);
        let Settings {
            theme,
            code_block_wrap,
            features,
        } = self.settings.adopted().clone();
        self.apply_switches(&features, window, cx);
        settings::set_code_block_wrap(code_block_wrap, cx);
        // An open picker restores `before` on dismiss, so a reload must update it, not the preview.
        if let Some(picker) = self.modal_picker::<ThemeDelegate>() {
            picker.update(cx, |picker, _| picker.delegate.set_before(theme.theme));
        } else {
            theme::install(theme.theme, cx);
        }
        if !faults.is_empty() {
            self.show_notice(faults.join("; "), None, cx);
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
