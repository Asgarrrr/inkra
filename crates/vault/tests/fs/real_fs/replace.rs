//! `replace_bytes` on a real disk: no temp left behind, the orphan sweep.

use std::fs;

use futures::executor::block_on;
use inkra_vault::{Fs, RealFs};

use super::names;
use crate::TempDir;

/// Beside the `Fs` rule because `Fs` listings hide temp files; only `std::fs` sees one left behind.
#[test]
fn replace_creates_missing_folders_overwrites_and_leaves_no_temp_file() {
    let dir = TempDir::new("replace-app-state");
    let file = dir.0.join("sessions").join("a.json");

    block_on(RealFs.replace_bytes(&file, b"one")).expect("replace under missing folders");
    block_on(RealFs.replace_bytes(&file, b"two")).expect("replace over an existing file");

    assert_eq!(fs::read_to_string(&file).expect("read"), "two");
    assert_eq!(names(&dir.0.join("sessions")), ["a.json"]);
}

#[test]
fn replace_bytes_sweeps_the_orphan_temps_of_its_file_that_no_process_holds() {
    let dir = TempDir::new("sweep");
    let file = dir.0.join("index.idx");
    for name in [
        "index.idx.inkra-999-0.tmp",
        "index.idx.inkra-998-0.tmp",
        "other.idx.inkra-1-0.tmp",
    ] {
        fs::write(dir.0.join(name), "orphan").expect("write a temp");
    }
    let held = fs::File::options()
        .write(true)
        .open(dir.0.join("index.idx.inkra-998-0.tmp"))
        .expect("open a temp");
    held.try_lock().expect("lock a temp");

    block_on(RealFs.replace_bytes(&file, b"index")).expect("replace");

    assert_eq!(
        names(&dir.0),
        [
            "index.idx",
            "index.idx.inkra-998-0.tmp",
            "other.idx.inkra-1-0.tmp"
        ]
    );
}

#[test]
fn a_failed_replace_leaves_no_temp_file() {
    let dir = TempDir::new("replace-fails");
    let folder = dir.0.join("index.idx");
    fs::create_dir(&folder).expect("mkdir");

    assert!(block_on(RealFs.replace_bytes(&folder, b"new")).is_err());

    assert_eq!(names(&dir.0), ["index.idx"]);
}
