//! A theme choice, resolved to a theme (D2), and the vault's themes.

use std::io::ErrorKind;
use std::path::Path;
use std::sync::Arc;

use gpui::{SharedString, Task};
use inkra_vault::{CONFIG_DIR, Fs, RelPath, VaultError};

pub(crate) use super::file::describe;
use super::{Theme, builtin, file};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) enum Choice {
    #[default]
    System,
    /// A built-in's name, else the stem of a file in `.inkra/themes/`.
    Named(SharedString),
}

impl Choice {
    /// A theme file by this stem is never listed: its name reads as this choice.
    const SYSTEM: &str = "system";

    /// `theme` in `settings.json`; a missing one follows the system.
    pub(crate) fn from_setting(name: Option<&str>) -> Self {
        match name {
            Some(name) if name != Self::SYSTEM => Self::Named(name.to_owned().into()),
            _ => Self::System,
        }
    }

    pub(crate) fn setting(&self) -> &str {
        match self {
            Self::System => Self::SYSTEM,
            Self::Named(name) => name,
        }
    }
}

/// A choice and the theme it resolves to; `None` follows the system.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Chosen {
    pub(crate) choice: Choice,
    pub(crate) theme: Option<Arc<Theme>>,
}

/// The vault's themes, listed before the picker opens.
#[derive(Default)]
pub(crate) struct ThemeStore {
    listing: Option<Task<()>>,
}

impl ThemeStore {
    pub(crate) fn listing(&mut self, task: Task<()>) {
        self.listing = Some(task);
    }
}

/// Whether a change at `path` can change what `choice` resolves to.
pub(crate) fn concerns(choice: &Choice, path: &RelPath) -> bool {
    let config = Path::new(CONFIG_DIR);
    let path = path.as_path();
    if path == config || path == config.join("settings.json") {
        return true;
    }
    match choice {
        Choice::Named(name) if builtin::named(name).is_none() => {
            let themes = config.join("themes");
            path == themes || path == themes.join(format!("{name}.json"))
        }
        Choice::System | Choice::Named(_) => false,
    }
}

/// A vault can come from anywhere, and the first read runs before the window.
pub(crate) const MAX_CONFIG_BYTES: u64 = 1 << 20;

pub(crate) async fn read_text(fs: &dyn Fs, path: &Path) -> inkra_vault::Result<String> {
    let bytes = fs.read_bytes(path, MAX_CONFIG_BYTES).await?;
    String::from_utf8(bytes).map_err(|_| VaultError::NotUtf8 {
        path: path.to_path_buf(),
    })
}

/// The theme `choice` names: a built-in, else a file in `.inkra/themes/`; one not found follows the system.
pub(crate) async fn resolve(
    fs: &dyn Fs,
    root: &Path,
    choice: &Choice,
    notices: &mut Vec<String>,
) -> Result<Chosen, String> {
    let Choice::Named(name) = choice else {
        return Ok(Chosen::default());
    };
    let chosen = |theme| Chosen {
        choice: choice.clone(),
        theme,
    };
    if let Some(theme) = builtin::named(name) {
        return Ok(chosen(Some(theme.clone())));
    }
    let not_found = || format!("theme \"{name}\" not found");
    // A name is a stem in `themes/`, never a path out of it.
    if name.is_empty() || name.contains(['/', '\\']) || name.starts_with('.') {
        notices.push(not_found());
        return Ok(chosen(None));
    }
    let path = root
        .join(CONFIG_DIR)
        .join("themes")
        .join(format!("{name}.json"));
    let text = match read_text(fs, &path).await {
        Ok(text) => text,
        Err(error) if error.io_kind() == Some(ErrorKind::NotFound) => {
            notices.push(not_found());
            return Ok(chosen(None));
        }
        Err(error) => {
            notices.push(error.to_string());
            return Ok(chosen(None));
        }
    };
    let label = format!("theme \"{name}.json\"");
    match file::parse(&text) {
        Ok(parsed) => {
            if !parsed.skipped.is_empty() {
                notices.push(format!("{label}: skipped {}", parsed.skipped.join(", ")));
            }
            Ok(chosen(Some(Arc::new(parsed.theme))))
        }
        Err(error) => {
            notices.push(file::describe(&label, &error));
            Ok(chosen(None))
        }
    }
}

/// The vault's parsable themes by stem, sorted; a built-in's name, `system` and a broken file are left out.
pub(crate) async fn list(fs: &dyn Fs, root: &Path) -> Vec<(SharedString, Arc<Theme>)> {
    let Ok(files) = fs.list_files(&root.join(CONFIG_DIR).join("themes")).await else {
        return Vec::new();
    };
    let mut themes = Vec::new();
    for path in files {
        let json = path
            .extension()
            .is_some_and(|extension| extension == "json");
        let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
            continue;
        };
        if !json || stem == Choice::SYSTEM || builtin::named(stem).is_some() {
            continue;
        }
        let Ok(text) = read_text(fs, &path).await else {
            continue;
        };
        if let Ok(parsed) = file::parse(&text) {
            themes.push((SharedString::from(stem.to_owned()), Arc::new(parsed.theme)));
        }
    }
    themes.sort_by(|(a, _), (b, _)| a.cmp(b));
    themes
}

#[cfg(test)]
mod tests;
