use std::io::ErrorKind;
use std::path::Path;

use futures::executor::block_on;

use super::MemFs;
use crate::fs::{FileIdentity, Fs, New, Stamp, VaultError};
use crate::temp::is_temp;

#[test]
fn block_after_rename_parks_after_the_file_moved() {
    let fs = MemFs::new();
    fs.insert_file("/vault/a.md", "alpha");

    let gate = fs.block_after_rename("/vault/a.md");
    let mut rename = Box::pin(fs.rename(Path::new("/vault/a.md"), Path::new("/vault/z.md")));
    assert!(block_on(async { futures::poll!(rename.as_mut()) }).is_pending());
    assert_eq!(fs.read_to_string(Path::new("/vault/a.md")), None);
    assert_eq!(
        fs.read_to_string(Path::new("/vault/z.md")).as_deref(),
        Some("alpha"),
        "the file is at its new path while the rename is parked"
    );

    gate.release();
    block_on(rename).expect("the rename finishes once released");
}

#[test]
fn hold_loads_parks_every_load_until_released() {
    let fs = MemFs::new();
    let path = Path::new("/vault/a.md");
    fs.insert_file(path, "alpha");

    let gate = fs.hold_loads(path);
    let mut first = Box::pin(fs.load(path));
    let mut second = Box::pin(fs.load(path));
    assert!(block_on(async { futures::poll!(first.as_mut()) }).is_pending());
    assert!(block_on(async { futures::poll!(second.as_mut()) }).is_pending());

    gate.release();
    for load in [first, second] {
        assert_eq!(block_on(load).expect("loads once released").text, "alpha");
    }
}

#[test]
fn fail_next_saves_fails_that_many_saves_then_writes() {
    let fs = MemFs::new();
    let path = Path::new("/vault/a.md");
    fs.insert_file(path, "alpha");
    let stamp = block_on(fs.load(path)).expect("loads").stamp;

    fs.fail_next_saves(path, 2, ErrorKind::Interrupted);
    for _ in 0..2 {
        let error = block_on(fs.save(path, "beta", stamp)).expect_err("an injected failure");
        assert!(
            matches!(&error, VaultError::Io { source, .. } if source.kind() == ErrorKind::Interrupted),
            "{error}"
        );
    }
    assert_eq!(fs.read_to_string(path).as_deref(), Some("alpha"));

    block_on(fs.save(path, "beta", stamp)).expect("the third save writes");
    assert_eq!(fs.read_to_string(path).as_deref(), Some("beta"));
}

#[test]
fn fail_next_replaces_fails_that_many_replaces_and_keeps_the_old_bytes() {
    let fs = MemFs::new();
    let path = Path::new("/cache/a.idx");
    fs.insert_bytes(path, b"old".to_vec());

    fs.fail_next_replaces(path, 2, ErrorKind::StorageFull);
    let failures = [
        block_on(fs.replace_bytes(path, b"new")),
        block_on(fs.replace_bytes(path, b"new")),
    ];
    for result in failures {
        let error = result.expect_err("an injected failure");
        assert_eq!(error.io_kind(), Some(ErrorKind::StorageFull));
    }
    assert_eq!(fs.read_to_string(path).as_deref(), Some("old"));

    block_on(fs.replace_bytes(path, b"new")).expect("the third replace writes");
    assert_eq!(fs.read_to_string(path).as_deref(), Some("new"));
}

#[test]
fn remove_file_fails_as_fail_next_removes_asks_then_removes() {
    let fs = MemFs::new();
    let path = Path::new("/cache/a.idx");
    fs.insert_bytes(path, b"old".to_vec());

    fs.fail_next_removes(path, 1, ErrorKind::PermissionDenied);
    let error = block_on(fs.remove_file(path)).expect_err("an injected failure");
    assert_eq!(error.io_kind(), Some(ErrorKind::PermissionDenied));
    assert_eq!(fs.read_to_string(path).as_deref(), Some("old"));

    block_on(fs.remove_file(path)).expect("the second remove removes");
    assert_eq!(fs.read_to_string(path), None);
}

#[test]
fn fail_next_saves_after_preserve_keeps_one_copy_and_reports_unwritten() {
    let fs = MemFs::new();
    let path = Path::new("/vault/a.md");
    fs.insert_file(path, "alpha");
    let stale = block_on(fs.load(path)).expect("loads").stamp;
    fs.insert_file(path, "theirs");

    fs.fail_next_saves_after_preserve(path, 2, ErrorKind::Interrupted);
    let error = block_on(fs.save(path, "mine", stale)).expect_err("fails after preserving");
    assert_eq!(
        error.io_kind(),
        Some(ErrorKind::Interrupted),
        "the cause's kind"
    );
    let VaultError::Unwritten {
        preserved,
        stamp,
        source,
    } = error
    else {
        panic!("not Unwritten: {error}");
    };
    assert!(
        matches!(&*source, VaultError::Io { source, .. } if source.kind() == ErrorKind::Interrupted),
        "{source}"
    );
    assert_eq!(fs.read_to_string(&preserved).as_deref(), Some("theirs"));
    assert_eq!(fs.read_to_string(path).as_deref(), Some("theirs"));

    let saved = block_on(fs.save(path, "mine", stamp)).expect("the kept stamp preserves nothing");
    assert_eq!(saved.preserved, None);
    assert_eq!(fs.read_to_string(path).as_deref(), Some("mine"));
    let copies = block_on(fs.read_dir(Path::new("/vault")))
        .expect("lists")
        .into_iter()
        .filter(|entry| entry.path.to_string_lossy().contains("conflict"))
        .count();
    assert_eq!(copies, 1);
}

/// The path an io error names, under an `Unwritten`'s preserving save.
fn failed_at(error: &VaultError) -> &Path {
    match error {
        VaultError::Io { path, .. } | VaultError::NotUtf8 { path } => path,
        VaultError::Unwritten { source, .. } => failed_at(source),
    }
}

/// A note and its stamp, then the same note rewritten behind it when `conflicting`.
fn note(conflicting: bool) -> (MemFs, &'static Path, Stamp) {
    let fs = MemFs::new();
    let path = Path::new("/vault/a.md");
    fs.insert_file(path, "alpha");
    let stamp = block_on(fs.load(path)).expect("loads").stamp;
    if conflicting {
        fs.insert_file(path, "theirs");
    }
    (fs, path, stamp)
}

#[test]
fn a_save_that_fails_to_write_names_its_temp_as_real_fs_does() {
    let (unwritable, path, stamp) = note(false);
    unwritable.make_unwritable(path);
    let (failing, _, _) = note(false);
    failing.fail_next_saves(path, 1, ErrorKind::Interrupted);
    let (after_preserve, _, stale) = note(true);
    after_preserve.fail_next_saves_after_preserve(path, 1, ErrorKind::Interrupted);
    let cases = [
        ("make_unwritable", path, unwritable.save(path, "x", stamp)),
        ("fail_next_saves", path, failing.save(path, "x", stamp)),
        (
            "fail_next_saves_after_preserve",
            path,
            after_preserve.save(path, "x", stale),
        ),
    ];

    for (seam, note, save) in cases {
        let error = block_on(save).expect_err(seam);
        let at = failed_at(&error);
        assert!(
            is_temp(at.file_name().unwrap_or_default()) && at.parent() == note.parent(),
            "{seam}: {error}"
        );
    }
}

/// `RealFs::preserve` creates the copy first, so a read-only folder refuses it there.
#[test]
fn a_conflicting_save_into_a_read_only_folder_names_the_copy_it_could_not_make() {
    let (refused, path, stale) = note(true);
    refused.make_unwritable(path);
    let (writable, _, _) = note(true);

    let error = block_on(refused.save(path, "x", stale)).expect_err("a read-only folder");
    let copy = block_on(writable.save(path, "x", stale))
        .expect("writes")
        .preserved
        .expect("a conflict copy");

    let VaultError::Io { path: at, source } = &error else {
        panic!("nothing was preserved, so not Unwritten: {error}");
    };
    assert_eq!((at, source.kind()), (&copy, ErrorKind::PermissionDenied));
    assert_eq!(refused.read_to_string(&copy), None);
}

/// The identity and stamp a new note gets next.
fn next_mint(fs: &MemFs) -> Option<(FileIdentity, Stamp)> {
    let path = Path::new("/vault/next.md");
    let identity = block_on(fs.create(path, New::Note)).ok()?;
    Some((identity, block_on(fs.load(path)).ok()?.stamp))
}

/// A writer refuses before it mints: after a refused write, the next mint is an untouched twin's.
#[test]
fn a_refused_write_spends_no_inode_and_no_tick() {
    let twin = || {
        let (fs, path, stale) = note(true);
        fs.insert_dir("/vault/f");
        (fs, path, stale)
    };
    let (copy, path, stale) = twin();
    copy.make_unwritable(path);
    let (create, ..) = twin();
    let (replace, ..) = twin();
    let (untouched, ..) = twin();

    let refused = [
        (
            "conflict copy",
            &copy,
            block_on(copy.save(path, "x", stale)).err(),
        ),
        (
            "put",
            &create,
            block_on(create.create(path, New::Note)).err(),
        ),
        (
            "write_file",
            &replace,
            block_on(replace.replace_bytes(Path::new("/vault/f"), b"x")).err(),
        ),
    ];

    let expected = next_mint(&untouched);
    for (writer, fs, error) in refused {
        assert!(error.is_some(), "{writer} was not refused");
        assert_eq!(next_mint(fs), expected, "{writer} spent a mint");
    }
}

#[test]
fn make_unreadable_refuses_a_load_of_that_file() {
    let fs = MemFs::new();
    fs.insert_file("/vault/a.md", "alpha");
    fs.insert_file("/vault/b.md", "beta");

    fs.make_unreadable("/vault/a.md");

    let error = block_on(fs.load(Path::new("/vault/a.md"))).expect_err("a is unreadable");
    assert!(
        matches!(&error, VaultError::Io { source, .. } if source.kind() == ErrorKind::PermissionDenied),
        "{error}"
    );
    block_on(fs.load(Path::new("/vault/b.md"))).expect("b still loads");
}

#[test]
fn make_unreadable_adds_to_the_files_already_refused() {
    let fs = MemFs::new();
    fs.insert_file("/vault/a.md", "alpha");
    fs.insert_file("/vault/b.md", "beta");

    fs.make_unreadable("/vault/a.md");
    fs.make_unreadable("/vault/b.md");

    block_on(fs.load(Path::new("/vault/a.md"))).expect_err("a is unreadable");
    block_on(fs.load(Path::new("/vault/b.md"))).expect_err("b is unreadable");

    fs.make_readable("/vault/a.md");

    block_on(fs.load(Path::new("/vault/a.md"))).expect("a reads again");
    block_on(fs.load(Path::new("/vault/b.md"))).expect_err("b is still unreadable");
}

#[test]
fn make_unwatchable_refuses_the_watch() {
    let fs = MemFs::new();
    fs.make_unwatchable("/vault");

    let error = fs.watch(Path::new("/vault")).err().expect("refused");
    assert!(
        matches!(&error, VaultError::Io { source, .. } if source.kind() == ErrorKind::PermissionDenied),
        "{error}"
    );
    assert!(
        fs.watch(Path::new("/other")).is_ok(),
        "only the listed root"
    );
}

#[test]
fn make_untrashable_refuses_the_trash_of_that_file() {
    let fs = MemFs::new();
    fs.insert_file("/vault/a.md", "alpha");
    fs.insert_file("/vault/b.md", "beta");

    fs.make_untrashable("/vault/a.md");

    let error = block_on(fs.trash(Path::new("/vault/a.md"))).expect_err("a is untrashable");
    assert!(
        matches!(&error, VaultError::Io { source, .. } if source.kind() == ErrorKind::PermissionDenied),
        "{error}"
    );
    assert_eq!(
        fs.read_to_string(Path::new("/vault/a.md")).as_deref(),
        Some("alpha")
    );
    block_on(fs.trash(Path::new("/vault/b.md"))).expect("b still trashes");
    assert_eq!(fs.read_to_string(Path::new("/vault/b.md")), None);
}

#[test]
fn make_uncreatable_refuses_a_create_and_a_rename_onto_that_path() {
    let fs = MemFs::new();
    fs.insert_file("/vault/a.md", "alpha");

    fs.make_uncreatable("/vault/new.md");

    let created = block_on(fs.create(Path::new("/vault/new.md"), New::Note));
    assert_eq!(
        created.err().and_then(|error| error.io_kind()),
        Some(ErrorKind::PermissionDenied)
    );
    let renamed = block_on(fs.rename(Path::new("/vault/a.md"), Path::new("/vault/new.md")));
    assert_eq!(
        renamed.err().and_then(|error| error.io_kind()),
        Some(ErrorKind::PermissionDenied)
    );
    assert_eq!(
        fs.read_to_string(Path::new("/vault/a.md")).as_deref(),
        Some("alpha")
    );
    block_on(fs.create(Path::new("/vault/other.md"), New::Note)).expect("another path creates");
}
