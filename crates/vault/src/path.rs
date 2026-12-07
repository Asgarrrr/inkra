//! A path relative to the vault root, with no `..`. Also the rules a *typed*
//! name must satisfy before it can become one.

use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

/// UTF-16 code units, the unit APFS and HFS+ count — not bytes, not `char`s.
pub(crate) const MAX_NAME_UNITS: usize = 255;

/// The longest prefix of `name` within `units` UTF-16 code units, cut between chars.
pub(crate) fn fit(name: &str, units: usize) -> &str {
    let mut used = 0;
    let end = name
        .char_indices()
        .find(|(_, c)| {
            used += c.len_utf16();
            used > units
        })
        .map_or(name.len(), |(at, _)| at);
    &name[..end]
}

/// Why a typed name cannot become a note. Reported, never a `VaultError`:
/// nothing here touches the filesystem.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameProblem {
    /// Nothing but whitespace.
    Empty,
    /// A path separator, or a colon — macOS renders `:` as `/` in Finder.
    Separator,
    /// A leading `.`, which `Fs::read_dir` filters out.
    LeadingDot,
    /// `.` or `..`.
    Reserved,
    /// `#`, `|`, `^`, `[` or `]`, which a wikilink cannot spell.
    LinkSyntax,
    /// Longer than the filesystem accepts.
    TooLong,
}

/// Whether a typed name can become a note or a folder. Whitespace is trimmed
/// rather than reported.
#[must_use]
pub fn check_name(name: &str) -> Option<NameProblem> {
    let name = name.trim();
    if name.is_empty() {
        return Some(NameProblem::Empty);
    }
    if name == "." || name == ".." {
        return Some(NameProblem::Reserved);
    }
    if name.starts_with('.') {
        return Some(NameProblem::LeadingDot);
    }
    if name.contains('/') || name.contains(':') {
        return Some(NameProblem::Separator);
    }
    if name.contains(['#', '|', '^', '[', ']']) {
        return Some(NameProblem::LinkSyntax);
    }
    // Measured on the file name, not the typed one: `note_file_name` is what
    // reaches the filesystem, and it is up to four units longer.
    if note_file_name(name).encode_utf16().count() > MAX_NAME_UNITS {
        return Some(NameProblem::TooLong);
    }
    None
}

/// The file name a note typed as `name` gets: always a lowercase `.md`,
/// replacing any existing extension whose case-insensitive form is `md`.
/// Any other extension is kept, so `notes.2026` becomes `notes.2026.md`.
#[must_use]
pub fn note_file_name(name: &str) -> String {
    let name = name.trim();
    let stem = name
        .rsplit_once('.')
        .filter(|(stem, extension)| !stem.is_empty() && extension.eq_ignore_ascii_case("md"))
        .map_or(name, |(stem, _)| stem);
    format!("{stem}.md")
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RelPath(Arc<Path>);

impl RelPath {
    /// `None` when the path is absolute, contains `..`, or has a prefix or
    /// root component. A `.` component is dropped rather than refused, so
    /// `./a.md` and `a.md` normalize to the same `RelPath`.
    #[must_use]
    pub fn new(path: &Path) -> Option<Self> {
        let mut normalized = PathBuf::new();
        for component in path.components() {
            match component {
                Component::Normal(part) => normalized.push(part),
                Component::CurDir => {}
                Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
            }
        }
        Some(Self(Arc::from(normalized.as_path())))
    }

    /// The vault root itself: the start of a full walk.
    #[must_use]
    pub fn root() -> Self {
        Self(Arc::from(Path::new("")))
    }

    #[must_use]
    pub fn as_path(&self) -> &Path {
        &self.0
    }

    #[must_use]
    pub fn depth(&self) -> usize {
        self.0.components().count().saturating_sub(1)
    }

    /// Component-wise, never `str::starts_with` — byte prefixes would make
    /// `Projects.md` look like a child of the directory `Projects`.
    #[must_use]
    pub fn starts_with(&self, other: &Self) -> bool {
        self.0.starts_with(&other.0)
    }

    /// This path once `from`, which it starts with, moved to `to`.
    #[must_use]
    pub(crate) fn moved(&self, from: &Self, to: &Self) -> Self {
        debug_assert!(self.starts_with(from), "{self:?} is not under {from:?}");
        let mut path = to.0.to_path_buf();
        path.extend(self.0.components().skip(from.0.components().count()));
        Self(Arc::from(path.as_path()))
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod name_tests;
