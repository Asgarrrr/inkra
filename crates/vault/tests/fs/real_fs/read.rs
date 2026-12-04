//! Listing and loading on a real disk: symlinks, temps, the kernel's identity, the load cap.

use std::fs;
use std::io::ErrorKind;
use std::os::unix::fs::MetadataExt;

use futures::executor::block_on;
use inkra_vault::{Fs, Kind, MAX_TEXT_BYTES, RealFs};

use crate::{TempDir, listed};

#[test]
fn read_dir_lists_other_files_as_assets_and_skips_symlinks_and_temp_files() {
    let dir = TempDir::new("filters");
    fs::write(dir.0.join("a.md"), "a").expect("write");
    fs::write(dir.0.join("notes.txt"), "t").expect("write");
    fs::write(dir.0.join("a.md.inkra-1-2.tmp"), "t").expect("write");
    std::os::unix::fs::symlink(std::env::temp_dir(), dir.0.join("escape.md"))
        .expect("create symlink");
    std::os::unix::fs::symlink(dir.0.join("notes.txt"), dir.0.join("link.txt"))
        .expect("create symlink");

    assert_eq!(
        listed(&RealFs, &dir.0),
        [
            ("a.md".to_owned(), Kind::Note),
            ("notes.txt".to_owned(), Kind::Asset),
        ]
    );
}

#[test]
fn list_files_skips_dotfiles_dirs_and_symlinks() {
    let dir = TempDir::new("list-files");
    fs::write(dir.0.join("b.json"), "b").expect("write");
    fs::write(dir.0.join("a.txt"), "a").expect("write");
    fs::write(dir.0.join(".hidden.json"), "h").expect("write");
    fs::create_dir(dir.0.join("sub")).expect("mkdir");
    fs::write(dir.0.join("sub/nested.json"), "n").expect("write");
    std::os::unix::fs::symlink(dir.0.join("b.json"), dir.0.join("link.json"))
        .expect("create symlink");

    let files = block_on(RealFs.list_files(&dir.0)).expect("list_files");

    assert_eq!(files, vec![dir.0.join("a.txt"), dir.0.join("b.json")]);
}

/// Beside the `Fs` rule because it ties the identity every `Fs` call reports to the kernel's.
#[test]
fn read_dir_reports_a_notes_size_and_identity_from_its_metadata() {
    let dir = TempDir::new("read-dir-size");
    let note = dir.0.join("a.md");
    fs::write(&note, "four").expect("write");

    let entries = block_on(RealFs.read_dir(&dir.0)).expect("read_dir");
    let metadata = fs::metadata(&note).expect("stat");

    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].size, 4);
    assert_eq!(entries[0].identity.inode, metadata.ino());
    assert_eq!(entries[0].identity.device, metadata.dev());
}

/// Twin of `MemFs`'s, not an `Fs` rule: a sparse file, which `Fs` cannot make.
#[test]
fn load_refuses_a_file_over_the_cap() {
    let dir = TempDir::new("load-cap");
    let huge = dir.0.join("huge.md");
    let small = dir.0.join("small.md");
    fs::File::create(&huge)
        .and_then(|file| file.set_len(MAX_TEXT_BYTES + 1))
        .expect("sparse file");
    fs::write(&small, "four").expect("write");

    let error = block_on(RealFs.load(&huge)).expect_err("one byte over the cap");
    let loaded = block_on(RealFs.load(&small)).expect("under the cap");

    assert_eq!(error.io_kind(), Some(ErrorKind::FileTooLarge));
    assert_eq!(loaded.text, "four");
}
