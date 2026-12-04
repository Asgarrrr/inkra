//! What the vault generators share: a fixed LCG, and the marker that writes a vault again when
//! its parameters change.

use std::io::{ErrorKind, Result};
use std::path::Path;

/// Written last, so a vault cut short is written again; hidden, so neither app lists it.
const WRITTEN: &str = ".written";
/// Obsidian's per-vault state: the benchmark decides when it goes, not the generator.
const KEEP: &str = ".obsidian";

/// A fixed LCG, so every run writes the same vault.
pub(crate) struct Lcg(pub(crate) u64);

impl Lcg {
    pub(crate) fn next(&mut self, below: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        usize::try_from(self.0 >> 33).unwrap_or(0) % below
    }
}

/// Writes the vault at `dir` with `write` unless its marker holds `parameters`, then prints its
/// path. The marker holds the parameters themselves: no hasher's output can change between
/// toolchains and write the vault again.
pub(crate) fn ensure(
    dir: &Path,
    parameters: &str,
    write: impl FnOnce(&Path) -> Result<()>,
) -> Result<()> {
    let written = std::fs::read_to_string(dir.join(WRITTEN)).unwrap_or_default();
    if written != parameters {
        clear(dir)?;
        write(dir)?;
        std::fs::write(dir.join(WRITTEN), parameters)?;
    }
    println!("{}", dir.display());
    Ok(())
}

/// Removes an older vault's files, which would stay beside the new ones, but keeps `KEEP`.
fn clear(dir: &Path) -> Result<()> {
    let entries = match std::fs::read_dir(dir) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        entries => entries?,
    };
    for entry in entries {
        let entry = entry?;
        if entry.file_name() == KEEP {
            continue;
        }
        if entry.file_type()?.is_dir() {
            std::fs::remove_dir_all(entry.path())?;
        } else {
            std::fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}
