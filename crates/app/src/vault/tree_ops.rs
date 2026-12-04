use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::Arc;

use gpui::{App, Context, Task, prelude::*};
use inkra_vault::{EntryId, Fs, Kind, Loaded, New, RelPath, Stamp, VaultError};

use super::session::{Lifecycle, PendingSave, Writer};
use super::store::AUTOSAVE_DELAY;
use super::{Cause, NoteClosed, NoteStore, Op};

/// What a create did. `Refused` made nothing on disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Created {
    Listed(EntryId),
    /// The file exists; the vault does not list it yet.
    Unlisted,
    Refused,
}

impl NoteStore {
    /// Ordered on the note's chain: a write landing after the delete would
    /// recreate the file. A gone note closes, trashing only a file its own write put back (watcher spec, F9).
    pub(crate) fn trash(&mut self, id: EntryId, cx: &mut Context<Self>) -> Task<bool> {
        let has_entry = self
            .vault
            .as_ref()
            .is_some_and(|vault| vault.read(cx).entry(id).is_some());
        let Some(pending) = self.sessions.update(id, |life| life.begin_trash(has_entry)) else {
            return Task::ready(false);
        };

        let fs = Arc::clone(&self.fs);
        let tree_mutations = Arc::clone(&self.tree_mutations);
        self.queue(id, pending, cx, async move |this, cx| {
            let tree = tree_mutations.lock().await;
            // Resolved here, not at issue time: a delete queued behind a
            // rename must use the path after the move.
            let Ok(target) = this.update(cx, |this, cx| this.trash_target(id, cx)) else {
                return false;
            };
            let removed = match target {
                Ok(Some(target)) => cx
                    .background_spawn(async move { target.trash(&*fs).await })
                    .await
                    .map_err(Cause::Fs),
                Ok(None) => Ok(()),
                Err(cause) => Err(cause),
            };
            drop(tree);

            this.update(cx, |this, cx| {
                if let Err(cause) = removed {
                    this.sessions.update(id, Lifecycle::trash_failed);
                    // An open dirty note has a save pending, whatever refused the trash: `Drop` cancelled a gone note's.
                    if this.is_dirty(id, cx) {
                        this.schedule_save(id, AUTOSAVE_DELAY, cx);
                    }
                    this.fail(id, Op::Trash, cause, cx);
                    return false;
                }
                // Closed only once the file is actually gone: an
                // optimistic close on a failed delete strands the buffer.
                drop(this.sessions.update(id, Lifecycle::trash_done));
                if this.current == Some(id) {
                    this.current = None;
                }
                cx.emit(NoteClosed(id));
                drop(this.rescan(cx));
                cx.notify();
                true
            })
            .unwrap_or(false)
        })
    }

    /// `None` while the note's `Fs::rename` runs: no path is safe; callers skip.
    pub(crate) fn path_of(&self, id: EntryId, cx: &App) -> Option<PathBuf> {
        self.renaming.resolve(id, self.vault.as_ref()?.read(cx))
    }

    /// The note's path under the vault root; the session file's name for it.
    pub(crate) fn vault_path(&self, id: EntryId, cx: &App) -> Option<PathBuf> {
        let entry = self.vault.as_ref()?.read(cx).entry(id)?;
        Some(entry.path.as_path().to_path_buf())
    }

    /// `Ok(None)`: nothing on disk is the note's. With no entry, only the file at a gone note's last path
    /// may be: a trashing note claims nothing at a swap, so the vault may never see what the note's own save wrote.
    /// A vault file moves only under a clean note: under a dirty one, the Trash would get older text.
    fn trash_target(&self, id: EntryId, cx: &App) -> Result<Option<TrashTarget>, Cause> {
        if let Some(path) = self.path_of(id, cx) {
            if self.is_dirty(id, cx) {
                return Err(Cause::Unsaved);
            }
            return Ok(Some(TrashTarget::Entry(path)));
        }
        let last = self
            .sessions
            .get(id)
            .and_then(|session| session.life.last_write());
        Ok(last.map(|(path, note)| TrashTarget::LastWrite(path.clone(), note.writer())))
    }

    /// The id comes from `Fs::create`'s identity, never the path — a
    /// concurrent walk could resolve the path to a different file.
    pub(crate) fn create(
        &mut self,
        parent: Option<EntryId>,
        new: New,
        name: &str,
        cx: &mut Context<Self>,
    ) -> Task<inkra_vault::Result<Created>> {
        if inkra_vault::check_name(name).is_some() {
            return Task::ready(Ok(Created::Refused));
        }
        let file_name = Kind::from(new).file_name(name);
        let fs = Arc::clone(&self.fs);
        let tree_mutations = Arc::clone(&self.tree_mutations);

        cx.spawn(async move |this, cx| {
            let tree = tree_mutations.lock().await;
            // Resolved under the lock: a folder's rename may be moving the parent.
            let Ok(Some(path)) = this.update(cx, |this, cx| {
                let vault = this.vault.as_ref()?.read(cx);
                let root = match parent {
                    None => vault.root().to_path_buf(),
                    Some(parent) if vault.entry(parent)?.kind == Kind::Dir => {
                        this.path_of(parent, cx)?
                    }
                    Some(_) => return None,
                };
                Some(root.join(&file_name))
            }) else {
                return Ok(Created::Refused);
            };
            let made = cx
                .background_spawn(async move { fs.create(&path, new).await })
                .await;
            drop(tree);
            let made = made?;

            let Ok(applied) = this.update(cx, Self::rescan) else {
                return Ok(Created::Unlisted);
            };
            if applied.await.is_err() {
                return Ok(Created::Unlisted);
            }

            Ok(this
                .update(cx, |this, cx| {
                    let id = this.vault.as_ref()?.read(cx).id_for(made);
                    cx.notify();
                    id
                })
                .ok()
                .flatten()
                .map_or(Created::Unlisted, Created::Listed))
        })
    }

    /// `true` once the file moved; the vault lists the new path from then on (quit-and-failures spec, Q7).
    pub(crate) fn rename(&mut self, id: EntryId, name: &str, cx: &mut Context<Self>) -> Task<bool> {
        if inkra_vault::check_name(name).is_some() {
            return Task::ready(false);
        }
        if self.vault.is_none() {
            return Task::ready(false);
        }
        let name = name.to_owned();
        let fs = Arc::clone(&self.fs);
        let tree_mutations = Arc::clone(&self.tree_mutations);
        self.queue(id, PendingSave::Write, cx, async move |this, cx| {
            let _tree = tree_mutations.lock().await;
            // Resolved here, not at issue time: an operation queued behind
            // a rename must act on the moved name.
            let Ok(Some((from, to, source, target))) = this.update(cx, |this, cx| {
                let vault = this.vault.as_ref()?.read(cx);
                let entry = vault.entry(id)?;
                let from = entry.path.clone();
                let to = RelPath::new(&from.as_path().with_file_name(entry.kind.file_name(&name)))?;
                let (source, target) = (
                    vault.root().join(from.as_path()),
                    vault.root().join(to.as_path()),
                );
                this.renaming
                    .begin(id)
                    .then_some((from, to, source, target))
            }) else {
                return false;
            };

            let moved = cx
                .background_spawn({
                    let (source, target) = (source.clone(), target.clone());
                    async move { fs.rename(&source, &target).await }
                })
                .await;

            this.update(cx, |this, cx| {
                this.renaming.end();
                let (moved, last) = match moved {
                    Ok(()) => {
                        this.renamed(id, &from, &to, cx);
                        drop(this.rescan(cx));
                        (true, target)
                    }
                    Err(error) => {
                        this.fail(id, Op::Rename, Cause::Fs(error), cx);
                        (false, source)
                    }
                };
                this.check_renamed_note(id, last, cx);
                moved
            })
            .unwrap_or(false)
        })
    }
}

enum TrashTarget {
    Entry(PathBuf),
    /// Trashed only if the file there has the stamp its `Writer` expects: the note's last write or load.
    /// No write lands between that read and the trash: saves run on the note's chain, the quit flush skips a trashing note.
    LastWrite(PathBuf, Arc<Writer>),
}

impl TrashTarget {
    async fn trash(self, fs: &dyn Fs) -> inkra_vault::Result<()> {
        match self {
            Self::Entry(path) => fs.trash(&path).await,
            Self::LastWrite(path, writer) => {
                let expected = writer.expected().await;
                // A load, not a stat seam: trashing a gone note is rare and a note is small.
                match Owner::of(fs.load(&path).await, expected) {
                    Owner::Ours => fs.trash(&path).await,
                    Owner::Theirs => Ok(()),
                    Owner::Unknown(error) => Err(error),
                }
            }
        }
    }
}

/// Whether the file at a gone note's last path is the note's last write (watcher spec, F9).
enum Owner {
    Ours,
    /// Nothing there, or a file the note never wrote: the note closes and the file stays.
    Theirs,
    /// The trash fails, and the note and the file both stay.
    Unknown(VaultError),
}

impl Owner {
    /// The note writes only UTF-8, and its last write has the stamp its `Writer` expects.
    fn of(loaded: inkra_vault::Result<Loaded>, expected: Stamp) -> Self {
        match loaded {
            Ok(loaded) if loaded.stamp == expected => Self::Ours,
            Ok(_) | Err(VaultError::NotUtf8 { .. }) => Self::Theirs,
            Err(error) if error.io_kind() == Some(ErrorKind::NotFound) => Self::Theirs,
            Err(error) => Self::Unknown(error),
        }
    }
}
