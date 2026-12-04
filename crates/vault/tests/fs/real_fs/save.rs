//! Saving on a real disk: modes, temps, links, conflict names and failed steps.

use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::Path;
use std::time::{Duration, SystemTime};

use futures::executor::block_on;
use inkra_vault::{Fs, RealFs, Stamp, VaultError};

use super::names;
use crate::{TempDir, absent};

fn stamp_of(path: &Path) -> Stamp {
    block_on(RealFs.load(path)).expect("load").stamp
}

/// An external edit: new bytes, and a modification time two seconds after the one it had.
fn rewrite(path: &Path, text: &str) {
    let before = fs::metadata(path).expect("stat").modified().expect("mtime");
    fs::write(path, text).expect("write");
    fs::File::options()
        .write(true)
        .open(path)
        .expect("open")
        .set_modified(before + Duration::from_secs(2))
        .expect("set mtime");
}

#[test]
fn save_preserves_the_file_mode() {
    let dir = TempDir::new("mode");
    let note = dir.0.join("note.md");
    fs::write(&note, "before").expect("write");
    fs::set_permissions(&note, fs::Permissions::from_mode(0o640)).expect("chmod");

    block_on(RealFs.save(&note, "after", stamp_of(&note))).expect("save");

    let mode = fs::metadata(&note).expect("stat").permissions().mode();
    assert_eq!(mode & 0o777, 0o640);
}

#[test]
fn save_leaves_no_temp_file_behind() {
    let dir = TempDir::new("temp");
    let note = dir.0.join("note.md");

    block_on(RealFs.save(&note, "text", absent())).expect("save");

    let names: Vec<_> = fs::read_dir(&dir.0)
        .expect("read_dir")
        .map(|entry| entry.expect("entry").file_name())
        .collect();
    assert_eq!(names, vec!["note.md"]);
}

#[test]
fn save_of_a_hard_linked_note_keeps_one_inode() {
    let dir = TempDir::new("links");
    let note = dir.0.join("note.md");
    let other = dir.0.join("other.md");
    fs::write(&note, "before").expect("write");
    fs::hard_link(&note, &other).expect("link");
    let before = fs::metadata(&note).expect("stat").ino();

    let saved = block_on(RealFs.save(&note, "after", stamp_of(&note))).expect("save");

    assert_eq!(saved.identity.inode, before, "the inode must not move");
    assert_eq!(
        fs::read_to_string(&other).expect("read"),
        "after",
        "the other name sees the write, as it did before"
    );
}

#[test]
fn save_writes_through_a_symlink_rather_than_replacing_it() {
    let dir = TempDir::new("symlink");
    let target = dir.0.join("real.md");
    let link = dir.0.join("link.md");
    fs::write(&target, "before").expect("write");
    std::os::unix::fs::symlink(&target, &link).expect("symlink");

    block_on(RealFs.save(&link, "after", stamp_of(&link))).expect("save");

    assert!(
        fs::symlink_metadata(&link).expect("stat").is_symlink(),
        "the link must survive its own save"
    );
    assert_eq!(fs::read_to_string(&target).expect("read"), "after");
}

#[test]
fn a_conflict_copy_is_never_written_through_a_symlink_at_its_name() {
    let dir = TempDir::new("conflict-symlink");
    let note = dir.0.join("Note.md");
    fs::write(&note, "theirs").expect("write");
    fs::File::options()
        .write(true)
        .open(&note)
        .expect("open")
        .set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(1_790_001_125))
        .expect("set the mtime");
    let outside = dir.0.join("outside.txt");
    let planted = dir.0.join("Note (conflict 2026-09-21 14-32-05Z).md");
    std::os::unix::fs::symlink(&outside, &planted).expect("symlink");

    let saved = block_on(RealFs.save(&note, "ours", absent())).expect("save");

    assert_eq!(
        saved.preserved,
        Some(dir.0.join("Note (conflict 2026-09-21 14-32-05Z) 2.md"))
    );
    assert!(
        fs::symlink_metadata(&outside).is_err(),
        "the link's target must not be created"
    );
    assert!(fs::symlink_metadata(&planted).expect("stat").is_symlink());
}

/// Twin of `MemFs`'s, not an `Fs` rule: the setup sets an mtime by hand.
#[test]
fn a_conflict_copy_steps_past_a_folder_at_its_name() {
    let dir = TempDir::new("conflict-folder");
    let note = dir.0.join("Note.md");
    fs::write(&note, "theirs").expect("write");
    fs::File::options()
        .write(true)
        .open(&note)
        .expect("open")
        .set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(1_790_001_125))
        .expect("set the mtime");
    let planted = dir.0.join("Note (conflict 2026-09-21 14-32-05Z).md");
    fs::create_dir(&planted).expect("create_dir");

    let saved = block_on(RealFs.save(&note, "ours", absent())).expect("save");

    assert_eq!(
        saved.preserved,
        Some(dir.0.join("Note (conflict 2026-09-21 14-32-05Z) 2.md"))
    );
    assert!(fs::symlink_metadata(&planted).expect("stat").is_dir());
}

#[test]
fn a_note_with_the_longest_name_saves_and_keeps_a_conflict_copy() {
    let dir = TempDir::new("longest-name");
    // 252 units plus `.md`: the longest name `check_name` accepts.
    let note = dir.0.join(format!("{}.md", "a".repeat(252)));

    block_on(RealFs.save(&note, "one", absent())).expect("save a new note");
    assert_eq!(fs::read_to_string(&note).expect("read"), "one");

    let stale = block_on(RealFs.save(&note, "two", absent())).expect("save over a conflict");
    let preserved = stale.preserved.expect("a conflict file");
    assert_eq!(fs::read_to_string(&preserved).expect("read"), "one");
    assert_eq!(fs::read_to_string(&note).expect("read"), "two");
    assert_eq!(names(&dir.0).len(), 2, "no temp left behind");
}

/// The counter `temp_path` hands out next, read from the temp a failed save names.
fn next_temp_counter(dir: &Path) -> u64 {
    let missing = dir.join("missing").join("a.md");
    let error = block_on(RealFs.save(&missing, "", absent())).expect_err("no folder");
    let VaultError::Io { path, .. } = error else {
        panic!("an io error names the temp");
    };
    let name = path
        .file_name()
        .expect("a name")
        .to_string_lossy()
        .into_owned();
    let counter = name
        .strip_suffix(".tmp")
        .and_then(|name| name.rsplit('-').next())
        .expect("a counter");
    counter.parse::<u64>().expect("digits") + 1
}

#[test]
fn a_save_temp_is_never_written_through_a_symlink_at_its_name() {
    let dir = TempDir::new("temp-symlink");
    let note = dir.0.join("note.md");
    let outside = dir.0.join("outside.txt");
    let first = next_temp_counter(&dir.0);
    // Other tests share the counter, so a window, not one name.
    for counter in first..first + 64 {
        let temp = dir.0.join(format!(
            "note.md.inkra-{}-{counter}.tmp",
            std::process::id()
        ));
        std::os::unix::fs::symlink(&outside, &temp).expect("symlink");
    }

    block_on(RealFs.save(&note, "ours", absent())).expect("save");

    assert!(
        fs::symlink_metadata(&note).expect("stat").is_file(),
        "the note must be a plain file, not a renamed link"
    );
    assert_eq!(fs::read_to_string(&note).expect("read"), "ours");
    assert!(
        fs::symlink_metadata(&outside).is_err(),
        "the link's target must not be created"
    );
}

/// Not an `Fs` rule: the outside edit keeps the size and moves the mtime by hand.
#[test]
fn save_preserves_an_external_edit_that_kept_the_size() {
    let dir = TempDir::new("same-size");
    let note = dir.0.join("note.md");
    fs::write(&note, "before").expect("write");
    let stamp = stamp_of(&note);

    rewrite(&note, "theirs");
    assert_eq!(stamp_of(&note).size, stamp.size, "only the time tells");

    let saved = block_on(RealFs.save(&note, "ours", stamp)).expect("save");

    let preserved = saved.preserved.expect("a conflict file");
    assert_eq!(fs::read_to_string(&preserved).expect("read"), "theirs");
    assert_eq!(fs::read_to_string(&note).expect("read"), "ours");
}

/// On a local disk the write fails too; the guard's mark is that the error names the note, not a temp file.
#[test]
fn save_whose_stat_fails_reports_the_note_and_writes_nothing() {
    let dir = TempDir::new("stat-fails");
    let plain = dir.0.join("plain.txt");
    fs::write(&plain, "plain").expect("write");
    let note = plain.join("note.md");

    let Err(VaultError::Io { path, .. }) = block_on(RealFs.save(&note, "ours", absent())) else {
        panic!("a stat under a plain file must fail the save");
    };

    assert_eq!(path, note);
    assert_eq!(names(&dir.0), ["plain.txt"]);
}

#[test]
fn a_failed_preserve_leaves_the_file_untouched() {
    let dir = TempDir::new("preserve-fails");
    let note = dir.0.join("note.md");
    fs::write(&note, "before").expect("write");
    let stamp = stamp_of(&note);

    rewrite(&note, "theirs");
    fs::set_permissions(&dir.0, fs::Permissions::from_mode(0o500)).expect("chmod");

    let result = block_on(RealFs.save(&note, "ours", stamp));

    fs::set_permissions(&dir.0, fs::Permissions::from_mode(0o700)).expect("chmod");
    assert!(result.is_err(), "the save must refuse");
    assert_eq!(
        fs::read_to_string(&note).expect("read"),
        "theirs",
        "the bytes the save could not preserve are still there"
    );

    // Control: the same stale stamp reaches the preserve once the folder is writable.
    let saved = block_on(RealFs.save(&note, "ours", stamp)).expect("save");
    let preserved = saved.preserved.expect("a conflict file");
    assert_eq!(fs::read_to_string(&preserved).expect("read"), "theirs");
}

#[test]
fn a_preserved_file_keeps_the_note_mode() {
    let dir = TempDir::new("conflict-mode");
    let note = dir.0.join("note.md");
    fs::write(&note, "before").expect("write");
    fs::set_permissions(&note, fs::Permissions::from_mode(0o600)).expect("chmod");
    let stamp = stamp_of(&note);

    rewrite(&note, "theirs and longer");

    let saved = block_on(RealFs.save(&note, "ours", stamp)).expect("save");

    let preserved = saved.preserved.expect("a conflict file");
    let mode = fs::metadata(&preserved).expect("stat").permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
}
