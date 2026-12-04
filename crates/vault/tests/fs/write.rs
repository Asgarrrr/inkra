//! Writing through `Fs`: what `save`, `create_parents`, `create`, `replace_bytes`,
//! `remove_file` and `rename` leave behind, the same on both backends.

use std::io::ErrorKind;
use std::time::Duration;

use futures::executor::block_on;
use inkra_vault::{Kind, Mtime, New, Stamp};

use crate::{absent, kind_of, listed, listed_identity, on_both, outcome, put, read};

/// `(name, kind)` pairs as `listed` reports them.
fn entries<const N: usize>(entries: [(&str, Kind); N]) -> Vec<(String, Kind)> {
    entries.map(|(name, kind)| (name.to_owned(), kind)).to_vec()
}

#[test]
fn a_save_gives_a_new_identity_and_reports_it() {
    on_both(
        "save-identity",
        |fs, root| {
            let note = root.join("note.md");
            block_on(fs.save(&note, "before", absent())).expect("save");
            let before = block_on(fs.load(&note)).expect("load");
            let saved = block_on(fs.save(&note, "after", before.stamp)).expect("save");
            let after = block_on(fs.load(&note)).expect("load");
            (
                saved.identity != before.identity,
                saved.identity == after.identity,
                read(fs, &note),
            )
        },
        &(true, true, Some("after".to_owned())),
    );
}

#[test]
fn a_stale_stamp_preserves_the_bytes_beside_the_note_as_md() {
    on_both(
        "stale-stamp",
        |fs, root| {
            let note = root.join("note.md");
            let ours = block_on(fs.save(&note, "before", absent())).expect("save");
            // Another writer, which saw the same file.
            block_on(fs.save(&note, "someone else's much longer text", ours.stamp)).expect("save");
            let saved = block_on(fs.save(&note, "ours", ours.stamp)).expect("save");
            let preserved = saved.preserved.expect("a conflict file");
            (
                read(fs, &preserved),
                read(fs, &note),
                preserved
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .map(str::to_owned),
            )
        },
        &(
            Some("someone else's much longer text".to_owned()),
            Some("ours".to_owned()),
            Some("md".to_owned()),
        ),
    );
}

#[test]
fn a_stamp_off_in_either_direction_preserves() {
    on_both(
        "stamp-off",
        |fs, root| {
            [("past.md", false), ("future.md", true)].map(|(name, later)| {
                let note = root.join(name);
                let actual = block_on(fs.save(&note, "theirs", absent()))
                    .expect("save")
                    .stamp;
                let minute = Duration::from_mins(1);
                let mtime = if later {
                    actual.mtime.0 + minute
                } else {
                    actual.mtime.0 - minute
                };
                let off = Stamp {
                    mtime: Mtime(mtime),
                    size: actual.size,
                };
                let saved = block_on(fs.save(&note, "ours", off)).expect("save");
                saved.preserved.and_then(|preserved| read(fs, &preserved))
            })
        },
        &[Some("theirs".to_owned()), Some("theirs".to_owned())],
    );
}

#[test]
fn the_stamp_a_save_returns_is_accepted_by_the_next() {
    on_both(
        "stamp-chain",
        |fs, root| {
            let note = root.join("note.md");
            let stamp = block_on(fs.save(&note, "before", absent()))
                .expect("save")
                .stamp;
            let first = block_on(fs.save(&note, "one", stamp)).expect("save");
            let second = block_on(fs.save(&note, "two", first.stamp)).expect("save");
            (
                first.preserved.is_none() && second.preserved.is_none(),
                read(fs, &note),
                listed(fs, root),
            )
        },
        &(
            true,
            Some("two".to_owned()),
            entries([("note.md", Kind::Note)]),
        ),
    );
}

#[test]
fn a_save_of_a_missing_note_recreates_it_and_preserves_nothing() {
    on_both(
        "save-missing",
        |fs, root| {
            let note = root.join("note.md");
            let stamp = block_on(fs.save(&note, "before", absent()))
                .expect("save")
                .stamp;
            block_on(fs.remove_file(&note)).expect("remove");
            let saved = block_on(fs.save(&note, "ours", stamp)).expect("save");
            (saved.preserved, read(fs, &note))
        },
        &(None, Some("ours".to_owned())),
    );
}

/// A present note whose folder left must not recreate it; a gone note's write creates it first (watcher spec, F9).
#[test]
fn a_save_under_missing_folders_fails_until_create_parents() {
    on_both(
        "missing-folders",
        |fs, root| {
            let (folder, note) = (root.join("f/g"), root.join("f/g/note.md"));
            let refused = kind_of(block_on(fs.save(&note, "ours", absent())));
            let after_refusal = listed(fs, root);
            let parents = [
                outcome(block_on(fs.create_parents(&note))),
                outcome(block_on(fs.create_parents(&note))),
            ];
            let chain = [listed(fs, root), listed(fs, &root.join("f"))];
            let saved = block_on(fs.save(&note, "ours", absent())).expect("save");
            (
                refused,
                after_refusal,
                parents,
                chain,
                saved.preserved,
                read(fs, &note),
                listed(fs, &folder),
            )
        },
        &(
            Some(ErrorKind::NotFound),
            Vec::new(),
            [Ok(()), Ok(())],
            [entries([("f", Kind::Dir)]), entries([("g", Kind::Dir)])],
            None,
            Some("ours".to_owned()),
            entries([("note.md", Kind::Note)]),
        ),
    );
}

/// Neither a create nor a rename makes the folder it lands in.
#[test]
fn create_and_rename_into_a_missing_folder_make_nothing() {
    on_both(
        "missing-parent",
        |fs, root| {
            put(fs, &root.join("a.md"), "alpha");
            put(fs, &root.join("projects/plan.md"), "p");
            let gone = root.join("gone");
            let kinds = [
                kind_of(block_on(fs.create(&gone.join("x"), New::Note))),
                kind_of(block_on(fs.create(&gone.join("x"), New::Dir))),
                kind_of(block_on(fs.rename(&root.join("a.md"), &gone.join("a.md")))),
                kind_of(block_on(
                    fs.rename(&root.join("projects"), &gone.join("projects")),
                )),
            ];
            (
                kinds,
                listed(fs, root),
                read(fs, &root.join("a.md")),
                read(fs, &root.join("projects/plan.md")),
            )
        },
        &(
            [Some(ErrorKind::NotFound); 4],
            entries([("a.md", Kind::Note), ("projects", Kind::Dir)]),
            Some("alpha".to_owned()),
            Some("p".to_owned()),
        ),
    );
}

#[test]
fn create_makes_an_empty_note_or_folder_and_refuses_a_taken_name() {
    on_both(
        "create",
        |fs, root| {
            let new = root.join("new.md");
            let identity = block_on(fs.create(&new, New::Note)).expect("create");
            let again = kind_of(block_on(fs.create(&new, New::Note)));
            put(fs, &root.join("a.md"), "alpha");
            let taken = kind_of(block_on(fs.create(&root.join("a.md"), New::Note)));
            block_on(fs.create(&root.join("projects"), New::Dir)).expect("create a folder");
            (
                read(fs, &new),
                listed_identity(fs, &new) == Some(identity),
                [again, taken],
                read(fs, &root.join("a.md")),
                listed(fs, root),
            )
        },
        &(
            Some(String::new()),
            true,
            [Some(ErrorKind::AlreadyExists); 2],
            Some("alpha".to_owned()),
            entries([
                ("a.md", Kind::Note),
                ("new.md", Kind::Note),
                ("projects", Kind::Dir),
            ]),
        ),
    );
}

#[test]
fn replace_bytes_creates_missing_folders_and_overwrites_any_bytes() {
    on_both(
        "replace-bytes",
        |fs, root| {
            let (sessions, file) = (root.join("sessions"), root.join("sessions/a.json"));
            let writes = [
                outcome(block_on(fs.replace_bytes(&file, b"one"))),
                outcome(block_on(fs.replace_bytes(&file, b"two"))),
            ];
            let index = root.join("index/a.idx");
            put(fs, &index, [0xff, 0x00, 0xfe]);
            (
                writes,
                read(fs, &file),
                listed(fs, &sessions),
                block_on(fs.read_bytes(&index, 64)).ok(),
                block_on(fs.list_files(&root.join("index"))).ok() == Some(vec![index.clone()]),
            )
        },
        &(
            [Ok(()), Ok(())],
            Some("two".to_owned()),
            entries([("a.json", Kind::Asset)]),
            Some(vec![0xff, 0x00, 0xfe]),
            true,
        ),
    );
}

/// `RealFs` renames a temp over the file, so a cache's identity never survives its rewrite.
#[test]
fn replace_bytes_gives_the_file_a_new_identity() {
    on_both(
        "replace-identity",
        |fs, root| {
            let file = root.join("a.json");
            put(fs, &file, "one");
            let before = listed_identity(fs, &file);
            put(fs, &file, "two");
            let after = listed_identity(fs, &file);
            (before.is_some() && after.is_some(), before != after)
        },
        &(true, true),
    );
}

#[test]
fn remove_file_removes_a_file_and_a_missing_one_is_ok() {
    on_both(
        "remove-file",
        |fs, root| {
            let file = root.join("index.idx");
            put(fs, &file, "index");
            let removed = outcome(block_on(fs.remove_file(&file)));
            let listing = listed(fs, root);
            (removed, listing, outcome(block_on(fs.remove_file(&file))))
        },
        &(Ok(()), Vec::new(), Ok(())),
    );
}

#[test]
fn a_rename_carries_the_identity_and_the_bytes() {
    on_both(
        "rename-identity",
        |fs, root| {
            let (from, to) = (root.join("before.md"), root.join("after.md"));
            put(fs, &from, "text");
            let before = block_on(fs.load(&from)).expect("load").identity;
            block_on(fs.rename(&from, &to)).expect("rename");
            let after = block_on(fs.load(&to)).expect("load");
            (listed(fs, root), after.text, after.identity == before)
        },
        &(entries([("after.md", Kind::Note)]), "text".to_owned(), true),
    );
}

#[test]
fn a_rename_refuses_to_destroy_a_different_file() {
    on_both(
        "rename-collision",
        |fs, root| {
            let (from, to) = (root.join("a.md"), root.join("b.md"));
            put(fs, &from, "mine");
            put(fs, &to, "theirs");
            let refused = block_on(fs.rename(&from, &to)).is_err();
            (refused, read(fs, &from), read(fs, &to))
        },
        &(true, Some("mine".to_owned()), Some("theirs".to_owned())),
    );
}

#[test]
fn a_folder_rename_moves_its_subtree_with_its_identity() {
    on_both(
        "rename-folder",
        |fs, root| {
            let (from, to) = (root.join("projects"), root.join("archive"));
            put(fs, &from.join("plan.md"), "p");
            put(fs, &from.join("deep/x.md"), "x");
            let before = listed_identity(fs, &from);
            block_on(fs.rename(&from, &to)).expect("rename the folder");
            (
                listed(fs, root),
                listed(fs, &to),
                read(fs, &to.join("plan.md")),
                read(fs, &to.join("deep/x.md")),
                read(fs, &from.join("plan.md")),
                listed_identity(fs, &to) == before,
            )
        },
        &(
            entries([("archive", Kind::Dir)]),
            entries([("deep", Kind::Dir), ("plan.md", Kind::Note)]),
            Some("p".to_owned()),
            Some("x".to_owned()),
            None,
            true,
        ),
    );
}

#[test]
fn a_folder_renamed_into_itself_moves_nothing() {
    on_both(
        "rename-into-itself",
        |fs, root| {
            let (folder, note) = (root.join("projects"), root.join("projects/plan.md"));
            put(fs, &note, "p");
            let folder_identity = listed_identity(fs, &folder);
            let note_identity = block_on(fs.load(&note)).expect("load").identity;
            let refused = kind_of(block_on(fs.rename(&folder, &folder.join("inner"))));
            let kept = block_on(fs.load(&note)).expect("load");
            (
                refused,
                listed(fs, root),
                listed_identity(fs, &folder) == folder_identity,
                (kept.text, kept.identity == note_identity),
                block_on(fs.check_dir(&folder.join("inner"))).is_err(),
            )
        },
        &(
            Some(ErrorKind::InvalidInput),
            entries([("projects", Kind::Dir)]),
            true,
            ("p".to_owned(), true),
            true,
        ),
    );
}
