use futures::FutureExt;
use futures::executor::block_on;

use super::MemFs;
use crate::fs::{FileIdentity, Fs, Kind, MAX_TEXT_BYTES, Mtime, New, Stamp, VaultError};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

fn stamp_of(fs: &MemFs, path: &str) -> Stamp {
    let Ok(loaded) = block_on(fs.load(Path::new(path))) else {
        panic!("load must succeed");
    };
    loaded.stamp
}

#[test]
fn inserting_a_file_creates_its_parent_directories() {
    let fs = MemFs::new();
    fs.insert_file("/vault/sub/b.md", "b");

    let Ok(root) = block_on(fs.read_dir(Path::new("/vault"))) else {
        panic!("read_dir must succeed");
    };

    assert_eq!(root.len(), 1, "only the direct child is listed");
    assert_eq!(root[0].path, Path::new("/vault/sub"));
    assert_eq!(root[0].kind, Kind::Dir);
}

#[test]
fn loads_are_counted_per_path_found_or_not() {
    let fs = MemFs::new();
    fs.insert_file("/vault/a.md", "a");
    let _ = block_on(fs.load(Path::new("/vault/a.md")));
    let _ = block_on(fs.load(Path::new("/vault/a.md")));
    let _ = block_on(fs.load(Path::new("/vault/gone.md")));

    assert_eq!(fs.loads(Path::new("/vault/a.md")), 2);
    assert_eq!(fs.loads(Path::new("/vault/gone.md")), 1);
    assert_eq!(fs.loads(Path::new("/vault/other.md")), 0);
}

#[test]
fn an_unreadable_directory_reports_an_error_rather_than_an_empty_listing() {
    let fs = MemFs::new();
    fs.insert_dir("/vault/locked");
    fs.make_unreadable("/vault/locked");

    let result = block_on(fs.read_dir(Path::new("/vault/locked")));

    assert!(matches!(result, Err(VaultError::Io { .. })));
}

#[test]
fn a_rename_keeps_the_identity_and_a_recreated_file_gets_a_new_one() {
    let fs = MemFs::new();
    fs.insert_file("/vault/a.md", "a");
    let Ok(before) = block_on(fs.load(Path::new("/vault/a.md"))) else {
        panic!("load must succeed");
    };

    block_on(fs.rename(Path::new("/vault/a.md"), Path::new("/vault/b.md"))).expect("rename");
    let Ok(renamed) = block_on(fs.load(Path::new("/vault/b.md"))) else {
        panic!("load must succeed after the rename");
    };
    assert_eq!(renamed.identity, before.identity);

    fs.remove(Path::new("/vault/b.md"));
    fs.insert_file("/vault/b.md", "second");
    let Ok(recreated) = block_on(fs.load(Path::new("/vault/b.md"))) else {
        panic!("load must succeed after the recreation");
    };
    assert_ne!(recreated.identity, before.identity);
}

#[test]
fn an_unwritable_file_reports_an_error_and_keeps_its_old_text() {
    let fs = MemFs::new();
    fs.insert_file("/vault/a.md", "before");
    fs.make_unwritable("/vault/a.md");

    let stamp = stamp_of(&fs, "/vault/a.md");
    let result = block_on(fs.save(Path::new("/vault/a.md"), "after", stamp));

    assert!(matches!(result, Err(VaultError::Io { .. })));
    assert_eq!(
        fs.read_to_string(Path::new("/vault/a.md")).as_deref(),
        Some("before"),
        "a failed write leaves the file as it was"
    );
}

#[test]
fn a_blocked_save_does_not_reach_the_file_until_the_gate_releases() {
    let fs = MemFs::new();
    fs.insert_file("/vault/a.md", "before");

    let gate = fs.block_save("/vault/a.md");
    let stamp = stamp_of(&fs, "/vault/a.md");
    let mut write = Box::pin(fs.save(Path::new("/vault/a.md"), "after", stamp));
    assert!(write.as_mut().now_or_never().is_none());
    assert_eq!(
        fs.read_to_string(Path::new("/vault/a.md")).as_deref(),
        Some("before"),
        "the write is in flight and must not have landed"
    );

    gate.release();
    assert!(block_on(write).is_ok());
    assert_eq!(
        fs.read_to_string(Path::new("/vault/a.md")).as_deref(),
        Some("after")
    );
}

#[test]
fn two_writes_of_one_path_get_different_stamps() {
    let fs = MemFs::new();
    fs.insert_file("/vault/a.md", "one");
    let first = stamp_of(&fs, "/vault/a.md");
    fs.insert_file("/vault/a.md", "two");
    let second = stamp_of(&fs, "/vault/a.md");

    assert_ne!(first, second);
}

/// The vault spec's `MemFs` list: a write ticks the clock one second, forward.
#[test]
fn a_write_ticks_the_clock_one_second_forward() {
    let fs = MemFs::new();
    fs.insert_file("/vault/a.md", "a");
    fs.insert_file("/vault/b.md", "b");
    let (first, second) = (stamp_of(&fs, "/vault/a.md"), stamp_of(&fs, "/vault/b.md"));

    assert_eq!(
        second.mtime.0.duration_since(first.mtime.0).ok(),
        Some(Duration::from_secs(1))
    );
}

/// Beside the `Fs` rule because its writer keeps the identity, an in-place write `Fs` cannot make.
#[test]
fn a_stale_stamp_preserves_the_external_text() {
    let fs = MemFs::new();
    fs.insert_file("/vault/a.md", "before");
    let stamp = stamp_of(&fs, "/vault/a.md");

    // Keeps the path's identity, as a second process writing in place would.
    fs.insert_file("/vault/a.md", "theirs");

    let Ok(saved) = block_on(fs.save(Path::new("/vault/a.md"), "ours", stamp)) else {
        panic!("save must succeed");
    };

    let Some(preserved) = saved.preserved else {
        panic!("a stale stamp must preserve");
    };
    assert_eq!(fs.read_to_string(&preserved).as_deref(), Some("theirs"));
    assert_eq!(
        fs.read_to_string(Path::new("/vault/a.md")).as_deref(),
        Some("ours")
    );
}

/// Twin of `real_fs`'s, not an `Fs` rule: the setup sets an mtime by hand.
#[test]
fn a_conflict_copy_steps_past_a_folder_at_its_name() {
    let fs = MemFs::new();
    let when = Mtime(SystemTime::UNIX_EPOCH + Duration::from_secs(1_790_001_125));
    fs.insert_with_mtime("/vault/Note.md", "theirs", when);
    fs.insert_dir("/vault/Note (conflict 2026-09-21 14-32-05Z).md");
    let stale = Stamp {
        mtime: Mtime(when.0 + Duration::from_mins(1)),
        size: 6,
    };

    let saved = block_on(fs.save(Path::new("/vault/Note.md"), "ours", stale)).ok();

    assert_eq!(
        saved.and_then(|saved| saved.preserved),
        Some(PathBuf::from(
            "/vault/Note (conflict 2026-09-21 14-32-05Z) 2.md"
        ))
    );
    let folder = Path::new("/vault/Note (conflict 2026-09-21 14-32-05Z).md");
    assert!(
        block_on(fs.read_dir(folder)).is_ok(),
        "the folder is still a folder"
    );
}

#[test]
fn trash_takes_the_note_out_of_the_vault_and_keeps_its_bytes() {
    let fs = MemFs::new();
    fs.insert_file("/vault/a.md", "alpha");

    block_on(fs.trash(Path::new("/vault/a.md"))).expect("trash");

    assert_eq!(fs.read_to_string(Path::new("/vault/a.md")), None);
    assert!(
        block_on(fs.read_dir(Path::new("/vault")))
            .expect("read_dir")
            .is_empty()
    );
    assert_eq!(
        fs.trashed(Path::new("/vault/a.md")).as_deref(),
        Some("alpha")
    );
}

#[test]
fn trash_of_a_missing_note_reports_an_error() {
    let fs = MemFs::new();
    fs.insert_dir("/vault");

    assert!(block_on(fs.trash(Path::new("/vault/gone.md"))).is_err());
}

#[test]
fn trash_under_a_note_is_not_a_directory() {
    let fs = MemFs::new();
    fs.insert_file("/vault/a.md", "alpha");

    let error = block_on(fs.trash(Path::new("/vault/a.md/x"))).err();

    assert_eq!(
        error.and_then(|error| error.io_kind()),
        Some(std::io::ErrorKind::NotADirectory)
    );
}

#[test]
fn trash_takes_a_folder_with_its_subtree() {
    let fs = MemFs::new();
    fs.insert_file("/vault/f/child.md", "child");

    block_on(fs.trash(Path::new("/vault/f"))).expect("trash");

    assert_eq!(
        fs.trashed(Path::new("/vault/f/child.md")).as_deref(),
        Some("child")
    );
    assert!(
        block_on(fs.read_dir(Path::new("/vault")))
            .expect("read_dir")
            .is_empty()
    );
}

#[test]
#[should_panic(expected = "MemFs fixture: /vault/f: IsADirectory")]
fn a_fixture_file_over_a_folder_panics() {
    let fs = MemFs::new();
    fs.insert_dir("/vault/f");
    fs.insert_file("/vault/f", "x");
}

#[test]
#[should_panic(expected = "MemFs fixture: /vault/a.md: AlreadyExists")]
fn a_fixture_folder_over_a_file_panics() {
    let fs = MemFs::new();
    fs.insert_file("/vault/a.md", "a");
    fs.insert_dir("/vault/a.md");
}

#[test]
#[should_panic(expected = "MemFs fixture: /vault/a.md/b.md: AlreadyExists")]
fn a_fixture_file_under_a_file_panics() {
    let fs = MemFs::new();
    fs.insert_file("/vault/a.md", "a");
    fs.insert_file("/vault/a.md/b.md", "b");
}

#[test]
#[should_panic(expected = "MemFs fixture: /vault/a.md/b.md: AlreadyExists")]
fn a_fixture_link_under_a_file_panics() {
    let fs = MemFs::new();
    fs.insert_file("/vault/a.md", "a");
    fs.hard_link(Path::new("/vault/a.md"), "/vault/a.md/b.md");
}

/// As `ln`: a link from nothing fails, so a test cannot think it made one.
#[test]
#[should_panic(expected = "MemFs fixture: /vault/gone.md: NotFound")]
fn a_fixture_link_from_nothing_panics() {
    let fs = MemFs::new();
    fs.insert_dir("/vault");
    fs.hard_link(Path::new("/vault/gone.md"), "/vault/link.md");
}

/// As `ln`: a link onto a taken name fails, so a test cannot think it replaced a note.
#[test]
#[should_panic(expected = "MemFs fixture: /vault/b.md: AlreadyExists")]
fn a_fixture_link_onto_a_taken_name_panics() {
    let fs = MemFs::new();
    fs.insert_file("/vault/a.md", "a");
    fs.insert_file("/vault/b.md", "b");
    fs.hard_link(Path::new("/vault/a.md"), "/vault/b.md");
}

fn create_note(fs: &MemFs, path: &str) -> Option<u64> {
    let created = block_on(fs.create(Path::new(path), New::Note));
    created.ok().map(|identity| identity.inode)
}

#[test]
fn an_empty_fs_mints_inodes_from_one_in_order() {
    let fs = MemFs::new();

    let minted = ["/a.md", "/b.md", "/c.md"].map(|path| create_note(&fs, path));

    assert_eq!(minted, [Some(1), Some(2), Some(3)]);
}

/// A fixture's `u64::MAX - 1`, with the mint after it.
fn fs_given_the_last_but_one_inode() -> MemFs {
    let fs = MemFs::new();
    fs.insert_dir("/vault");
    let given = FileIdentity {
        device: 1,
        inode: u64::MAX - 1,
    };
    fs.insert_file_with_identity("/vault/a.md", "a", given);
    fs
}

#[test]
fn the_mint_after_a_given_last_but_one_inode_is_the_last() {
    let fs = fs_given_the_last_but_one_inode();

    assert_eq!(create_note(&fs, "/vault/b.md"), Some(u64::MAX));
}

#[test]
#[should_panic(expected = "no inode left to mint after 18446744073709551615")]
fn the_mint_after_the_last_minted_inode_panics() {
    let fs = fs_given_the_last_but_one_inode();
    let _ = create_note(&fs, "/vault/b.md");

    let _ = create_note(&fs, "/vault/c.md");
}

/// The panic is the mint's: a save, not a fixture, finds no inode left.
#[test]
#[should_panic(expected = "no inode left to mint after 18446744073709551615")]
fn a_given_last_inode_is_admitted_and_the_next_mint_panics() {
    let fs = MemFs::new();
    fs.insert_dir("/vault");
    let last = FileIdentity {
        device: 1,
        inode: u64::MAX,
    };
    let path = Path::new("/vault/a.md");
    fs.insert_file_with_identity(path, "a", last);

    let Ok(loaded) = block_on(fs.load(path)) else {
        panic!("load must succeed");
    };
    assert_eq!(loaded.identity, last);
    let _ = block_on(fs.save(path, "saved", loaded.stamp));
}

/// `MemFs` compares `Path`s: a `.` past the first component drops, a `..` stays a plain name.
#[test]
fn a_path_drops_a_dot_and_keeps_a_dot_dot_as_a_name() {
    let fs = MemFs::new();
    fs.insert_file("/vault/./c.md", "c");
    fs.insert_dir("/vault/sub");

    assert_eq!(
        fs.read_to_string(Path::new("/vault/c.md")).as_deref(),
        Some("c")
    );
    let up = block_on(fs.load(Path::new("/vault/sub/../c.md")));
    assert!(matches!(up, Err(error) if error.io_kind() == Some(std::io::ErrorKind::NotFound)));
}

#[test]
fn insert_dir_creates_its_parents() {
    let fs = MemFs::new();
    fs.insert_dir("/vault/a/b");

    let Ok(root) = block_on(fs.read_dir(Path::new("/vault"))) else {
        panic!("read_dir must succeed");
    };

    let listed: Vec<_> = root.iter().map(|entry| entry.path.clone()).collect();
    assert_eq!(listed, [PathBuf::from("/vault/a")]);
    assert_eq!(root[0].kind, Kind::Dir);
}

#[test]
fn a_read_dir_gate_parks_until_released() {
    let fs = MemFs::new();
    fs.insert_file("/vault/a.md", "a");

    let gate = fs.block_read_dir("/vault");
    let (listed, ()) = block_on(async {
        let listing = fs.read_dir(Path::new("/vault"));
        let release = async {
            fs.insert_file("/vault/b.md", "b");
            gate.release();
        };
        futures::join!(listing, release)
    });

    let Ok(listed) = listed else {
        panic!("read_dir must succeed");
    };
    assert_eq!(
        listed.len(),
        2,
        "the listing ran after the gate, and sees b.md"
    );
}

#[test]
fn a_create_gate_parks_until_released() {
    let fs = MemFs::new();
    fs.insert_dir("/vault");

    let gate = fs.block_create("/vault/b.md");
    let (created, ()) = block_on(async {
        let create = fs.create(Path::new("/vault/b.md"), New::Note);
        let release = async {
            assert_eq!(fs.read_to_string(Path::new("/vault/b.md")), None);
            gate.release();
        };
        futures::join!(create, release)
    });

    assert!(created.is_ok(), "{created:?}");
    assert!(fs.read_to_string(Path::new("/vault/b.md")).is_some());
}

#[test]
fn a_save_parked_after_the_write_already_moved_the_inode() {
    let fs = MemFs::new();
    fs.insert_file("/vault/a.md", "before");
    let path = Path::new("/vault/a.md");
    let Ok(before) = block_on(fs.load(path)) else {
        panic!("load must succeed");
    };

    let gate = fs.block_after_save("/vault/a.md");
    let mut write = Box::pin(fs.save(path, "after", before.stamp));
    assert!(block_on(async { futures::poll!(write.as_mut()) }).is_pending());
    let Ok(during) = block_on(fs.load(path)) else {
        panic!("load must succeed");
    };
    assert_eq!(during.text, "after");
    assert_ne!(during.identity, before.identity);

    gate.release();
    let Ok(saved) = block_on(write) else {
        panic!("the save must succeed");
    };
    assert_eq!(saved.identity, during.identity);
}

#[test]
fn read_dirs_counts_each_listing() {
    let fs = MemFs::new();
    fs.insert_dir("/vault");
    let _ = block_on(fs.read_dir(Path::new("/vault")));
    let _ = block_on(fs.read_dir(Path::new("/vault")));
    let _ = block_on(fs.read_dir(Path::new("/vault/gone")));

    assert_eq!(fs.read_dirs(Path::new("/vault")), 2);
    assert_eq!(fs.read_dirs(Path::new("/vault/gone")), 1);
    assert_eq!(fs.read_dirs(Path::new("/vault/other")), 0);
}

#[test]
fn check_dir_refuses_an_unreadable_folder_and_lists_nothing() {
    let fs = MemFs::new();
    fs.insert_dir("/vault/f");

    fs.make_unreadable("/vault/f");
    assert!(block_on(fs.check_dir(Path::new("/vault/f"))).is_err());
    assert_eq!(fs.read_dirs(Path::new("/vault/f")), 0, "it lists nothing");
}

#[test]
fn replace_bytes_honours_unwritable() {
    let fs = MemFs::new();
    fs.insert_bytes("/cache/a.idx", b"before".to_vec());
    fs.make_unwritable("/cache/a.idx");

    let result = block_on(fs.replace_bytes(Path::new("/cache/a.idx"), b"after"));

    assert!(matches!(
        result,
        Err(VaultError::Io { source, .. }) if source.kind() == std::io::ErrorKind::PermissionDenied
    ));
    assert_eq!(
        fs.read_to_string(Path::new("/cache/a.idx")).as_deref(),
        Some("before")
    );
}

#[test]
fn list_files_counts_no_read_dir() {
    let fs = MemFs::new();
    fs.insert_file("/vault/themes/a.txt", "x");
    let dir = Path::new("/vault/themes");
    let listed_before = fs.read_dirs(dir);

    let _ = block_on(fs.list_files(dir));

    assert_eq!(fs.read_dirs(dir), listed_before, "not a vault listing");
}

#[test]
fn list_files_skips_save_temp_files_and_non_utf8_dotfiles() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;

    let fs = MemFs::new();
    let dir = Path::new("/vault/themes");
    fs.insert_file(dir.join("a.json"), "x");
    fs.insert_file(dir.join("a.json.inkra-1-2.tmp"), "x");
    fs.insert_file(dir.join(OsStr::from_bytes(b".\xff")), "x");

    let files = block_on(fs.list_files(dir)).ok();

    assert_eq!(files, Some(vec![dir.join("a.json")]));
}

#[test]
fn a_load_refused_as_not_utf8_is_counted() {
    let fs = MemFs::new();
    fs.insert_bytes("/vault/a.md", [b'a', 0xff]);

    let _ = block_on(fs.load(Path::new("/vault/a.md")));

    assert_eq!(fs.loads(Path::new("/vault/a.md")), 1);
}

#[test]
#[should_panic(expected = "/vault/a.md")]
fn reading_bytes_that_are_not_utf8_as_a_string_names_the_path() {
    let fs = MemFs::new();
    fs.insert_bytes("/vault/a.md", [0xff]);

    let _ = fs.read_to_string(Path::new("/vault/a.md"));
}

#[test]
fn insert_with_mtime_sets_the_mtime_and_the_size_follows_the_bytes() {
    let fs = MemFs::new();
    let mtime = Mtime(SystemTime::UNIX_EPOCH + Duration::from_millis(1_500));
    fs.insert_with_mtime("/vault/a.md", "héllo", mtime);

    assert_eq!(stamp_of(&fs, "/vault/a.md"), Stamp { mtime, size: 6 });
    let Ok(listed) = block_on(fs.read_dir(Path::new("/vault"))) else {
        panic!("read_dir must succeed");
    };
    assert_eq!((listed[0].mtime, listed[0].size), (mtime, 6));
}

/// Twin of `real_fs`'s, not an `Fs` rule: on disk it takes a sparse file, which `Fs` cannot make.
#[test]
fn load_refuses_a_file_over_the_cap() {
    let fs = MemFs::new();
    let over = usize::try_from(MAX_TEXT_BYTES + 1).unwrap_or(usize::MAX);
    fs.insert_bytes("/vault/huge.md", vec![b'a'; over]);
    fs.insert_file("/vault/small.md", "four");

    let error = block_on(fs.load(Path::new("/vault/huge.md"))).err();
    let loaded = block_on(fs.load(Path::new("/vault/small.md"))).ok();

    assert_eq!(
        error.and_then(|error| error.io_kind()),
        Some(std::io::ErrorKind::FileTooLarge)
    );
    assert_eq!(loaded.map(|loaded| loaded.text).as_deref(), Some("four"));
}

/// Not an `Fs` rule: on disk it writes 64 MiB, where `real_fs`'s over-the-cap case uses a sparse file.
#[test]
fn load_accepts_a_file_at_the_cap() {
    let fs = MemFs::new();
    let cap = usize::try_from(MAX_TEXT_BYTES).unwrap_or(usize::MAX);
    fs.insert_bytes("/vault/full.md", vec![b'a'; cap]);

    let loaded = block_on(fs.load(Path::new("/vault/full.md"))).ok();

    assert_eq!(loaded.map(|loaded| loaded.text.len()), Some(cap));
}

#[test]
fn read_bytes_of_a_missing_or_unreadable_file_fails() {
    let fs = MemFs::new();
    fs.insert_bytes("/cache/locked.idx", b"x".to_vec());
    fs.make_unreadable("/cache/locked.idx");

    let missing = block_on(fs.read_bytes(Path::new("/cache/gone.idx"), 64)).err();
    let locked = block_on(fs.read_bytes(Path::new("/cache/locked.idx"), 64)).err();

    assert_eq!(
        missing.and_then(|error| error.io_kind()),
        Some(std::io::ErrorKind::NotFound)
    );
    assert_eq!(
        locked.and_then(|error| error.io_kind()),
        Some(std::io::ErrorKind::PermissionDenied)
    );
}

#[test]
fn a_blocked_read_bytes_waits_for_its_gate_and_counts_no_load() {
    let fs = MemFs::new();
    fs.insert_bytes("/cache/index.idx", b"cache".to_vec());
    let file = Path::new("/cache/index.idx");

    let gate = fs.block_read_bytes(file);
    let mut read = Box::pin(fs.read_bytes(file, 64));
    assert!(read.as_mut().now_or_never().is_none());

    gate.release();
    assert_eq!(block_on(read).ok().as_deref(), Some(&b"cache"[..]));
    assert_eq!(fs.loads(file), 0, "`loads` counts the notes' loads only");
    assert_eq!(fs.reads(file), 1);
}

#[test]
fn reads_are_counted_per_path() {
    let fs = MemFs::new();
    let (file, other) = (Path::new("/cache/a.idx"), Path::new("/cache/b.idx"));
    fs.insert_bytes(file, b"a".to_vec());
    fs.insert_bytes(other, b"b".to_vec());

    assert_eq!(fs.reads(file), 0);
    let _ = block_on(fs.read_bytes(file, 64));
    assert_eq!(fs.reads(file), 1);
    let _ = block_on(fs.read_bytes(file, 64));
    assert_eq!(fs.reads(file), 2);
    assert_eq!(fs.reads(other), 0);
}

#[test]
fn a_blocked_replace_stores_nothing_until_its_gate_opens() {
    let fs = MemFs::new();
    let file = Path::new("/cache/index.idx");
    fs.insert_bytes(file, b"old".to_vec());

    let gate = fs.block_replace(file);
    let mut replace = Box::pin(fs.replace_bytes(file, b"new"));
    assert!(replace.as_mut().now_or_never().is_none());
    assert_eq!(fs.read_to_string(file).as_deref(), Some("old"));

    gate.release();
    assert!(block_on(replace).is_ok());
    assert_eq!(fs.read_to_string(file).as_deref(), Some("new"));
}
