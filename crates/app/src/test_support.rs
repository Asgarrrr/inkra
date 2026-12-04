use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use futures::executor::block_on;
use gpui::{Entity, Subscription, TestAppContext, prelude::*};
use inkra_index::{Group, NoteIndex, NoteMatch, NoteQuery};
use inkra_markdown::ParsedText;
use inkra_text::{Buffer, ByteOffset};
use inkra_vault::mem_fs::MemFs;
use inkra_vault::{EntryId, Fs, Serial, Vault};

use crate::editor::parses;
use crate::index::IndexSync;
use crate::vault::{AUTOSAVE_DELAY, ConflictPreserved, Failed, NoteStore, Op};

/// A byte offset, for a test's literal positions.
pub(crate) fn at(offset: usize) -> ByteOffset {
    ByteOffset::new(offset)
}

/// A vault of empty notes, `files` relative to `/vault`.
pub(crate) fn vault(files: &[&str]) -> Arc<MemFs> {
    let fs = Arc::new(MemFs::new());
    for file in files {
        fs.insert_file(format!("/vault/{file}"), "");
    }
    fs
}

pub(crate) fn scan_notes(cx: &mut TestAppContext, fs: Arc<dyn Fs>) -> Entity<NoteStore> {
    let scanned = futures::executor::block_on(Vault::scan(&*fs, Path::new("/vault")))
        .expect("scan the test vault");
    let vault = cx.update(|cx| cx.new(|_| scanned));
    cx.update(|cx| cx.new(|cx| NoteStore::new(fs, Some(vault), cx)))
}

/// A store over a vault nothing has read yet: it scans the root, then the rest, as a launch does.
pub(crate) fn unscanned_notes(cx: &mut TestAppContext, fs: Arc<dyn Fs>) -> Entity<NoteStore> {
    cx.update(|cx| {
        let vault = cx.new(|_| Vault::new(Path::new("/vault")));
        cx.new(|cx| NoteStore::new(fs, Some(vault), cx))
    })
}

/// One file opened by path, outside any vault; `path` must already be in `fs`.
pub(crate) fn detached_store(
    cx: &mut TestAppContext,
    fs: Arc<dyn Fs>,
    path: &str,
) -> (Entity<Buffer>, Entity<NoteStore>) {
    // Loaded, not fabricated: a fabricated stamp would mismatch on the first write and mint a conflict file.
    let loaded = block_on(fs.load(Path::new(path))).expect("the caller inserts the file first");
    let parsed = ParsedText::new(loaded.text);
    let buffer = cx.update(|cx| parses::buffer(parsed, cx));
    let notes = cx.update(|cx| {
        let buffer = buffer.clone();
        cx.new(|cx| NoteStore::detached(fs, buffer, PathBuf::from(path), loaded.stamp, cx))
    });
    (buffer, notes)
}

pub(crate) fn vault_of(notes: &Entity<NoteStore>, cx: &mut TestAppContext) -> Entity<Vault> {
    notes.read_with(cx, |notes, _| notes.vault().cloned().expect("a vault"))
}

pub(crate) fn index_sync(notes: &Entity<NoteStore>, cx: &mut TestAppContext) -> Entity<IndexSync> {
    let vault = vault_of(notes, cx);
    cx.update(|cx| cx.new(|cx| IndexSync::new(notes, vault, None, cx)))
}

/// As `index_sync`, reading the index cache at `cache` beside the scan.
pub(crate) fn cached_index_sync(
    notes: &Entity<NoteStore>,
    cache: &Path,
    cx: &mut TestAppContext,
) -> Entity<IndexSync> {
    let vault = vault_of(notes, cx);
    let cache = cache.to_path_buf();
    cx.update(|cx| cx.new(|cx| IndexSync::new(notes, vault, Some(cache), cx)))
}

/// By name, never by index: the comparator decides the order.
pub(crate) fn entry_id(notes: &Entity<NoteStore>, cx: &mut TestAppContext, name: &str) -> EntryId {
    notes.update(cx, |notes, cx| {
        notes
            .vault()
            .expect("a vault")
            .read(cx)
            .entries()
            .find(|entry| entry.display_name() == name)
            .map(|entry| entry.id)
            .expect("the entry is in the vault")
    })
}

pub(crate) fn two_notes(
    cx: &mut TestAppContext,
    fs: &Arc<MemFs>,
) -> (Entity<NoteStore>, EntryId, EntryId) {
    fs.insert_file("/vault/a.md", "alpha");
    fs.insert_file("/vault/b.md", "beta");
    let notes = scan_notes(cx, Arc::clone(fs) as Arc<dyn Fs>);
    let a = entry_id(&notes, cx, "a");
    let b = entry_id(&notes, cx, "b");
    (notes, a, b)
}

/// Opens the note and makes it current.
pub(crate) async fn opened(
    notes: &Entity<NoteStore>,
    cx: &mut TestAppContext,
    id: EntryId,
) -> Entity<Buffer> {
    let buffer = notes
        .update(cx, |notes, cx| notes.open_note(id, cx))
        .await
        .expect("the note opens");
    notes.update(cx, |notes, cx| notes.set_current(id, cx));
    buffer
}

/// The paths of every `ConflictPreserved` the store emits.
pub(crate) fn conflicts(
    notes: &Entity<NoteStore>,
    cx: &mut TestAppContext,
) -> (Rc<RefCell<Vec<PathBuf>>>, Subscription) {
    let preserved = Rc::new(RefCell::new(Vec::new()));
    let subscription = cx.update(|cx| {
        let preserved = Rc::clone(&preserved);
        cx.subscribe(notes, move |_, event: &ConflictPreserved, _| {
            preserved.borrow_mut().push(event.path.clone());
        })
    });
    (preserved, subscription)
}

/// The note and the operation of each failure, in order.
pub(crate) type Failures = Rc<RefCell<Vec<(EntryId, Op)>>>;

/// Every `Failed` the store emits.
pub(crate) fn failures(
    notes: &Entity<NoteStore>,
    cx: &mut TestAppContext,
) -> (Failures, Subscription) {
    let failed = Rc::new(RefCell::new(Vec::new()));
    let subscription = cx.update(|cx| {
        let failed = Rc::clone(&failed);
        cx.subscribe(notes, move |_, event: &Failed, _| {
            failed.borrow_mut().push((event.id, event.failure.op()));
        })
    });
    (failed, subscription)
}

/// Inserts `text` at the start; only the notify fires the autosave observer.
pub(crate) fn edit(buffer: &Entity<Buffer>, cx: &mut TestAppContext, text: &str) {
    buffer.update(cx, |buffer, cx| {
        buffer.transact_at(Instant::now(), |buffer| {
            buffer.insert(ByteOffset::new(0), text);
        });
        cx.notify();
    });
}

/// Lets the autosave timer fire and every write it starts land.
pub(crate) fn autosave(cx: &mut TestAppContext) {
    cx.executor().advance_clock(AUTOSAVE_DELAY);
    cx.run_until_parked();
}

/// The ids quick open lists for `query`.
pub(crate) fn named(
    links: &Entity<IndexSync>,
    cx: &mut TestAppContext,
    query: &str,
) -> Vec<EntryId> {
    links.read_with(cx, |links, _| {
        let index = links.index();
        let query = NoteQuery::new(query, None, &[]);
        quick_open(index, &query, 10)
            .into_iter()
            .filter(|found| found.group == Group::Name)
            .map(|found| found.id)
            .collect()
    })
}

/// Quick open's matches for `query`, best first.
pub(crate) fn quick_open(index: &NoteIndex, query: &NoteQuery, limit: usize) -> Vec<NoteMatch> {
    let snapshot = index.snapshot();
    block_on(snapshot.find_notes(query, limit, &Serial, &AtomicBool::new(false)))
        .expect("not cancelled")
}
