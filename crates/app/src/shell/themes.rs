//! The vault's settings: adopted once the window can show a notice, reloaded when its files change; the theme picker.

use std::path::PathBuf;
use std::sync::Arc;

use gpui::{App, AppContext as _, Context, SharedString, Window};
use inkra_vault::{Fs, RelPath};

use super::AppShell;
use crate::settings::{self, Loaded, Settings};
use crate::theme::{
    self, Theme, builtin,
    picker::{SelectTheme, ThemeChosen, ThemeDelegate, ThemeRow},
    store::{self, Choice, Chosen},
};

impl AppShell {
    /// Merges `loaded` into the adopted settings and hands each reader its value; an equal one changes nothing.
    pub(crate) fn adopt_settings(
        &mut self,
        loaded: Loaded,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.settings.adopt(loaded.settings);
        let Settings {
            theme,
            code_block_wrap,
            features,
        } = self.settings.adopted().clone();
        self.apply_switches(&features, window, cx);
        theme::set_code_block_wrap(code_block_wrap, cx);
        // An open picker restores `before` on dismiss, so a reload must update it, not the preview.
        if let Some(picker) = self.modal_picker::<ThemeDelegate>() {
            picker.update(cx, |picker, _| picker.delegate.set_before(theme.theme));
        } else {
            theme::install(theme.theme, cx);
        }
        if !loaded.notices.is_empty() {
            self.show_notice(loaded.notices.join("; "), None, cx);
        }
    }

    /// Our own write's echo reloads equal colours, which `install` ignores.
    pub(super) fn config_changed(
        &mut self,
        paths: &[RelPath],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let choice = &self.settings.adopted().theme.choice;
        if !paths.iter().any(|path| store::concerns(choice, path)) {
            return;
        }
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

    pub(super) fn select_theme(
        &mut self,
        _: &SelectTheme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((fs, root)) = self.vault_root(cx) else {
            self.open_theme_picker(Vec::new(), window, cx);
            return;
        };
        let listing = cx.spawn_in(window, async move |shell, cx| {
            let listed = cx
                .background_spawn(async move { store::list(&*fs, &root).await })
                .await;
            shell
                .update_in(cx, |shell, window, cx| {
                    shell.open_theme_picker(listed, window, cx);
                })
                .ok();
        });
        self.themes.listing(listing);
    }

    fn open_theme_picker(
        &mut self,
        listed: Vec<(SharedString, Arc<Theme>)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let builtins =
            builtin::all().map(|(name, theme)| (SharedString::from(name), theme.clone()));
        let mut rows = vec![ThemeRow {
            label: "System".into(),
            chosen: Chosen::default(),
        }];
        rows.extend(
            builtins
                .into_iter()
                .chain(listed)
                .map(|(name, theme)| ThemeRow {
                    label: name.clone(),
                    chosen: Chosen {
                        choice: Choice::Named(name),
                        theme: Some(theme),
                    },
                }),
        );
        let current = self.settings.adopted().theme.choice.clone();
        let before = (!theme::follows_system(cx)).then(|| theme::current(cx).clone());
        self.toggle_picker_with(
            window,
            cx,
            |cx| ThemeDelegate::new(rows, current, before, cx),
            |shell, event: &ThemeChosen, cx| shell.choose_theme(&event.0, cx),
        );
    }

    fn choose_theme(&mut self, chosen: &Chosen, cx: &mut Context<Self>) {
        let vault = self.vault_root(cx);
        self.settings
            .pick(chosen.clone(), vault, cx, |shell, text, cx| {
                shell.show_notice(text, None, cx);
            });
    }

    pub(super) fn vault_root(&self, cx: &App) -> Option<(Arc<dyn Fs>, PathBuf)> {
        let notes = self.notes.read(cx);
        let root = notes.vault()?.read(cx).root().to_path_buf();
        Some((notes.fs(), root))
    }
}
