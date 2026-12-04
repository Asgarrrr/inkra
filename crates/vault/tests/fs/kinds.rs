//! The kind each failed call reports, and the path it names, the same on both backends.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use futures::executor::block_on;
use inkra_vault::{Fs, Kind, New, VaultError};

use crate::{absent, listed, on_both, outcome};

/// The outcome of each call the app or the walk branches on, set up through `fs` alone.
fn failure_kinds(fs: &dyn Fs, root: &Path) -> Vec<(&'static str, Result<(), Option<ErrorKind>>)> {
    let (a, b, folder) = (root.join("a.md"), root.join("b.md"), root.join("f"));
    block_on(fs.create(&a, New::Note)).expect("create a");
    block_on(fs.create(&b, New::Note)).expect("create b");
    block_on(fs.create(&folder, New::Dir)).expect("create f");
    block_on(fs.create(&folder.join("child.md"), New::Note)).expect("create f/child.md");
    vec![
        (
            "create onto a note",
            outcome(block_on(fs.create(&a, New::Note))),
        ),
        (
            "create onto a folder",
            outcome(block_on(fs.create(&folder, New::Dir))),
        ),
        ("rename onto a note", outcome(block_on(fs.rename(&a, &b)))),
        (
            "rename onto a folder",
            outcome(block_on(fs.rename(&a, &folder))),
        ),
        (
            "load a missing note",
            outcome(block_on(fs.load(&root.join("gone.md")))),
        ),
        (
            "load under a missing folder",
            outcome(block_on(fs.load(&root.join("gone").join("a.json")))),
        ),
        (
            "read_bytes a missing file",
            outcome(block_on(fs.read_bytes(&root.join("gone.idx"), 64))),
        ),
        (
            "read_dir a missing folder",
            outcome(block_on(fs.read_dir(&root.join("gone")))),
        ),
        // The kind `walk_changed` reads as gone.
        ("read_dir a note", outcome(block_on(fs.read_dir(&a)))),
        (
            "remove_file a folder",
            outcome(block_on(fs.remove_file(&folder))),
        ),
        (
            "rename a folder under itself",
            outcome(block_on(fs.rename(&folder, &folder.join("inner")))),
        ),
        (
            "rename a note under itself",
            outcome(block_on(fs.rename(&a, &a.join("inner.md")))),
        ),
        (
            "rename a folder onto its own child",
            outcome(block_on(fs.rename(&folder, &folder.join("child.md")))),
        ),
    ]
}

/// App tests run on `MemFs` only: a kind it reports differently from `RealFs` passes them and breaks on disk.
#[test]
fn io_kinds() {
    let failed = |kind| Err(Some(kind));
    on_both(
        "io-kinds",
        failure_kinds,
        &vec![
            ("create onto a note", failed(ErrorKind::AlreadyExists)),
            ("create onto a folder", failed(ErrorKind::AlreadyExists)),
            ("rename onto a note", failed(ErrorKind::AlreadyExists)),
            ("rename onto a folder", failed(ErrorKind::AlreadyExists)),
            ("load a missing note", failed(ErrorKind::NotFound)),
            ("load under a missing folder", failed(ErrorKind::NotFound)),
            ("read_bytes a missing file", failed(ErrorKind::NotFound)),
            ("read_dir a missing folder", failed(ErrorKind::NotFound)),
            ("read_dir a note", failed(ErrorKind::NotADirectory)),
            ("remove_file a folder", failed(ErrorKind::PermissionDenied)),
            (
                "rename a folder under itself",
                failed(ErrorKind::InvalidInput),
            ),
            (
                "rename a note under itself",
                failed(ErrorKind::NotADirectory),
            ),
            (
                "rename a folder onto its own child",
                failed(ErrorKind::AlreadyExists),
            ),
        ],
    );
}

/// The path a failed save names, by its role: never compared as a path, since a temp's name
/// carries a process-wide counter.
#[derive(Debug, PartialEq)]
enum Named {
    Note,
    /// Beside the note, named `<note>.inkra-<pid>-<counter>.tmp`.
    Temp,
    Other(PathBuf),
}

/// Saves a new note at `note`, which must fail, and reports the kind and the path's role.
fn failed_save(fs: &dyn Fs, note: &Path) -> (ErrorKind, Named) {
    let error = block_on(fs.save(note, "ours", absent())).expect_err("the save fails");
    let VaultError::Io { path, source } = error else {
        panic!("a failed save with nothing preserved is Io: {error}");
    };
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let note_name = note.file_name().unwrap_or_default().to_string_lossy();
    let named = if path == note {
        Named::Note
    } else if path.parent() == note.parent()
        && name.starts_with(&format!("{note_name}.inkra-"))
        && name.ends_with(".tmp")
    {
        Named::Temp
    } else {
        Named::Other(path)
    };
    (source.kind(), named)
}

#[test]
fn a_failed_save_names_the_step_that_failed() {
    on_both(
        "failed-save",
        |fs, root| {
            let rows = vec![(
                "under a missing folder",
                failed_save(fs, &root.join("f").join("a.md")),
            )];
            (rows, listed(fs, root))
        },
        &(
            vec![("under a missing folder", (ErrorKind::NotFound, Named::Temp))],
            Vec::<(String, Kind)>::new(),
        ),
    );
}
