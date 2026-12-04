//! `Vault::renamed`: our own rename, written into the vault before a walk reads it (quit-and-failures spec, Q7).

use std::path::Path;

use futures::executor::block_on;
use proptest::prelude::*;

use crate::mem_fs::MemFs;
use crate::vault::test_helpers::{assert_consistent, id_of, rel, scan};
use crate::vault::*;

const ROOT: &str = "/vault";

fn tree(files: &[&str]) -> (MemFs, Vault) {
    let fs = MemFs::new();
    fs.insert_dir(ROOT);
    for file in files {
        fs.insert_file(Path::new(ROOT).join(file), "");
    }
    let vault = scan(&fs);
    (fs, vault)
}

/// Every row as a walk reports it: what a rename must leave equal to a rescan.
fn listing(vault: &Vault) -> Vec<(EntryId, String, Kind, FileIdentity)> {
    vault
        .entries()
        .map(|e| {
            let path = e.path.as_path().to_string_lossy().into_owned();
            (e.id, path, e.kind, e.identity)
        })
        .collect()
}

/// `Fs::rename`, then the same rename through `Vault::renamed`; the vault before it, and the answer.
fn rename(fs: &MemFs, vault: &mut Vault, from: &str, to: &str) -> (Vault, bool) {
    let id = id_of(vault, from).expect("listed");
    block_on(fs.rename(&Path::new(ROOT).join(from), &Path::new(ROOT).join(to))).expect("rename");
    let before = vault.clone();
    let renamed = vault.renamed(id, &rel(from), &rel(to));
    assert_consistent(vault);
    (before, renamed)
}

/// What a walk of the renamed disk gives, applied onto the vault before the rename.
fn rescanned(fs: &MemFs, before: &Vault) -> Vault {
    let mut oracle = before.clone();
    block_on(oracle.rescan(fs)).expect("rescan");
    oracle
}

#[test]
fn a_rename_lists_the_entry_where_a_rescan_would() {
    let cases: [(&[&str], &str, &str); 6] = [
        (&["a.md", "b.md", "f/c.md"], "a.md", "z.md"),
        (&["a.md", "f/b.md", "f/c.md", "g/d.md"], "f/b.md", "f/0.md"),
        (&["p.png", "q.md"], "p.png", "p.md"),
        (&["p.md", "q.md"], "p.md", "p.png"),
        (
            &["a.md", "f/b.md", "f/g/c.md", "f/g/h/d.md", "k/e.md", "z.md"],
            "f",
            "y",
        ),
        (&["a.md", "f/b.md", "f/g/c.md", "k/e.md"], "f/g", "f/a"),
    ];
    for (files, from, to) in cases {
        let (fs, mut vault) = tree(files);
        let ids: Vec<EntryId> = vault.entries().map(|e| e.id).collect();

        let (before, renamed) = rename(&fs, &mut vault, from, to);

        assert!(renamed, "{from} -> {to}");
        let oracle = rescanned(&fs, &before);
        assert_eq!(listing(&vault), listing(&oracle), "{from} -> {to}");
        assert!(vault == oracle, "{from} -> {to}");
        for id in ids {
            assert_eq!(vault.entry(id), oracle.entry(id), "{from} -> {to}");
        }
    }
}

#[test]
fn a_renamed_file_takes_the_kind_of_its_new_name() {
    let (fs, mut vault) = tree(&["p.png"]);
    let p = id_of(&vault, "p.png").expect("p");

    rename(&fs, &mut vault, "p.png", "p.md");
    assert_eq!(vault.entry(p).map(|e| e.kind), Some(Kind::Note));

    rename(&fs, &mut vault, "p.md", "p.png");
    assert_eq!(vault.entry(p).map(|e| e.kind), Some(Kind::Asset));
}

#[test]
fn a_rename_the_vault_does_not_list_at_from_changes_nothing() {
    let (_fs, mut vault) = tree(&["a.md", "b.md"]);
    let a = id_of(&vault, "a.md").expect("a");
    let before = vault.clone();

    for (id, from, to) in [
        (a, "b.md", "z.md"),
        (a, "a.md", "a.md"),
        (EntryId(900), "a.md", "z.md"),
    ] {
        assert!(!vault.renamed(id, &rel(from), &rel(to)), "{from} -> {to}");
        assert!(vault == before, "{from} -> {to}");
    }
}

/// `Fs::rename` refuses an occupied destination: a row still listed there is stale. Its file may
/// have moved rather than gone, so its inode keeps its id for the next walk.
#[test]
fn a_stale_entry_at_the_destination_loses_its_path_not_its_identity() {
    let (fs, mut vault) = tree(&["a.md", "m.md", "z.md"]);
    let (a, y) = (
        id_of(&vault, "a.md").expect("a"),
        id_of(&vault, "z.md").expect("z"),
    );
    let stale = vault.entry(y).expect("z").identity;
    let departures = vault.departures().clone();
    fs.remove(Path::new("/vault/z.md"));

    let (before, renamed) = rename(&fs, &mut vault, "a.md", "z.md");

    assert!(renamed);
    assert_eq!(vault.entry(a).map(|e| e.path.clone()), Some(rel("z.md")));
    assert_eq!(vault.entry(y), None);
    assert_eq!(vault.id_for(stale), Some(y));
    assert!(*vault.departures() != departures, "an id left");
    assert_eq!(listing(&vault), listing(&rescanned(&fs, &before)));
}

#[test]
fn a_stale_folder_at_the_destination_loses_its_subtree_s_paths() {
    let (fs, mut vault) = tree(&["a.md", "z.md/b.md", "z.md/g/c.md", "zz.md"]);
    let a = id_of(&vault, "a.md").expect("a");
    let stale: Vec<(EntryId, FileIdentity)> = vault
        .entries()
        .filter(|e| e.path.starts_with(&rel("z.md")))
        .map(|e| (e.id, e.identity))
        .collect();
    assert_eq!(
        stale.len(),
        4,
        "the folder, its note, its folder and that one's note"
    );
    fs.remove(Path::new("/vault/z.md"));

    let (before, renamed) = rename(&fs, &mut vault, "a.md", "z.md");

    assert!(renamed);
    assert_eq!(vault.entry(a).map(|e| e.path.clone()), Some(rel("z.md")));
    for (id, identity) in stale {
        assert_eq!(vault.entry(id), None);
        assert_eq!(vault.id_for(identity), Some(id));
    }
    assert_eq!(listing(&vault), listing(&rescanned(&fs, &before)));
}

#[test]
fn a_stale_row_at_the_destination_leaves_every_later_row_findable_by_id() {
    let (fs, mut vault) = tree(&["a.md", "m.md", "z.md", "zz.md"]);
    let zz = id_of(&vault, "zz.md").expect("zz");
    fs.remove(Path::new("/vault/z.md"));

    rename(&fs, &mut vault, "a.md", "z.md");

    assert_eq!(vault.entry(zz).map(|e| e.path.clone()), Some(rel("zz.md")));
}

#[test]
fn a_folder_renamed_onto_a_stale_folder_takes_its_place() {
    // Files sort after folders: a query of the wrong kind probes them and misses `g`.
    let (fs, mut vault) = tree(&["a.md", "b.md", "c.md", "d.md", "e.md", "f/x.md", "g/y.md"]);
    let (f, g, y) = (
        id_of(&vault, "f").expect("f"),
        id_of(&vault, "g").expect("g"),
        id_of(&vault, "g/y.md").expect("y"),
    );
    fs.remove(Path::new("/vault/g"));

    let (before, renamed) = rename(&fs, &mut vault, "f", "g");

    assert!(renamed);
    assert_eq!(vault.entry(f).map(|e| e.path.clone()), Some(rel("g")));
    assert_eq!((vault.entry(g), vault.entry(y)), (None, None));
    assert_eq!(listing(&vault), listing(&rescanned(&fs, &before)));
}

/// Where a rename lands: a fresh name beside its row, or another row's path, gone from the disk.
#[derive(Clone, Debug)]
enum Dest {
    Fresh(String),
    Row(usize),
}

/// A tree of notes and folders, one of its rows, and where that row is renamed to.
fn tree_and_rename() -> impl Strategy<Value = (Vec<String>, usize, Dest)> {
    let path = prop::collection::vec(
        prop::sample::select(vec!["a", "b", "c.md", "d.md", "e.png"]),
        1..4,
    )
    .prop_map(|parts| {
        let (last, folders) = parts.split_last().expect("one part");
        let mut path: Vec<String> = folders.iter().map(|f| format!("{f}d")).collect();
        path.push((*last).to_owned());
        path.join("/")
    });
    let dest = prop_oneof![
        prop::sample::select(vec!["n.md", "n.png", "n", "0", "zz.md"])
            .prop_map(|fresh| Dest::Fresh(fresh.to_owned())),
        any::<prop::sample::Index>().prop_map(|at| Dest::Row(at.index(usize::MAX))),
    ];
    (
        prop::collection::btree_set(path, 1..12),
        any::<prop::sample::Index>(),
        dest,
    )
        .prop_map(|(files, pick, dest)| (files.into_iter().collect(), pick.index(usize::MAX), dest))
}

proptest! {
    /// A rename leaves the vault as a rescan of the renamed disk would. A destination the vault
    /// still lists was removed outside first: `Fs::rename` refuses an occupied one.
    #[test]
    fn a_rename_equals_a_rescan_of_the_renamed_disk((files, pick, dest) in tree_and_rename()) {
        let fs = MemFs::new();
        fs.insert_dir(ROOT);
        for file in &files {
            fs.insert_file(Path::new(ROOT).join(file), "");
        }
        let mut vault = scan(&fs);
        let rows: Vec<(EntryId, RelPath)> = vault.entries().map(|e| (e.id, e.path.clone())).collect();
        let (id, from) = rows[pick % rows.len()].clone();
        let to = match dest {
            Dest::Fresh(name) => rel(&from.as_path().with_file_name(&name).to_string_lossy()),
            Dest::Row(at) => rows[at % rows.len()].1.clone(),
        };
        prop_assume!(!from.starts_with(&to) && !to.starts_with(&from));
        let displaced = vault.entries().any(|e| e.path == to);
        if displaced {
            fs.remove(&Path::new(ROOT).join(to.as_path()));
        }
        prop_assume!(block_on(fs.rename(&Path::new(ROOT).join(from.as_path()), &Path::new(ROOT).join(to.as_path()))).is_ok());
        let before = vault.clone();

        prop_assert!(vault.renamed(id, &from, &to));

        assert_consistent(&vault);
        let oracle = rescanned(&fs, &before);
        prop_assert_eq!(listing(&vault), listing(&oracle));
        // A displaced row keeps its inode for the next walk, where a rescan forgets it: rows compare.
        prop_assert!(displaced || vault == oracle);
    }
}
