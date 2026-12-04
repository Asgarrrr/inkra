//! The `Fs` contract: each shared rule runs on `RealFs`, in a temporary folder, and on `MemFs`.
//! Separate from the unit tests because it touches the disk.

#![expect(
    clippy::expect_used,
    reason = "a harness setup failure should panic; allow-expect-in-tests skips helpers outside #[test] and #[cfg(test)]"
)]

mod kinds;
mod real_fs;

use std::fmt::Debug;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use futures::executor::block_on;
use inkra_vault::mem_fs::MemFs;
use inkra_vault::{Fs, Kind, Mtime, RealFs, Stamp};

/// A temp directory that removes itself.
struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("inkra-vault-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temp dir");
        Self(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// For a save of a path that does not exist yet. Never compared: no file
/// means nothing to stat.
fn absent() -> Stamp {
    Stamp {
        mtime: Mtime(SystemTime::UNIX_EPOCH),
        size: 0,
    }
}

fn kind_of<T>(result: inkra_vault::Result<T>) -> Option<ErrorKind> {
    result.err().and_then(|error| error.io_kind())
}

/// A call's result as a contract row states it.
fn outcome<T>(result: inkra_vault::Result<T>) -> Result<(), Option<ErrorKind>> {
    result.map(drop).map_err(|error| error.io_kind())
}

/// `rule` on `RealFs` in a fresh temp folder, and on `MemFs` at `/vault`; both must observe `expected`.
fn on_both<T: PartialEq + Debug>(name: &str, rule: impl Fn(&dyn Fs, &Path) -> T, expected: &T) {
    let dir = TempDir::new(name);
    assert_eq!(&rule(&RealFs, &dir.0), expected, "RealFs");
    let mem = MemFs::new();
    mem.insert_dir("/vault");
    assert_eq!(&rule(&mem, Path::new("/vault")), expected, "MemFs");
}

/// `dir`'s listing as sorted child names and kinds.
fn listed(fs: &dyn Fs, dir: &Path) -> Vec<(String, Kind)> {
    let mut listed: Vec<_> = block_on(fs.read_dir(dir))
        .expect("read_dir")
        .into_iter()
        .map(|entry| {
            let name = entry.path.strip_prefix(dir).expect("a child");
            (name.to_string_lossy().into_owned(), entry.kind)
        })
        .collect();
    listed.sort_by(|a, b| a.0.cmp(&b.0));
    listed
}
