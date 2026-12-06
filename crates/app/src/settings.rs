//! `.inkra/settings.json`: read under one rule, merged into what the shell adopted, and written.

use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui::{App, AppContext as _, Context, Global, Task};
use inkra_text::{Bias, clip_grapheme};
use inkra_vault::{CONFIG_DIR, Fs};
use serde_json::{Map, Value};

use crate::theme::Theme;
use crate::theme::store::{Choice, Chosen, describe, read_text, resolve};

const FILE: &str = "settings.json";

fn path(root: &Path) -> PathBuf {
    root.join(CONFIG_DIR).join(FILE)
}

fn label() -> String {
    format!("{CONFIG_DIR}/{FILE}")
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Settings {
    pub(crate) theme: Chosen,
    pub(crate) code_block_wrap: bool,
    pub(crate) features: Switches,
}

/// `features` in `settings.json`: a feature's switch, by id; an absent id keeps its default.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Switches(BTreeMap<String, bool>);

impl Switches {
    pub(crate) fn get(&self, id: &str) -> Option<bool> {
        self.0.get(id).copied()
    }
}

/// One value of the file: it reads (`Ok(Some)`), it is absent (`Ok(None)`), or it is present and
/// does not read (`Err`, the notice).
type Read<T> = Result<Option<T>, String>;

/// The rule, at every level: what does not read keeps the base, and says why.
fn settle<T: Clone>(read: Read<T>, base: &T, absent: T, notices: &mut Vec<String>) -> T {
    match read {
        Ok(Some(value)) => value,
        Ok(None) => absent,
        Err(notice) => {
            notices.push(notice);
            base.clone()
        }
    }
}

/// The file's object; a missing file is absent.
async fn object(fs: &dyn Fs, path: &Path) -> Read<Map<String, Value>> {
    let text = match read_text(fs, path).await {
        Ok(text) => text,
        Err(error) if error.io_kind() == Some(ErrorKind::NotFound) => return Ok(None),
        Err(error) => return Err(error.to_string()),
    };
    match serde_json::from_str(&text) {
        Ok(Value::Object(object)) => Ok(Some(object)),
        Ok(_) => Err(format!("{} is not a JSON object", label())),
        Err(error) => Err(describe(&label(), &error)),
    }
}

/// `null` is absent.
fn key<'a>(object: &'a Map<String, Value>, key: &str) -> Option<&'a Value> {
    object.get(key).filter(|value| !value.is_null())
}

/// The most chars of a key a notice quotes, escapes counted: the banner is one line, cut at its end.
const QUOTED: usize = 24;

/// `key` quoted on one line; past `QUOTED`, clipped by grapheme, so the notice's cause stays in sight.
fn quoted(key: &str) -> String {
    let mut width = 0;
    let cut = key.char_indices().find_map(|(at, c)| {
        width += c.escape_debug().count();
        (width > QUOTED).then_some(at)
    });
    match cut {
        None => format!("{key:?}"),
        Some(at) => {
            let kept = &key[..clip_grapheme(key, at, Bias::Left)];
            format!("{:?}", format!("{kept}…"))
        }
    }
}

fn wrong(key: &str, wanted: &str) -> String {
    format!("{}: {} is not {wanted}", label(), quoted(key))
}

fn flag(value: Option<&Value>, name: &str) -> Read<bool> {
    value
        .map(|value| value.as_bool().ok_or_else(|| wrong(name, "true or false")))
        .transpose()
}

fn switches(members: &Map<String, Value>, base: &Switches, notices: &mut Vec<String>) -> Switches {
    let mut switches = BTreeMap::new();
    for id in members.keys() {
        let read = flag(key(members, id), &format!("features.{id}"));
        let on = settle(read.map(|on| on.map(Some)), &base.get(id), None, notices);
        if let Some(on) = on {
            switches.insert(id.clone(), on);
        }
    }
    Switches(switches)
}

/// Each setting takes its key out of `object`: a key left names no setting, and changes nothing.
async fn parse(
    fs: &dyn Fs,
    root: &Path,
    mut object: Map<String, Value>,
    base: &Settings,
    notices: &mut Vec<String>,
) -> Settings {
    let mut take = |name: &str| object.remove(name).filter(|value| !value.is_null());
    let theme = match take("theme") {
        None => Ok(None),
        Some(Value::String(name)) => resolve(fs, root, &Choice::from_setting(Some(&name)), notices)
            .await
            .map(Some),
        Some(_) => Err(wrong("theme", "a name")),
    };
    let wrap = flag(take("code_block_wrap").as_ref(), "code_block_wrap");
    let features = match take("features") {
        None => Ok(None),
        Some(Value::Object(members)) => Ok(Some(switches(&members, &base.features, notices))),
        Some(_) => Err(wrong("features", "an object")),
    };
    for key in object.keys() {
        notices.push(format!("{}: {} names no setting", label(), quoted(key)));
    }
    Settings {
        theme: settle(theme, &base.theme, Chosen::default(), notices),
        code_block_wrap: settle(wrap, &base.code_block_wrap, false, notices),
        features: settle(features, &base.features, Switches::default(), notices),
    }
}

pub(crate) struct Loaded {
    pub(crate) settings: Settings,
    pub(crate) notices: Vec<String>,
}

impl Loaded {
    /// Adds a notice for each switch `declared` refuses; the switch is kept, and switches nothing.
    pub(crate) fn tell_undeclared(&mut self, declared: impl Fn(&str) -> bool) {
        let Self { settings, notices } = self;
        for id in settings.features.0.keys().filter(|id| !declared(id)) {
            let key = quoted(&format!("features.{id}"));
            notices.push(format!("{}: {key} names no feature", label()));
        }
    }
}

/// Never fails: what does not read keeps `base`, with a notice; a missing file is `base`, silently.
pub(crate) async fn load(fs: &dyn Fs, root: &Path, base: &Settings) -> Loaded {
    let mut notices = Vec::new();
    let read = match object(fs, &path(root)).await {
        Ok(Some(object)) => Ok(Some(parse(fs, root, object, base, &mut notices).await)),
        Ok(None) => Ok(None),
        Err(notice) => Err(notice),
    };
    let settings = settle(read, base, base.clone(), &mut notices);
    Loaded { settings, notices }
}

/// Sets `theme` in `settings.json` and keeps every other key; a file `load` cannot read is left alone.
pub(crate) async fn write_theme(fs: &dyn Fs, root: &Path, choice: &Choice) -> Result<(), String> {
    let failed =
        |reason: &dyn std::fmt::Display| format!("Couldn't save the theme choice: {reason}");
    let path = path(root);
    let mut object = object(fs, &path)
        .await
        .map_err(|notice| failed(&notice))?
        .unwrap_or_default();
    object.insert("theme".to_owned(), Value::from(choice.setting()));
    let mut text =
        serde_json::to_string_pretty(&Value::Object(object)).map_err(|error| failed(&error))?;
    text.push('\n');
    fs.replace_bytes(&path, text.as_bytes())
        .await
        .map_err(|error| failed(&error))
}

/// The file as last read, what the app applies, and the tasks that reload and write it.
#[derive(Default)]
pub(crate) struct SettingsStore {
    /// Each value that did not read left at its previous one: the base of the next reload.
    file: Settings,
    /// `file`, plus a pick the file has not echoed yet.
    adopted: Settings,
    /// The last read's notices; a notice's text names its file, key and cause, so equal text is the same fault.
    faults: Vec<String>,
    /// The last read's faults not shown yet, next first: the banner holds one at a time.
    untold: Vec<String>,
    /// Held: a newer reload drops it, so a stale one never lands.
    reload: Option<Task<()>>,
    /// The last write of the theme; the next one awaits it, so two picks land in order.
    write: Option<Task<()>>,
}

fn merge<T: Clone + PartialEq>(adopted: &mut T, base: &T, read: &T) {
    if read != base {
        adopted.clone_from(read);
    }
}

impl SettingsStore {
    pub(crate) fn adopted(&self) -> &Settings {
        &self.adopted
    }

    pub(crate) fn file(&self) -> &Settings {
        &self.file
    }

    pub(crate) fn reload(&mut self, task: Task<()>) {
        self.reload = Some(task);
    }

    /// A three-way merge: a value changes only where the file changed since its last read. Returns
    /// the fault to show, if this read has one the last did not, or fixed `shown`, the fault on the
    /// banner; a fault read again is not told twice.
    pub(crate) fn adopt(&mut self, loaded: Loaded, shown: Option<&str>) -> Option<String> {
        let Loaded {
            settings: read,
            notices,
        } = loaded;
        // Destructured with no `..`: a new field does not compile until it is merged.
        let Settings {
            theme,
            code_block_wrap,
            features,
        } = &read;
        merge(&mut self.adopted.theme, &self.file.theme, theme);
        merge(
            &mut self.adopted.code_block_wrap,
            &self.file.code_block_wrap,
            code_block_wrap,
        );
        merge(&mut self.adopted.features, &self.file.features, features);
        self.file = read;
        let fixed = shown.is_some_and(|shown| {
            self.faults.iter().any(|fault| fault == shown)
                && !notices.iter().any(|notice| notice == shown)
        });
        let mut untold: Vec<String> = notices
            .iter()
            .filter(|notice| !self.faults.contains(notice))
            .cloned()
            .collect();
        let new = !untold.is_empty();
        untold.extend(
            self.untold
                .drain(..)
                .filter(|fault| notices.contains(fault)),
        );
        self.untold = untold;
        self.faults = notices;
        if new || fixed {
            self.next_fault()
        } else {
            None
        }
    }

    /// The next fault of the last read not shown yet, now shown.
    pub(crate) fn next_fault(&mut self) -> Option<String> {
        (!self.untold.is_empty()).then(|| self.untold.remove(0))
    }

    /// Adopts `chosen`, and writes it to `vault` after the previous write.
    pub(crate) fn pick<V: 'static>(
        &mut self,
        chosen: Chosen,
        vault: Option<(Arc<dyn Fs>, PathBuf)>,
        cx: &mut Context<V>,
        failed: fn(&mut V, String, &mut Context<V>),
    ) {
        let choice = chosen.choice.clone();
        self.adopted.theme = chosen;
        let Some((fs, root)) = vault else {
            return;
        };
        let previous = self.write.take();
        self.write = Some(cx.spawn(async move |view, cx| {
            if let Some(previous) = previous {
                previous.await;
            }
            let written = cx
                .background_spawn(async move { write_theme(&*fs, &root, &choice).await })
                .await;
            if let Err(text) = written {
                view.update(cx, |view, cx| failed(view, text, cx)).ok();
            }
        }));
    }
}

/// Hands each global setting to its readers, for the launch's first frame and for every adoption
/// alike. Returns the theme for the caller to place: an open theme picker previews over it.
#[must_use]
pub(crate) fn hand_out(settings: &Settings, cx: &mut App) -> Option<Arc<Theme>> {
    // Destructured with no `..`: a new field does not compile until it is handed out here.
    let Settings {
        theme,
        code_block_wrap,
        // Not a global: the shell's registry takes them, built from them or switched by them.
        features: _,
    } = settings;
    set_code_block_wrap(*code_block_wrap, cx);
    theme.theme.clone()
}

/// Whether a code block wraps at the column rather than scrolling; `settings.json` sets it.
struct CodeBlockWrap(bool);

impl Global for CodeBlockWrap {}

/// Off unless set, so a test needs no setup.
pub(crate) fn code_block_wrap(cx: &App) -> bool {
    cx.try_global::<CodeBlockWrap>().is_some_and(|wrap| wrap.0)
}

/// Redraws every window, and only on a change: the layouts shape differently.
pub(crate) fn set_code_block_wrap(wrap: bool, cx: &mut App) {
    if code_block_wrap(cx) == wrap {
        return;
    }
    cx.set_global(CodeBlockWrap(wrap));
    cx.refresh_windows();
}

#[cfg(test)]
mod tests;
