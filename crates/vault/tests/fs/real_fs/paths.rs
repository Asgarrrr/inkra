//! Renames the kernel folds (case, normalization, symlinks), and a trash that never reaches the Trash.

use std::fs;
use std::io::ErrorKind;
use std::os::unix::fs::MetadataExt;

use futures::executor::block_on;
use inkra_vault::{Fs, RealFs};

use super::names;
use crate::{TempDir, outcome};

/// APFS is case-insensitive-but-preserving by default, so this only exercises
/// the same-identity branch on real disk, never on the case-sensitive `MemFs`.
#[test]
fn rename_can_change_only_the_case_of_a_name() {
    let dir = TempDir::new("rename-case");
    let from = dir.0.join("notes.md");
    let to = dir.0.join("Notes.md");
    fs::write(&from, "text").expect("write");
    let before = fs::metadata(&from).expect("stat").ino();

    block_on(RealFs.rename(&from, &to)).expect("a case-only rename is a rename");

    assert_eq!(names(&dir.0), vec!["Notes.md".to_owned()]);
    assert_eq!(fs::metadata(&to).expect("stat").ino(), before);
}

/// macOS compares names normalization-insensitively, so NFC and NFD spellings
/// of the same name are one file.
#[test]
fn rename_can_change_only_the_unicode_normalization_of_a_name() {
    let dir = TempDir::new("rename-normalization");
    // Composed (U+00E9) vs decomposed (U+0065 U+0301).
    let from = dir.0.join("R\u{e9}union.md");
    let to = dir.0.join("Re\u{301}union.md");
    fs::write(&from, "text").expect("write");
    let before = fs::metadata(&from).expect("stat").ino();

    block_on(RealFs.rename(&from, &to)).expect("a normalization-only rename is a rename");

    assert_eq!(fs::metadata(&to).expect("stat").ino(), before);
    assert_eq!(names(&dir.0).len(), 1, "one file, not two spellings of it");
}

#[test]
fn rename_of_a_symlink_moves_the_link_not_its_target() {
    let dir = TempDir::new("rename-symlink");
    let target = dir.0.join("target.md");
    let link = dir.0.join("link.md");
    let moved = dir.0.join("moved.md");
    fs::write(&target, "text").expect("write");
    std::os::unix::fs::symlink(&target, &link).expect("create symlink");

    block_on(RealFs.rename(&link, &moved)).expect("rename the link");

    assert!(
        fs::symlink_metadata(&moved).expect("stat").is_symlink(),
        "the link must survive as a link"
    );
    assert!(target.exists(), "its target must be untouched");
}

#[test]
fn rename_of_a_symlink_refuses_to_destroy_a_different_note() {
    let dir = TempDir::new("rename-symlink-collision");
    let target = dir.0.join("target.md");
    let link = dir.0.join("link.md");
    let other = dir.0.join("other.md");
    fs::write(&target, "text").expect("write");
    std::os::unix::fs::symlink(&target, &link).expect("create symlink");
    fs::write(&other, "theirs").expect("write");

    let result = block_on(RealFs.rename(&link, &other));

    assert_eq!(outcome(result), Err(Some(ErrorKind::AlreadyExists)));
    assert_eq!(fs::read_to_string(&other).expect("read"), "theirs");
    assert!(
        fs::symlink_metadata(&link).expect("stat").is_symlink(),
        "the link stays where it was"
    );
}

/// Only a missing path: a test that trashes a file would fill the user's Trash on every run.
#[test]
fn trash_of_a_missing_path_fails() {
    let dir = TempDir::new("trash-missing");

    assert!(block_on(RealFs.trash(&dir.0.join("gone.md"))).is_err());
}
