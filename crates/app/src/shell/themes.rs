//! The theme picker: the vault's themes listed, the pick adopted and written.

use std::path::PathBuf;
use std::sync::Arc;

use gpui::{App, AppContext as _, Context, SharedString, Window};
use inkra_vault::Fs;

use super::AppShell;
use crate::theme::{
    self, Theme, builtin,
    picker::{SelectTheme, ThemeChosen, ThemeDelegate, ThemeRow},
    store::{self, Choice, Chosen},
};

impl AppShell {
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
        self.theme_listing = Some(listing);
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
        self.toggle_picker(
            window,
            cx,
            None,
            |cx| ThemeDelegate::new(rows, current, before, cx),
            |shell, event: &ThemeChosen, _, cx| shell.choose_theme(&event.0, cx),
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
