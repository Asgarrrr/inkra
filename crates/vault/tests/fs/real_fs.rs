//! `RealFs` against a real temporary directory.

use std::fs;
use std::io::ErrorKind;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::Path;
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime};

use futures::StreamExt;
use futures::executor::block_on;
use inkra_vault::{Fs, Kind, MAX_TEXT_BYTES, RealFs, Stamp, VaultError, Watch};

use crate::{TempDir, absent, kind_of, listed};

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

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(dir)
        .expect("read_dir")
        .map(|entry| {
            entry
                .expect("entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    names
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

    assert_eq!(kind_of(result), Some(ErrorKind::AlreadyExists));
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

/// `FSEvents` reports resolved paths: the event strips against the canonical root, not the link.
#[test]
fn watch_through_a_symlink_reports_a_new_note_under_one_of_its_roots() {
    let dir = TempDir::new("watch");
    let real = dir.0.join("real");
    fs::create_dir(&real).expect("create the watched folder");
    let link = dir.0.join("link");
    std::os::unix::fs::symlink(&real, &link).expect("symlink");
    let Watch {
        mut events,
        root,
        resolved,
        watcher,
    } = RealFs.watch(&link).expect("watch");
    // A plain thread, so the wait is a bounded `recv_timeout`, not a sleep.
    let (forward, received) = mpsc::channel();
    std::thread::spawn(move || {
        while let Some(event) = block_on(events.next()) {
            if forward.send(event).is_err() {
                break;
            }
        }
    });

    fs::write(link.join("a.md"), "a").expect("write");

    let deadline = Instant::now() + Duration::from_secs(1);
    let seen = loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let Ok(event) = received.recv_timeout(left) else {
            panic!("no event for a.md within a second");
        };
        if [&root, &resolved]
            .iter()
            .any(|root| event.path.strip_prefix(root) == Ok(Path::new("a.md")))
        {
            break event;
        }
    };
    assert!(!seen.rescan);
    drop(watcher);
}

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
