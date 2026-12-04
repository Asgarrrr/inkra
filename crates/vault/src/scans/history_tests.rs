//! A scan session against the serial history of its saves and renames (open-first spec, O2).

use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use futures::executor::block_on;
use proptest::prelude::*;

use super::test_helpers::{ROOT, vault, walked};
use super::*;
use crate::fs::{DirEntry, Mtime};
use crate::mem_fs::MemFs;
use crate::vault::Entry;
use crate::vault::test_helpers::{assert_consistent, id_of, scan};
use crate::{Fs, RelPath, Serial};

const NOTES: [&str; 3] = ["a.md", "f/b.md", "c.md"];

/// When a save lands, relative to the one scan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum When {
    BeforeTheScan,
    BeforeItsWalk,
    AfterItsWalk,
}

fn when() -> impl Strategy<Value = When> {
    prop_oneof![
        Just(When::BeforeTheScan),
        Just(When::BeforeItsWalk),
        Just(When::AfterItsWalk),
    ]
}

/// `in_place`: saved as `RealFs` saves a hard-linked note, keeping the inode; else the inode moves.
fn write(fs: &MemFs, scans: &mut Scans, live: &mut Vault, id: EntryId, note: &str, in_place: bool) {
    let path = Path::new(ROOT).join(note);
    let (identity, stamp) = if in_place {
        fs.insert_file(&path, "written");
        let loaded = block_on(fs.load(&path)).expect("load");
        (loaded.identity, loaded.stamp)
    } else {
        let stamp = block_on(fs.load(&path)).expect("load").stamp;
        let saved = block_on(fs.save(&path, "saved", stamp)).expect("save");
        (saved.identity, saved.stamp)
    };
    let _ = scans.reidentify(live, id, identity, stamp);
}

proptest! {
    /// Whenever each save lands, the swap leaves every note under its id, at its path, with the
    /// mtime on disk, as if each save had re-keyed the vault in turn.
    #[test]
    fn a_session_leaves_each_saved_note_under_its_id(
        in_place in any::<[bool; 3]>(),
        saves in prop::collection::vec((0..NOTES.len(), when()), 0..10),
    ) {
        let fs = vault(&NOTES);
        let mut live = scan(&fs);
        let ids: Vec<EntryId> = NOTES.iter().map(|note| id_of(&live, note).expect("scanned")).collect();
        let mut scans = Scans::default();
        let land = |at: When, scans: &mut Scans, live: &mut Vault| {
            for &(note, _) in saves.iter().filter(|(_, when)| *when == at) {
                write(&fs, scans, live, ids[note], NOTES[note], in_place[note]);
            }
        };

        land(When::BeforeTheScan, &mut scans, &mut live);
        let (_, running) = scans.request(&live);
        let running = running.expect("an idle worker starts the scan");
        land(When::BeforeItsWalk, &mut scans, &mut live);
        let scanned = walked(running, &fs);
        land(When::AfterItsWalk, &mut scans, &mut live);
        let (swapped, next) = scans.swap(&mut live, scanned, &Claims::default());

        prop_assert!(swapped.replaced.is_ok());
        prop_assert!(next.is_none());
        for (note, id) in NOTES.iter().zip(&ids) {
            let disk = block_on(fs.load(&Path::new(ROOT).join(note))).expect("load");
            prop_assert_eq!(live.id_for(disk.identity), Some(*id));
            let entry = live.entry(*id).expect("kept");
            prop_assert_eq!(entry.path.as_path(), Path::new(note));
            prop_assert_eq!(entry.mtime, disk.stamp.mtime);
        }
        assert_consistent(&live);
    }
}

/// The session's notes, two of them inside nested folders.
const FILES: [&str; 5] = ["a.md", "f/b.md", "c.md", "f/h/d.md", "g/e.md"];
/// The notes, then the folders: the entries our renames and saves act on, by index.
const TRACKED: [&str; 8] = [
    "a.md", "f/b.md", "c.md", "f/h/d.md", "g/e.md", "f", "f/h", "g",
];
/// Typed names: fresh ones, and ones the vault lists, folders' included.
const NAMES: [&str; 9] = ["x", "y", "a", "c", "b", "g", "f", "h", "e"];

#[derive(Debug, Clone)]
enum Step {
    /// Our rename's `Fs::rename`; its `Scans::renamed` is a later step. A folder and a note in it
    /// are both tracked, so renames nest either way.
    RenameOnDisk {
        entry: usize,
        name: usize,
    },
    /// The update of the rename on disk.
    RenameInVault,
    Save {
        note: usize,
        in_place: bool,
    },
    MoveOutside {
        note: usize,
    },
    /// A tracked folder, with its subtree.
    MoveDirOutside {
        dir: usize,
    },
    /// Of a listed file.
    DeleteOutside(prop::sample::Index),
    /// Of a listed folder, with its subtree.
    DeleteDirOutside(prop::sample::Index),
    /// At a listed name whose file is gone: a new inode.
    CreateOutside(prop::sample::Index),
    Request,
    /// A watcher batch: everything, or one listed folder.
    Batch(Option<prop::sample::Index>),
    Walk,
    Swap,
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        3 => (0..TRACKED.len(), 0..NAMES.len())
            .prop_map(|(entry, name)| Step::RenameOnDisk { entry, name }),
        3 => Just(Step::RenameInVault),
        2 => (0..FILES.len(), any::<bool>()).prop_map(|(note, in_place)| Step::Save { note, in_place }),
        1 => (0..FILES.len()).prop_map(|note| Step::MoveOutside { note }),
        1 => (FILES.len()..TRACKED.len()).prop_map(|dir| Step::MoveDirOutside { dir }),
        1 => any::<prop::sample::Index>().prop_map(Step::DeleteOutside),
        1 => any::<prop::sample::Index>().prop_map(Step::DeleteDirOutside),
        1 => any::<prop::sample::Index>().prop_map(Step::CreateOutside),
        1 => Just(Step::Request),
        1 => any::<Option<prop::sample::Index>>().prop_map(Step::Batch),
        2 => Just(Step::Walk),
        2 => Just(Step::Swap),
    ]
}

/// One scan session's world: the disk, the live vault, and what the model knows of each tracked entry.
struct World {
    fs: MemFs,
    live: Vault,
    scans: Scans,
    ids: Vec<EntryId>,
    /// Each tracked entry's inode, as our last save left it; `None` once deleted outside.
    files: Vec<Option<FileIdentity>>,
    /// The step at which an outside step last removed or moved each note's file.
    exposed: Vec<Option<usize>>,
    /// Our rename on disk whose update has not run: one at a time, as the store's rename turn runs them.
    renaming: Option<(EntryId, RelPath, RelPath)>,
    /// The scan to walk, and whether it reads the whole vault.
    running: Option<(Scan, bool)>,
    walked: Option<(Scanned, usize, bool)>,
    /// When the last whole walk that swapped in read the disk.
    read: usize,
}

impl World {
    fn new() -> Self {
        let fs = vault(&FILES);
        let live = scan(&fs);
        let ids: Vec<EntryId> = TRACKED
            .iter()
            .map(|path| id_of(&live, path).expect("scanned"))
            .collect();
        let files = ids
            .iter()
            .map(|id| live.entry(*id).map(|entry| entry.identity))
            .collect();
        Self {
            fs,
            live,
            scans: Scans::default(),
            ids,
            files,
            exposed: vec![None; TRACKED.len()],
            renaming: None,
            running: None,
            walked: None,
            read: 0,
        }
    }

    fn absolute(path: &RelPath) -> PathBuf {
        Path::new(ROOT).join(path.as_path())
    }

    /// Where the vault lists `id`, unless its rename runs: the note's chain orders its own operations.
    fn ours(&self, id: EntryId) -> Option<RelPath> {
        let busy = self
            .renaming
            .as_ref()
            .is_some_and(|(other, ..)| *other == id);
        (!busy).then(|| Some(self.live.entry(id)?.path.clone()))?
    }

    fn disk(&self) -> Vec<DirEntry> {
        block_on(Vault::walk(
            &self.fs,
            Path::new(ROOT),
            &RelPath::root(),
            &Serial,
        ))
        .expect("walk")
        .found
    }

    fn listed(&self, dirs: bool) -> Vec<RelPath> {
        self.live
            .entries()
            .filter(|entry| entry.kind.is_file() != dirs)
            .map(|entry| entry.path.clone())
            .collect()
    }

    /// Every file and folder at or under `at` on disk.
    fn under(&self, at: &Path) -> Vec<(PathBuf, FileIdentity)> {
        self.disk()
            .into_iter()
            .filter(|entry| entry.path.starts_with(at))
            .map(|entry| (entry.path, entry.identity))
            .collect()
    }

    /// An outside step took the file at `path`: the note it is, by our saves, by the live vault or
    /// by the walk waiting to swap, is in the window "Data safety" accepts.
    fn expose(&mut self, now: usize, identity: FileIdentity, path: &Path) {
        let walked = self
            .walked
            .as_ref()
            .and_then(|(scanned, _, _)| scanned.result.as_ref().ok())
            .map(|walked| &walked.vault);
        for note in 0..FILES.len() {
            let id = self.ids[note];
            let named = |vault: &Vault| {
                vault.entry(id).is_some_and(|entry| {
                    entry.identity == identity || Self::absolute(&entry.path) == path
                })
            };
            if self.files[note] == Some(identity) || named(&self.live) || walked.is_some_and(named)
            {
                self.exposed[note] = Some(now);
            }
        }
    }

    fn renamed(&mut self) {
        let Some((id, from, to)) = self.renaming.take() else {
            return;
        };
        let _ = self.scans.renamed(&mut self.live, id, &from, &to);
        assert_consistent(&self.live);
    }

    fn swap(&mut self) -> Option<bool> {
        let (scanned, read, full) = self.walked.take()?;
        let (swapped, next) = self.scans.swap(&mut self.live, scanned, &Claims::default());
        assert_consistent(&self.live);
        let landed = matches!(swapped.replaced, Ok(Some(_)));
        if landed && full {
            self.read = read;
        }
        self.running = next.map(|scan| (scan, false));
        Some(landed)
    }

    fn walk(&mut self, now: usize) {
        if let Some((scan, full)) = self.running.take() {
            self.walked = Some((walked(scan, &self.fs), now, full));
        }
    }

    /// Our save of `note` at the path the vault lists, in place when asked and a file is there;
    /// fails the case if it made a file outside the window "Data safety" accepts.
    fn save(&mut self, note: usize, in_place: bool) -> std::result::Result<(), TestCaseError> {
        let id = self.ids[note];
        let Some(path) = self.ours(id) else {
            return Ok(());
        };
        let at = Self::absolute(&path);
        let found = block_on(self.fs.load(&at)).ok();
        let (identity, stamp) = if let (Some(_), true) = (&found, in_place) {
            self.fs.insert_file(&at, "written");
            let loaded = block_on(self.fs.load(&at)).expect("load");
            (loaded.identity, loaded.stamp)
        } else {
            let absent = Stamp {
                mtime: Mtime(SystemTime::UNIX_EPOCH),
                size: 0,
            };
            let expected = found.as_ref().map_or(absent, |loaded| loaded.stamp);
            let Ok(saved) = block_on(self.fs.save(&at, "saved", expected)) else {
                return Ok(());
            };
            (saved.identity, saved.stamp)
        };
        prop_assert!(
            found.is_some() || self.exposed[note].is_some_and(|out| out > self.read),
            "a save of ours created {}",
            at.display()
        );
        // F9's recorded limit (watcher spec): a note saved at its last path writes into the file
        // another note's rename put there, and that inode answers to the writer from then on.
        if let Some(loaded) = &found {
            for other in (0..TRACKED.len()).filter(|other| *other != note) {
                if self.files[other] == Some(loaded.identity) {
                    self.files[other] = None;
                }
            }
        }
        let _ = self.scans.reidentify(&mut self.live, id, identity, stamp);
        // A save inside the window "Data safety" accepts may give up the note's id, as on `main`.
        let window = self.exposed[note].is_some_and(|out| out > self.read);
        self.files[note] = (!window).then_some(identity);
        Ok(())
    }

    /// A tracked folder moved outside, with its subtree.
    fn move_dir_outside(&mut self, now: usize, dir: usize) {
        let Some(folder) = self.files[dir] else {
            return;
        };
        let Some(found) = self
            .disk()
            .into_iter()
            .find(|entry| entry.identity == folder)
        else {
            return;
        };
        for (path, identity) in self.under(&found.path) {
            self.expose(now, identity, &path);
        }
        let moved = found.path.with_file_name(format!("w{now}"));
        block_on(self.fs.rename(&found.path, &moved)).expect("a fresh name");
    }

    /// A listed folder deleted outside, with its subtree.
    fn delete_dir_outside(&mut self, now: usize, pick: prop::sample::Index) {
        let listed = self.listed(true);
        if listed.is_empty() {
            return;
        }
        let at = Self::absolute(&listed[pick.index(listed.len())]);
        let gone = self.under(&at);
        for (path, identity) in &gone {
            self.expose(now, *identity, path);
            for file in &mut self.files {
                if *file == Some(*identity) {
                    *file = None;
                }
            }
        }
        if !gone.is_empty() {
            self.fs.remove(&at);
        }
    }

    /// A watcher batch: everything, or one listed folder.
    fn batch(&mut self, pick: Option<prop::sample::Index>) {
        let pending = match pick {
            None => Pending::Everything,
            Some(pick) => {
                let folders = self.listed(true);
                if folders.is_empty() {
                    return;
                }
                Pending::Folders(BTreeSet::from([folders[pick.index(folders.len())].clone()]))
            }
        };
        if let Some(scan) = self.scans.batch(pending, &self.live) {
            self.running = Some((scan, pick.is_none()));
        }
    }

    fn apply(&mut self, now: usize, step: &Step) -> std::result::Result<(), TestCaseError> {
        match step {
            Step::RenameOnDisk { entry, name } => {
                let id = self.ids[*entry];
                let (None, Some(from)) = (&self.renaming, self.ours(id)) else {
                    return Ok(());
                };
                let kind = self.live.entry(id).expect("listed").kind;
                let parent = from.as_path().parent().unwrap_or(Path::new(""));
                let to =
                    RelPath::new(&parent.join(kind.file_name(NAMES[*name]))).expect("relative");
                if block_on(self.fs.rename(&Self::absolute(&from), &Self::absolute(&to))).is_ok() {
                    self.renaming = Some((id, from, to));
                }
            }
            Step::RenameInVault => self.renamed(),
            Step::Save { note, in_place } => self.save(*note, *in_place)?,
            Step::MoveOutside { note } => {
                let Some(file) = self.files[*note] else {
                    return Ok(());
                };
                let Some(found) = self.disk().into_iter().find(|entry| entry.identity == file)
                else {
                    return Ok(());
                };
                let moved = found.path.with_file_name(format!("w{now}.md"));
                block_on(self.fs.rename(&found.path, &moved)).expect("a fresh name");
                self.expose(now, found.identity, &found.path);
            }
            Step::MoveDirOutside { dir } => self.move_dir_outside(now, *dir),
            Step::DeleteOutside(pick) => {
                let listed = self.listed(false);
                if listed.is_empty() {
                    return Ok(());
                }
                let at = Self::absolute(&listed[pick.index(listed.len())]);
                let Ok(loaded) = block_on(self.fs.load(&at)) else {
                    return Ok(());
                };
                self.expose(now, loaded.identity, &at);
                for file in &mut self.files {
                    if *file == Some(loaded.identity) {
                        *file = None;
                    }
                }
                self.fs.remove(&at);
            }
            Step::DeleteDirOutside(pick) => self.delete_dir_outside(now, *pick),
            Step::CreateOutside(pick) => {
                let listed = self.listed(false);
                if listed.is_empty() {
                    return Ok(());
                }
                let at = Self::absolute(&listed[pick.index(listed.len())]);
                let folder = at.parent().expect("inside the root");
                if block_on(self.fs.load(&at)).is_err()
                    && block_on(self.fs.read_dir(folder)).is_ok()
                {
                    self.fs.insert_file(&at, "theirs");
                }
            }
            Step::Request => {
                let (_, scan) = self.scans.request(&self.live);
                if let Some(scan) = scan {
                    self.running = Some((scan, true));
                }
            }
            Step::Batch(pick) => self.batch(*pick),
            Step::Walk => self.walk(now),
            Step::Swap => {
                let _ = self.swap();
            }
        }
        Ok(())
    }
}

proptest! {
    /// Our renames, split as the chain splits them, our saves, outside moves, deletes and creates,
    /// watcher batches and the scan's own steps, in any order: no save of ours makes a file outside
    /// the window an outside change opens, and the settled vault lists every file where it is.
    #[test]
    fn a_session_leaves_each_note_where_its_file_is(steps in prop::collection::vec(step(), 0..24)) {
        let mut world = World::new();
        for (now, step) in steps.iter().enumerate() {
            world.apply(now + 1, step)?;
        }

        world.renamed();
        let end = steps.len() + 1;
        loop {
            if world.walked.is_some() {
                world.swap();
            } else if world.running.is_some() {
                world.walk(end);
            } else {
                break;
            }
        }
        world.apply(end, &Step::Request)?;
        world.walk(end);
        prop_assert_eq!(world.swap(), Some(true));

        let disk = world.disk();
        for (id, file) in world.ids.iter().zip(&world.files) {
            let Some(found) = file.and_then(|file| disk.iter().find(|entry| entry.identity == file)) else {
                continue;
            };
            let listed = world.live.entry(*id).map(|entry| World::absolute(&entry.path));
            prop_assert_eq!(listed, Some(found.path.clone()));
        }
        let rows = |entries: &mut dyn Iterator<Item = &Entry>| -> HashSet<(PathBuf, String, FileIdentity)> {
            entries.map(|e| (e.path.as_path().to_path_buf(), format!("{:?}", e.kind), e.identity)).collect()
        };
        let fresh = scan(&world.fs);
        prop_assert_eq!(rows(&mut world.live.entries()), rows(&mut fresh.entries()));
    }
}
