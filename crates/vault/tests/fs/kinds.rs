//! The kind each failed call reports, and the path it names, the same on both backends.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use futures::executor::block_on;
use inkra_vault::{Fs, Kind, MAX_TEXT_BYTES, New, VaultError};

use crate::{absent, listed, on_both, outcome};

type Row = (&'static str, Result<(), Option<ErrorKind>>);

/// `a.md`, `b.md`, and folder `f` holding `child.md`, made through `fs` alone.
fn notes_and_a_folder(fs: &dyn Fs, root: &Path) -> (PathBuf, PathBuf, PathBuf) {
    let (a, b, folder) = (root.join("a.md"), root.join("b.md"), root.join("f"));
    block_on(fs.create(&a, New::Note)).expect("create a");
    block_on(fs.create(&b, New::Note)).expect("create b");
    block_on(fs.create(&folder, New::Dir)).expect("create f");
    block_on(fs.create(&folder.join("child.md"), New::Note)).expect("create f/child.md");
    (a, b, folder)
}

/// The outcome of each call the app or the walk branches on.
fn failure_kinds(fs: &dyn Fs, root: &Path) -> Vec<Row> {
    let (a, b, folder) = notes_and_a_folder(fs, root);
    let (empty, inner) = (root.join("e"), folder.join("g"));
    block_on(fs.create(&empty, New::Dir)).expect("create e");
    block_on(fs.create(&inner, New::Dir)).expect("create f/g");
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
            "rename a folder onto a note",
            outcome(block_on(fs.rename(&folder, &b))),
        ),
        (
            "rename a folder onto an empty folder",
            outcome(block_on(fs.rename(&folder, &empty))),
        ),
        (
            "rename a folder onto its parent",
            outcome(block_on(fs.rename(&inner, &folder))),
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

/// A folder where a file is expected, a path under a note, and a missing rename source.
fn resolution_kinds(fs: &dyn Fs, root: &Path) -> Vec<Row> {
    let (a, b, folder) = notes_and_a_folder(fs, root);
    let gone = root.join("gone.md");
    vec![
        (
            "save onto a folder",
            outcome(block_on(fs.save(&folder, "ours", absent()))),
        ),
        (
            "replace_bytes onto a folder",
            outcome(block_on(fs.replace_bytes(&folder, b"ours"))),
        ),
        ("load a folder", outcome(block_on(fs.load(&folder)))),
        (
            "read_bytes a folder",
            outcome(block_on(fs.read_bytes(&folder, MAX_TEXT_BYTES))),
        ),
        (
            "rename a missing note onto itself",
            outcome(block_on(fs.rename(&gone, &gone))),
        ),
        (
            "rename a note onto itself",
            outcome(block_on(fs.rename(&a, &a))),
        ),
        (
            "rename a missing note onto a note",
            outcome(block_on(fs.rename(&gone, &a))),
        ),
        (
            "load under a note",
            outcome(block_on(fs.load(&a.join("x.md")))),
        ),
        (
            "load two levels under a note",
            outcome(block_on(fs.load(&a.join("g").join("x.md")))),
        ),
        (
            "save under a note",
            outcome(block_on(fs.save(&a.join("x.md"), "ours", absent()))),
        ),
        (
            "create a note under a note",
            outcome(block_on(fs.create(&a.join("x.md"), New::Note))),
        ),
        (
            "create a folder under a note",
            outcome(block_on(fs.create(&a.join("g"), New::Dir))),
        ),
        (
            "read_dir under a note",
            outcome(block_on(fs.read_dir(&a.join("g")))),
        ),
        (
            "check_dir under a note",
            outcome(block_on(fs.check_dir(&a.join("g")))),
        ),
        (
            "remove_file under a note",
            outcome(block_on(fs.remove_file(&a.join("x.md")))),
        ),
        (
            "rename a note into a note",
            outcome(block_on(fs.rename(&b, &a.join("x.md")))),
        ),
        (
            "rename from under a note",
            outcome(block_on(fs.rename(&a.join("x.md"), &root.join("c.md")))),
        ),
        (
            "create_parents under a note",
            outcome(block_on(fs.create_parents(&a.join("x.md")))),
        ),
        (
            "create_parents two levels under a note",
            outcome(block_on(fs.create_parents(&a.join("g").join("x.md")))),
        ),
        (
            "replace_bytes under a note",
            outcome(block_on(fs.replace_bytes(&a.join("x.json"), b"{}"))),
        ),
        (
            "remove_file a missing file",
            outcome(block_on(fs.remove_file(&gone))),
        ),
    ]
}

/// App tests run on `MemFs` only: a kind it reports differently from `RealFs` passes them and breaks on disk.
#[test]
fn io_kinds() {
    let failed = |kind| Err(Some(kind));
    on_both(
        failure_kinds,
        &vec![
            ("create onto a note", failed(ErrorKind::AlreadyExists)),
            ("create onto a folder", failed(ErrorKind::AlreadyExists)),
            ("rename onto a note", failed(ErrorKind::AlreadyExists)),
            ("rename onto a folder", failed(ErrorKind::AlreadyExists)),
            (
                "rename a folder onto a note",
                failed(ErrorKind::AlreadyExists),
            ),
            (
                "rename a folder onto an empty folder",
                failed(ErrorKind::AlreadyExists),
            ),
            (
                "rename a folder onto its parent",
                failed(ErrorKind::AlreadyExists),
            ),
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

/// As the kernel resolves a path: `Owner::of` and the save's step rule branch on these kinds.
#[test]
fn a_path_resolves_as_the_kernel_resolves_it() {
    let failed = |kind| Err(Some(kind));
    on_both(
        resolution_kinds,
        &vec![
            ("save onto a folder", failed(ErrorKind::IsADirectory)),
            (
                "replace_bytes onto a folder",
                failed(ErrorKind::IsADirectory),
            ),
            ("load a folder", failed(ErrorKind::IsADirectory)),
            ("read_bytes a folder", failed(ErrorKind::IsADirectory)),
            (
                "rename a missing note onto itself",
                failed(ErrorKind::NotFound),
            ),
            ("rename a note onto itself", Ok(())),
            (
                "rename a missing note onto a note",
                failed(ErrorKind::NotFound),
            ),
            ("load under a note", failed(ErrorKind::NotADirectory)),
            (
                "load two levels under a note",
                failed(ErrorKind::NotADirectory),
            ),
            ("save under a note", failed(ErrorKind::NotADirectory)),
            (
                "create a note under a note",
                failed(ErrorKind::NotADirectory),
            ),
            (
                "create a folder under a note",
                failed(ErrorKind::NotADirectory),
            ),
            ("read_dir under a note", failed(ErrorKind::NotADirectory)),
            ("check_dir under a note", failed(ErrorKind::NotADirectory)),
            ("remove_file under a note", failed(ErrorKind::NotADirectory)),
            (
                "rename a note into a note",
                failed(ErrorKind::NotADirectory),
            ),
            ("rename from under a note", failed(ErrorKind::NotADirectory)),
            (
                "create_parents under a note",
                failed(ErrorKind::AlreadyExists),
            ),
            (
                "create_parents two levels under a note",
                failed(ErrorKind::NotADirectory),
            ),
            (
                "replace_bytes under a note",
                failed(ErrorKind::AlreadyExists),
            ),
            ("remove_file a missing file", Ok(())),
        ],
    );
}

/// The path a failed save names, by role: a temp's name carries a process-wide counter.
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
        |fs, root| {
            let (a, folder) = (root.join("a.md"), root.join("f"));
            block_on(fs.create(&a, New::Note)).expect("create a");
            block_on(fs.create(&folder, New::Dir)).expect("create f");
            let rows = vec![
                (
                    "under a missing folder",
                    failed_save(fs, &root.join("gone").join("a.md")),
                ),
                ("under a note", failed_save(fs, &a.join("x.md"))),
                ("onto a folder", failed_save(fs, &folder)),
            ];
            (rows, listed(fs, root))
        },
        &(
            vec![
                ("under a missing folder", (ErrorKind::NotFound, Named::Temp)),
                ("under a note", (ErrorKind::NotADirectory, Named::Note)),
                ("onto a folder", (ErrorKind::IsADirectory, Named::Note)),
            ],
            vec![("a.md".to_owned(), Kind::Note), ("f".to_owned(), Kind::Dir)],
        ),
    );
}
