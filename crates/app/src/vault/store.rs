use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use gpui::{App, Context, Entity, Subscription, Task, prelude::*};
use inkra_markdown::ParsedText;
use inkra_text::Buffer;
use inkra_vault::{EntryId, Fs, Pending, Scans, Stamp, Vault, VaultError};

use super::renaming::Renaming;
use super::session::{Lifecycle, Location, OpenNote, PendingSave, Sessions};
use super::{Cause, Failed, Failure, Op};
use crate::decorations;
use crate::editor::parses;

/// A file's path and what reading it returned.
pub(crate) type BytesRead = (PathBuf, inkra_vault::Result<Vec<u8>>);

/// Periodic, not an idle debounce — a debounce never fires during one long session.
pub(crate) const AUTOSAVE_DELAY: Duration = Duration::from_secs(2);

pub(crate) struct NoteStore {
    pub(super) fs: Arc<dyn Fs>,
    pub(super) vault: Option<Entity<Vault>>,
    pub(super) sessions: Sessions,
    pub(super) current: Option<EntryId>,
    /// `Buffer::version` can't order writes: undo lowers it.
    next_write: u64,
    pub(super) scans: Scans,
    pub(super) renaming: Renaming,
    /// Held by our rename, trash and create from their path read on: each reads the paths the one before left (quit-and-failures spec, Q7).
    pub(super) tree_mutations: Arc<futures::lock::Mutex<()>>,
    _watch: Option<Task<()>>,
    /// Why there is no watch; the shell takes it once, for the opening notice.
    unwatched: Option<VaultError>,
    /// Parks the next reload between its diff and its apply (watcher spec, test 11b).
    #[cfg(test)]
    pub(super) held_reload: Option<futures::channel::oneshot::Receiver<()>>,
    /// Dropping this cancels the quit flush.
    _quit: Subscription,
}

impl NoteStore {
    /// A vault's store, or the empty launch's with `None`.
    pub(crate) fn new(
        fs: Arc<dyn Fs>,
        vault: Option<Entity<Vault>>,
        cx: &mut Context<Self>,
    ) -> Self {
        // Before the initial scan, so no change falls between its reads and the watch (watcher spec, F2).
        let root = vault
            .as_ref()
            .map(|vault| vault.read(cx).root().to_path_buf());
        let (watch, unwatched) = match root.map(|root| Self::watch(&*fs, &root, cx)) {
            Some(Ok(task)) => (Some(task), None),
            Some(Err(error)) => {
                log::warn!("vault watch: {error}");
                (None, Some(error))
            }
            None => (None, None),
        };
        let mut store = Self {
            fs,
            vault,
            sessions: Sessions::default(),
            current: None,
            next_write: 0,
            scans: Scans::default(),
            renaming: Renaming::default(),
            tree_mutations: Arc::default(),
            _watch: watch,
            unwatched,
            #[cfg(test)]
            held_reload: None,
            // Each failed write logged itself (`Failure::report`): a Dock quit has no window to ask in.
            _quit: cx.on_app_quit(|store, cx| {
                let flush = store.close(cx);
                async move {
                    flush.await;
                }
            }),
        };
        if store
            .vault
            .as_ref()
            .is_some_and(|vault| !vault.read(cx).is_scanned())
        {
            store.rescan_changed(Pending::Everything, cx);
        }
        store
    }

    /// One file opened by path, outside any vault; it is `current`.
    pub(crate) fn detached(
        fs: Arc<dyn Fs>,
        buffer: Entity<Buffer>,
        path: PathBuf,
        stamp: Stamp,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut store = Self::new(fs, None, cx);
        store.track(
            EntryId::DETACHED,
            buffer,
            Location::Detached(path),
            stamp,
            cx,
        );
        store.current = Some(EntryId::DETACHED);
        store
    }

    pub(super) fn next_seq(&mut self) -> u64 {
        self.next_write += 1;
        self.next_write
    }

    pub(crate) fn fs(&self) -> Arc<dyn Fs> {
        Arc::clone(&self.fs)
    }

    pub(crate) fn take_unwatched(&mut self) -> Option<VaultError> {
        self.unwatched.take()
    }

    pub(crate) fn vault(&self) -> Option<&Entity<Vault>> {
        self.vault.as_ref()
    }

    /// `None` for a note being trashed, as `open_note`: no view binds it.
    pub(crate) fn buffer_for(&self, id: EntryId) -> Option<&Entity<Buffer>> {
        openable(&self.sessions.get(id)?.life)
    }

    /// The notes bound to a buffer, once each however many panes show them.
    pub(crate) fn open_notes(&self) -> HashSet<EntryId> {
        self.sessions.live_ids()
    }

    pub(crate) fn current(&self) -> Option<EntryId> {
        self.current
    }

    /// A tab's title: the vault name, a gone note's last name, or a detached file's name.
    pub(crate) fn title(&self, id: EntryId, cx: &App) -> Option<String> {
        if let Some(entry) = self
            .vault
            .as_ref()
            .and_then(|vault| vault.read(cx).entry(id))
        {
            return Some(entry.display_name());
        }
        let name = match self.sessions.get(id)?.life.location()? {
            Location::Gone(path) => path.file_stem(),
            Location::Detached(path) => path.file_name(),
            Location::Vault => None,
        };
        name.map(|name| name.to_string_lossy().into_owned())
    }

    /// A failed operation on `id`, titled from the id it was queued for; building it logs it.
    pub(super) fn failure(&self, id: EntryId, op: Op, cause: Cause, cx: &App) -> Failure {
        Failure::report(op, self.title(id, cx), cause)
    }

    /// The one way an operation on a note reports its failure to the shell.
    pub(super) fn fail(&self, id: EntryId, op: Op, cause: Cause, cx: &mut Context<Self>) {
        let failure = self.failure(id, op, cause, cx);
        cx.emit(Failed { id, failure });
    }

    /// Whether `id` has a session: a note open, gone or detached, which leaves only on `NoteClosed`.
    pub(crate) fn holds(&self, id: EntryId) -> bool {
        self.sessions.get(id).is_some()
    }

    pub(crate) fn is_gone(&self, id: EntryId) -> bool {
        self.sessions
            .get(id)
            .is_some_and(|session| session.life.is_gone())
    }

    pub(crate) fn is_dirty(&self, id: EntryId, cx: &App) -> bool {
        self.sessions.note(id).is_some_and(|note| note.is_dirty(cx))
    }

    pub(crate) fn save_failed(&self, id: EntryId) -> bool {
        self.sessions.note(id).is_some_and(OpenNote::has_failed)
    }

    /// Does not set `current`: it resolves on the load's schedule, not screen order.
    pub(crate) fn open_note(
        &mut self,
        id: EntryId,
        cx: &mut Context<Self>,
    ) -> Task<Option<Entity<Buffer>>> {
        if let Some(life) = self.bound(id) {
            return Task::ready(openable(life).cloned());
        }

        let fs = Arc::clone(&self.fs);
        let openers = decorations::openers(cx);

        // On the chain: during the note's own `Fs::rename` no path is safe, so the load waits for it.
        self.queue(id, PendingSave::Keep, cx, async move |this, cx| {
            // An open queued behind another finds the note bound: only an open binds a vault note.
            let found = this
                .update(cx, |this, cx| match this.bound(id) {
                    Some(life) => Err(openable(life).cloned()),
                    None => Ok(this.path_of(id, cx)),
                })
                .ok()?;
            let path = match found {
                Ok(path) => path?,
                Err(bound) => return bound,
            };
            let (parsed, stamp, opened) = match cx
                .background_spawn(async move {
                    let loaded = fs.load(&path).await?;
                    let parsed = ParsedText::new(loaded.text);
                    let opened = decorations::run_openers(&parsed, &openers);
                    Ok::<_, VaultError>((parsed, loaded.stamp, opened))
                })
                .await
            {
                Ok(landed) => landed,
                Err(error) => {
                    let _ = this.update(cx, |this, cx| {
                        this.fail(id, Op::Open, Cause::Fs(error), cx);
                    });
                    return None;
                }
            };
            this.update(cx, |this, cx| {
                let buffer = parses::buffer(parsed, cx);
                decorations::seed(&buffer, opened, cx);
                this.track(id, buffer, Location::Vault, stamp, cx);
                cx.notify();
                // A trash issued during the load holds the buffer and answers no opener.
                this.bound(id).and_then(openable).cloned()
            })
            .ok()
            .flatten()
        })
    }

    /// `id`'s bytes at its path when the read runs, behind every operation on its chain; `None`
    /// when no path is safe.
    pub(crate) fn read_bytes(
        &mut self,
        id: EntryId,
        max_len: u64,
        cx: &mut Context<Self>,
    ) -> Task<Option<BytesRead>> {
        let fs = Arc::clone(&self.fs);
        self.queue(id, PendingSave::Keep, cx, async move |this, cx| {
            let path = this.update(cx, |this, cx| this.path_of(id, cx)).ok()??;
            let read = cx
                .background_spawn({
                    let path = path.clone();
                    async move { fs.read_bytes(&path, max_len).await }
                })
                .await;
            Some((path, read))
        })
    }

    /// Schedules a save of the note being left before switching, so `⌘S`
    /// keeps writing to the right target.
    pub(crate) fn set_current(&mut self, id: EntryId, cx: &mut Context<Self>) {
        if self.sessions.note(id).is_none() {
            return;
        }
        if let Some(leaving) = self.current.filter(|leaving| *leaving != id) {
            self.schedule_save(leaving, Duration::ZERO, cx);
        }
        self.current = Some(id);
        cx.notify();
    }

    /// An empty tab shows no note: the note left saves now, as `set_current` does.
    pub(crate) fn clear_current(&mut self, cx: &mut Context<Self>) {
        if let Some(left) = self.current.take() {
            self.schedule_save(left, Duration::ZERO, cx);
        }
        cx.notify();
    }

    /// The note's lifecycle once it binds a buffer: an open answers from it, without a load.
    fn bound(&self, id: EntryId) -> Option<&Lifecycle<OpenNote>> {
        let life = &self.sessions.get(id)?.life;
        life.bound().map(|_| life)
    }

    /// Must not lease the buffer it observes — a second lease of one entity panics.
    fn track(
        &mut self,
        id: EntryId,
        buffer: Entity<Buffer>,
        location: Location,
        stamp: Stamp,
        cx: &mut Context<Self>,
    ) {
        let observer = cx.observe(&buffer, move |this, _buffer, cx| {
            // A clean notify (a reload) would hold the note's chain for the delay and write nothing.
            if this.is_dirty(id, cx) {
                this.schedule_save(id, AUTOSAVE_DELAY, cx);
            }
        });
        let note = OpenNote::new(buffer, stamp, observer);
        self.sessions.update(id, |life| life.open(location, note));
    }
}

/// A trashing note still binds its buffer; no opener lands on it.
fn openable(life: &Lifecycle<OpenNote>) -> Option<&Entity<Buffer>> {
    match life {
        Lifecycle::Open(_, note) => Some(note.buffer()),
        Lifecycle::Closed | Lifecycle::Trashing(_) => None,
    }
}
