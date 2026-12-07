//! The `Fs` contract: each shared rule runs on `RealFs`, in a temporary folder, and on `MemFs`.

#![expect(
    clippy::expect_used,
    reason = "a harness setup failure should panic; allow-expect-in-tests skips helpers outside #[test] and #[cfg(test)]"
)]

mod differential;
mod kinds;
mod read;
mod real_fs;
mod write;

use std::fmt::Debug;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use futures::executor::block_on;
use inkra_vault::mem_fs::MemFs;
use inkra_vault::{FileIdentity, Fs, Kind, Mtime, RealFs, Stamp};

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

/// A call's result as a contract row states it.
fn outcome<T>(result: inkra_vault::Result<T>) -> Result<(), Option<ErrorKind>> {
    result.map(drop).map_err(|error| error.io_kind())
}

/// `rule` on `RealFs` in a fresh temp folder, and on `MemFs` at `/vault`; both must observe `expected`.
fn on_both<T: PartialEq + Debug>(rule: impl Fn(&dyn Fs, &Path) -> T, expected: &T) {
    // libtest names a test's thread by its path, so no two rules share a folder; the prefix keeps
    // a rule's folder apart from a `real_fs` test's.
    let test = std::thread::current();
    let name = test.name().expect("on_both runs inside a #[test]");
    let dir = TempDir::new(&format!("rule-{}", name.replace("::", "-")));
    assert_eq!(&rule(&RealFs, &dir.0), expected, "RealFs");
    let mem = MemFs::new();
    mem.insert_dir("/vault");
    assert_eq!(&rule(&mem, Path::new("/vault")), expected, "MemFs");
}

/// Writes `bytes` at `path`, making its missing folders.
fn put(fs: &dyn Fs, path: &Path, bytes: impl AsRef<[u8]>) {
    block_on(fs.replace_bytes(path, bytes.as_ref())).expect("replace_bytes");
}

/// The stored text at `path`, or `None` when nothing can be read there.
fn read(fs: &dyn Fs, path: &Path) -> Option<String> {
    let bytes = block_on(fs.read_bytes(path, u64::MAX)).ok()?;
    Some(String::from_utf8(bytes).expect("UTF-8"))
}

/// The identity `read_dir` lists for `path`.
fn listed_identity(fs: &dyn Fs, path: &Path) -> Option<FileIdentity> {
    let parent = path.parent().expect("a parent");
    block_on(fs.read_dir(parent))
        .expect("read_dir")
        .into_iter()
        .find(|entry| entry.path == path)
        .map(|entry| entry.identity)
}

/// `dir`'s listing as child names and kinds, sorted: `read_dir` promises no order.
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
