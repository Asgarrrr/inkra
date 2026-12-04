//! Reading through `Fs`: what `load`, `read_bytes`, `read_dir`, `list_files` and `check_dir`
//! observe, the same on both backends.

use std::io::ErrorKind;

use futures::executor::block_on;
use inkra_vault::{Kind, New, VaultError};

use crate::{absent, kind_of, listed, on_both, put, read};

#[test]
fn load_folds_line_endings_and_stamps_the_stored_bytes() {
    on_both(
        "load-folds",
        |fs, root| {
            let note = root.join("note.md");
            block_on(fs.save(&note, "été\r\ntwo\r\n", absent())).expect("save");
            let loaded = block_on(fs.load(&note)).expect("load");
            (
                loaded.text,
                loaded.stamp.size,
                loaded.identity.inode != 0,
                read(fs, &note),
            )
        },
        &(
            "été\ntwo\n".to_owned(),
            12,
            true,
            Some("été\r\ntwo\r\n".to_owned()),
        ),
    );
}

/// An asset need not be UTF-8, which `load` refuses.
#[test]
fn bytes_that_are_not_utf8_read_as_bytes_and_do_not_load() {
    const BYTES: &[u8] = b"\x89PNG\r\n\x1a\n\xff\x00";
    on_both(
        "not-utf8",
        |fs, root| {
            let file = root.join("photo.png");
            put(fs, &file, BYTES);
            let refused = match block_on(fs.load(&file)) {
                Err(VaultError::NotUtf8 { path }) => Some(path == file),
                _ => None,
            };
            (block_on(fs.read_bytes(&file, 64)).ok(), refused)
        },
        &(Some(BYTES.to_vec()), Some(true)),
    );
}

#[test]
fn read_bytes_reads_max_len_and_refuses_one_byte_more() {
    on_both(
        "read-bytes-cap",
        |fs, root| {
            let file = root.join("index.idx");
            put(fs, &file, b"\x00\xffcache");
            (
                block_on(fs.read_bytes(&file, 7)).ok(),
                kind_of(block_on(fs.read_bytes(&file, 6))),
            )
        },
        &(
            Some(b"\x00\xffcache".to_vec()),
            Some(ErrorKind::FileTooLarge),
        ),
    );
}

/// App tests run on `MemFs` only: a file it lists differently from `RealFs` passes them and breaks on disk.
#[test]
fn read_dir_lists_direct_children_by_kind() {
    on_both(
        "read-dir",
        |fs, root| {
            for file in [
                "a.md",
                "B.MD",
                "c.Md",
                "d.mdx",
                "e.markdown",
                "photo.png",
                "README",
                "md",
                ".hidden.md",
                ".git/config",
                "sub/b.md",
            ] {
                put(fs, &root.join(file), "x");
            }
            block_on(fs.create(&root.join("empty"), New::Dir)).expect("create");
            // Last: a write of `a.md` sweeps the orphan temps named after it.
            put(fs, &root.join("a.md.inkra-1-2.tmp"), "t");
            listed(fs, root)
        },
        &[
            ("B.MD", Kind::Note),
            ("README", Kind::Asset),
            ("a.md", Kind::Note),
            ("c.Md", Kind::Note),
            ("d.mdx", Kind::Asset),
            ("e.markdown", Kind::Asset),
            ("empty", Kind::Dir),
            ("md", Kind::Asset),
            ("photo.png", Kind::Asset),
            ("sub", Kind::Dir),
        ]
        .map(|(name, kind)| (name.to_owned(), kind))
        .to_vec(),
    );
}

#[test]
fn read_dir_reports_the_size_and_identity_load_reports() {
    on_both(
        "read-dir-size",
        |fs, root| {
            let note = root.join("a.md");
            put(fs, &note, "four");
            let entries = block_on(fs.read_dir(root)).expect("read_dir");
            let loaded = block_on(fs.load(&note)).expect("load");
            let entry = entries.first().expect("an entry");
            (entries.len(), entry.size, entry.identity == loaded.identity)
        },
        &(1, 4, true),
    );
}

#[test]
fn list_files_lists_direct_files_sorted_without_dotfiles_or_temps() {
    on_both(
        "list-files",
        |fs, root| {
            for file in ["b.json", "a.txt", ".hidden", "sub/nested.json", "index.idx"] {
                put(fs, &root.join(file), "x");
            }
            // Last: a write of `index.idx` sweeps the orphan temps named after it.
            put(fs, &root.join("index.idx.inkra-1-2.tmp"), "t");
            let files = block_on(fs.list_files(root)).expect("list_files");
            let names: Vec<_> = files
                .iter()
                .map(|file| file.strip_prefix(root).expect("a child").to_owned())
                .collect();
            (names, kind_of(block_on(fs.list_files(&root.join("gone")))))
        },
        &(
            ["a.txt", "b.json", "index.idx"].map(Into::into).to_vec(),
            Some(ErrorKind::NotFound),
        ),
    );
}

#[test]
fn check_dir_accepts_a_folder_and_refuses_the_rest() {
    on_both(
        "check-dir",
        |fs, root| {
            put(fs, &root.join("a.md"), "");
            [root.to_owned(), root.join("a.md"), root.join("missing")]
                .map(|path| block_on(fs.check_dir(&path)).is_ok())
        },
        &[true, false, false],
    );
}
