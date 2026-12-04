//! The scan worker's rules: serial scans, coalesced requests, re-keys replayed at the swap, our own
//! rename dropping a walk based before it (open-first spec, O2).

use futures::channel::oneshot;

use crate::RelPath;
use crate::fs::{FileIdentity, Result, Stamp, VaultError};
use crate::vault::{EntryId, Vault};
use crate::watch::Pending;

mod claims;
mod run;

pub use claims::Claims;
pub use run::{Listed, Scan, Scanned};

/// One scan at a time; `Default` is idle.
#[derive(Default)]
pub struct Scans {
    /// Between a scan's start and its full swap.
    running: Option<Session>,
}

#[derive(Default)]
struct Session {
    /// Answered once the running scan swaps in.
    answers: Vec<oneshot::Sender<()>>,
    /// The scan after this one, which starts once this one has swapped.
    next: Next,
    base: Base,
}

/// Whether the running scan's base still lists the live vault's paths.
enum Base {
    /// Re-keys since the base was taken, replayed at the swap (O2).
    Current(Vec<Rekey>),
    /// Our rename changed the live vault's paths after the base was taken: the walk's result is
    /// dropped at the swap, and a re-key applies to the live vault at once.
    Stale,
}

impl Default for Base {
    fn default() -> Self {
        Self::Current(Vec::new())
    }
}

/// What a scan reads and who waits for it: only a request waits, and a request reads everything.
enum Next {
    /// A watch's batches, merged (watcher spec, F4).
    Batch(Pending),
    /// `rescan()` requests, answered once the scan swaps in.
    Rescan(Vec<oneshot::Sender<()>>),
}

impl Default for Next {
    fn default() -> Self {
        Self::Batch(Pending::default())
    }
}

/// A save's re-key, recorded during a scan.
struct Rekey {
    id: EntryId,
    identity: FileIdentity,
    stamp: Stamp,
    /// The live vault already mapped `identity` to `id`: the save kept the inode (watcher spec, F5).
    in_place: bool,
}

/// What a swap did to the live vault.
pub struct Swapped {
    /// The live vault changed: the caller notifies its observers.
    pub notify: bool,
    /// The state the change replaced, for the open-note check; `None` when nothing was replaced (a
    /// stale base's walk was dropped, or a rename found nothing to move); the walk's error if it failed.
    pub replaced: Result<Option<Vault>>,
}

impl Scans {
    /// A rescan request: resolves once a scan that started after this call has swapped in, and
    /// is dropped if that scan's walk fails. The scan to run, if none was running.
    pub fn request(&mut self, live: &Vault) -> (oneshot::Receiver<()>, Option<Scan>) {
        let (answer, wait) = oneshot::channel();
        let scan = match &mut self.running {
            Some(Session {
                next: Next::Rescan(waiting),
                ..
            }) => {
                waiting.push(answer);
                None
            }
            Some(session) => {
                session.next = Next::Rescan(vec![answer]);
                None
            }
            None => Some(self.begin(Next::Rescan(vec![answer]), live)),
        };
        (wait, scan)
    }

    /// A watch's batch: read now, or merged into what the scan after the running one reads.
    pub fn batch(&mut self, batch: Pending, live: &Vault) -> Option<Scan> {
        if batch.is_empty() {
            return None;
        }
        match &mut self.running {
            Some(Session {
                next: Next::Batch(pending),
                ..
            }) => pending.merge(batch),
            // A request reads everything already.
            Some(_) => {}
            None => return Some(self.begin(Next::Batch(batch), live)),
        }
        None
    }

    /// After every save: recorded while a scan whose base is current runs, else applied to `live`
    /// now. Whether `live` changed.
    pub fn reidentify(
        &mut self,
        live: &mut Vault,
        id: EntryId,
        identity: FileIdentity,
        stamp: Stamp,
    ) -> bool {
        let Some(Session {
            base: Base::Current(rekeys),
            ..
        }) = &mut self.running
        else {
            return live.reidentify(id, identity, stamp);
        };
        rekeys.push(Rekey {
            id,
            identity,
            stamp,
            in_place: live.id_for(identity) == Some(id),
        });
        false
    }

    /// Our own rename, in the foreground update after `Fs::rename` returned `Ok`: applied to
    /// `live`, after the saves a running scan recorded, in the order they happened; that scan's
    /// base goes stale. Answered as a swap, so the caller runs the same open-note check:
    /// `replaced` is the state before the rename, `Ok(None)` when it moved nothing.
    pub fn renamed(
        &mut self,
        live: &mut Vault,
        id: EntryId,
        from: &RelPath,
        to: &RelPath,
    ) -> Swapped {
        // Built on a clone that replaces `live` only if the rename moved: else the re-keys stay recorded.
        let mut next = live.clone();
        if let Some(Session {
            base: Base::Current(rekeys),
            ..
        }) = &self.running
        {
            apply_rekeys(&mut next, rekeys);
        }
        if !next.renamed(id, from, to) {
            return DROPPED;
        }
        if let Some(session) = &mut self.running {
            session.base = Base::Stale;
        }
        Swapped {
            notify: true,
            replaced: Ok(Some(std::mem::replace(live, next))),
        }
    }

    /// Swaps the root pass in and returns the full pass, based on the result, in the same call.
    pub fn swap_root(
        &mut self,
        live: &mut Vault,
        listed: Listed,
        claims: &Claims,
    ) -> (Swapped, Scan) {
        // Taken, so the full pass's base is current again (scan-session spec, invariant 6).
        let base = self
            .running
            .as_mut()
            .map(|session| std::mem::take(&mut session.base))
            .unwrap_or_default();
        let (swapped, seed) = match (base, listed.result) {
            (Base::Stale, _) => (DROPPED, None),
            (Base::Current(rekeys), Ok((next, listing))) => {
                (replace(live, next, true, rekeys, claims), Some(listing))
            }
            (Base::Current(rekeys), Err(error)) => (fail(live, &rekeys, error), None),
        };
        // Taken in the call that swaps: no re-key falls between the root pass and the full pass's base.
        (swapped, Scan::full(live.clone(), listed.read, seed))
    }

    /// Swaps a full pass in, ends its scan, and returns the next one.
    pub fn swap(
        &mut self,
        live: &mut Vault,
        scanned: Scanned,
        claims: &Claims,
    ) -> (Swapped, Option<Scan>) {
        let Session {
            answers,
            next,
            base,
        } = self.running.take().unwrap_or_default();
        let rekeys = match base {
            Base::Current(rekeys) => rekeys,
            // A scan that starts after this one's waiters asked answers them, as `request` promises.
            Base::Stale => {
                let mut waiting = match next {
                    Next::Rescan(waiting) => waiting,
                    Next::Batch(_) => Vec::new(),
                };
                waiting.extend(answers);
                return (DROPPED, Some(self.begin(Next::Rescan(waiting), live)));
            }
        };
        let (swapped, incomplete) = match scanned.result {
            Ok(walked) => (
                replace(live, walked.vault, walked.changed, rekeys, claims),
                walked.incomplete,
            ),
            Err(error) => {
                let mut swapped = fail(live, &rekeys, error);
                // O8: the index builds on what is known, so quick open never waits forever.
                swapped.notify |= !live.is_scanned();
                live.mark_scanned();
                (swapped, false)
            }
        };
        if matches!(swapped.replaced, Ok(Some(_))) {
            for answer in answers {
                let _ = answer.send(());
            }
        }
        let next = match next {
            Next::Batch(_) if incomplete => Next::Batch(Pending::Everything),
            Next::Batch(pending) if pending.is_empty() => return (swapped, None),
            next => next,
        };
        (swapped, Some(self.begin(next, live)))
    }

    fn begin(&mut self, next: Next, live: &Vault) -> Scan {
        let (answers, read) = match next {
            Next::Batch(read) => (Vec::new(), read),
            Next::Rescan(waiting) => (waiting, Pending::Everything),
        };
        self.running = Some(Session {
            answers,
            ..Session::default()
        });
        // Taken in the call that starts recording: every re-key from here on is replayed.
        Scan::new(live.clone(), read)
    }
}

/// Reclaim, replay, replace: reclaiming first lets a replayed save to a gone note find its id (watcher spec, F9).
fn replace(
    live: &mut Vault,
    mut next: Vault,
    changed: bool,
    rekeys: Vec<Rekey>,
    claims: &Claims,
) -> Swapped {
    let mut notify = claims.reclaim(&mut next, live) || changed;
    for rekey in rekeys {
        notify |= next.replay_reidentify(rekey.id, rekey.identity, rekey.stamp, rekey.in_place);
    }
    Swapped {
        notify,
        replaced: Ok(Some(std::mem::replace(live, next))),
    }
}

/// Nothing replaced the live vault: a walk based before our rename, or a rename that moved nothing.
const DROPPED: Swapped = Swapped {
    notify: false,
    replaced: Ok(None),
};

/// The walk failed: its re-keys apply to the live vault, which its base, dropped with the walk, no longer shares.
fn fail(live: &mut Vault, rekeys: &[Rekey], error: VaultError) -> Swapped {
    Swapped {
        notify: apply_rekeys(live, rekeys),
        replaced: Err(error),
    }
}

/// Recorded re-keys, applied to the live vault in record order; whether an id moved.
fn apply_rekeys(live: &mut Vault, rekeys: &[Rekey]) -> bool {
    let mut notify = false;
    for rekey in rekeys {
        notify |= live.reidentify(rekey.id, rekey.identity, rekey.stamp);
    }
    notify
}

#[cfg(test)]
mod test_helpers;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod swap_tests;

#[cfg(test)]
mod history_tests;

#[cfg(test)]
mod rename_history_tests;

#[cfg(test)]
mod rename_tests;
