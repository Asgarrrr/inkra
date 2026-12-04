//! A clean open note follows the disk (watcher spec, F7 and F8).

use std::path::PathBuf;
use std::sync::Arc;

use gpui::{AsyncApp, Context, Entity, WeakEntity, prelude::*};
use inkra_markdown::ParsedText;
use inkra_text::{Diff, Version};
use inkra_vault::{EntryId, Vault};

use super::session::PendingSave;
use super::{GoneChanged, NoteStore};

impl NoteStore {
    /// After a swap, one pass over the open notes: gone from disk, back, or changed (F7, F9).
    pub(super) fn check_open_notes(
        &mut self,
        vault: &Entity<Vault>,
        previous: &Vault,
        cx: &mut Context<Self>,
    ) {
        let live = vault.read(cx);
        let swaps = self.sessions.swapped(
            |id| {
                let before = previous.entry(id).map(|entry| entry.mtime);
                (live.entry(id).map(|entry| entry.mtime), before)
            },
            |id| self.renaming.resolve(id, previous),
        );
        for (id, _) in swaps.iter().filter(|(_, swap)| swap.flipped) {
            cx.emit(GoneChanged(*id));
        }
        for id in swaps
            .iter()
            .filter(|(_, swap)| swap.reload)
            .map(|(id, _)| *id)
        {
            // Behind every operation queued on the note, so it sees their stamp and `saved_version`.
            drop(
                self.queue(id, PendingSave::Keep, cx, async move |this, cx| {
                    Self::reload(id, this, cx).await.is_some()
                }),
            );
        }
    }

    /// A renamed note, which a swap during its `Fs::rename` skipped: gone at `last` if the vault lost it then.
    pub(super) fn check_renamed_note(
        &mut self,
        id: EntryId,
        last: PathBuf,
        cx: &mut Context<Self>,
    ) {
        let listed = self
            .vault
            .as_ref()
            .is_some_and(|vault| vault.read(cx).entry(id).is_some());
        if listed {
            return;
        }
        let swap = self
            .sessions
            .update(id, |life| life.swapped(None, None, || Some(last)));
        if swap.flipped {
            cx.emit(GoneChanged(id));
        }
    }

    /// Every foreground step looks the note up afresh and stops if it closed.
    async fn reload(id: EntryId, this: WeakEntity<Self>, cx: &mut AsyncApp) -> Option<()> {
        let (fs, writer, path, mtime) = this
            .update(cx, |this, cx| {
                let life = &this.sessions.get(id)?.life;
                let note = life.bound()?;
                if !life.is_open() || note.is_dirty(cx) {
                    return None;
                }
                let path = this.path_of(id, cx)?;
                let mtime = this.vault.as_ref()?.read(cx).entry(id)?.mtime;
                Some((Arc::clone(&this.fs), note.writer(), path, mtime))
            })
            .ok()??;

        let loaded = cx
            .background_spawn(async move {
                let expected = writer.expected().await;
                // Our own save, whose re-key the swap has not seen yet.
                if mtime == expected.mtime {
                    return None;
                }
                let loaded = fs
                    .load(&path)
                    .await
                    .inspect_err(|error| log::warn!("vault reload: {error}"))
                    .ok()?;
                (loaded.stamp != expected).then_some(loaded)
            })
            .await?;

        let (text, version) = this
            .update(cx, |this, cx| {
                let note = this.sessions.note(id)?;
                if note.is_dirty(cx) {
                    return None;
                }
                Some(note.snapshot(cx))
            })
            .ok()??;

        let stamp = loaded.stamp;
        let (diff, parsed) = cx
            .background_spawn(async move { diff_and_parse(version, &text, loaded.text) })
            .await;

        #[cfg(test)]
        if let Some(held) = this.update(cx, |this, _| this.held_reload.take()).ok()? {
            let _ = held.await;
        }

        let adopt = this
            .update(cx, |this, cx| {
                this.sessions
                    .note_mut(id)?
                    .did_reload(&diff, parsed, stamp, cx)
            })
            .ok()??;
        cx.background_spawn(adopt.run()).await;
        Some(())
    }

    /// The sender releases the next reload, parked between its diff and its apply.
    #[cfg(test)]
    pub(crate) fn hold_reload(&mut self) -> futures::channel::oneshot::Sender<()> {
        let (release, held) = futures::channel::oneshot::channel();
        self.held_reload = Some(held);
        release
    }
}

/// The diff from `text` at `version` to `loaded`, and `loaded`'s parse when the diff edits something.
pub(super) fn diff_and_parse(
    version: Version,
    text: &str,
    loaded: String,
) -> (Arc<Diff>, Option<ParsedText>) {
    let diff = Arc::new(inkra_text::diff(version, text, &loaded));
    let parsed = (!diff.hunks().is_empty()).then(|| ParsedText::new(loaded));
    (diff, parsed)
}
