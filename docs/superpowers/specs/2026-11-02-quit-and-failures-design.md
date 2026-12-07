# Quit and failures: close is quit, the chained flush, visible failures

Status: **S1, S2, S3, S4 and S5 built 2026-11-02.** Later slices append their sections here.

## Why

Two quits lose text today.

- **The close button.** gpui's default `QuitMode` on macOS is `Explicit`
  (`gpui/src/app.rs:526-535`): a closed window leaves the app running with no
  window. The window owns `AppShell`, and the shell owns the `NoteStore`. So a
  close drops the store, its `on_app_quit` subscription and every pending
  autosave. Nothing writes the last two seconds of typing.
- **`⌘Q` behind a rename.** `NoteStore::flush_all` writes off the note's
  chain. A write behind a pending rename resolves the old path, so it
  recreates `a.md` beside the renamed `z.md`.

## What Zed does

- `zed/src/zed.rs:494-502`: the window's should-close handler calls
  `MultiWorkspace::close_window` and answers `false`. The close is
  asynchronous: it asks about unsaved items, then calls `remove_window`.
- The app stays alive with no window (`QuitMode::Explicit`). Quitting is a
  separate action.

## Deviations from Zed

1. **Close is quit.** Zed keeps the app alive without windows. Inkra has one
   window, and a closed window drops the `NoteStore` together with its
   `on_app_quit` subscription and its pending autosaves. A windowless Inkra
   holds nothing the user can reach, so the close button quits the app, after
   the same writes as `⌘Q`.
2. **A failed autosave retries.** Zed retries no save: `Pane::autosave_item`
   (`workspace/src/pane.rs:2551-2575`) saves once and returns the error. In
   Zed a save is explicit and autosave is opt-in. Every Inkra save is
   implicit, so a failure nobody retries is a data-loss path (Q8).

## Architecture

### Q1. Close is quit: one quit path

`shell/quit.rs` holds the one quit path. `⌘Q`, the palette's Quit and the
close button all reach `AppShell::quit`:

- `⌘Q` and the palette dispatch `Quit`. The root div's `on_action` listener
  takes it, wherever focus is in the window.
- The close button calls the window's should-close handler, which
  `AppShell::new` installs (`quit_on_close`). The handler calls `quit` and
  answers `false` while the shell lives: the quit ends the app, so the window
  never closes by itself first. As in Zed, a dropped shell answers `true`.

`quit` does four things:

1. It sets `AppShell.leaving` to `Leave::Quit`. A second quit while one is under way does
   nothing, so a second `⌘Q` or close starts no second flush.
2. It writes the session through the one writer, `write_session`.
3. It starts `NoteStore::flush` (Q2).
4. It waits for both, bounded by `QUIT_WAIT` (Q4). Then it quits, or asks
   first when a note is still unsaved (Q5).

Two fallbacks stay:

- `bootstrap`'s global `Quit` handler (`cx.quit()`) answers `⌘Q` when no
  window is focused.
- `NoteStore`'s `on_app_quit(close)` is the last resort (Q3).

### Q2. The chained pre-quit flush

`NoteStore::flush` queues, on each unsaved note's chain, a no-op link behind a
zero-delay write (`queue(id, PendingSave::Write, ..)`). It resolves when every
link has run. So the write waits behind a pending rename, a reload or a trash,
and resolves the note's path after them. A note mid-trash is not open, so
`unsaved` never lists it; its trash already preempted its write.

`flush_all` cannot chain. It runs from `on_app_quit`, through `close`, inside gpui's
`shutdown`, which holds the `AppCell` borrowed. A link needs the store again
(`this.update`) after an `await`, and that borrow would panic. So `flush_all`
keeps its synchronous shape: it copies each dirty buffer out at once and
spawns only background writes. It skips a `Trashing` note, whose file is being
deleted.

### Q3. Quits that bypass the Quit action

The Dock's Quit, the app menu's Quit, logout and restart send AppKit's
`terminate:`. They never dispatch `Quit`, because Inkra sets no menus.
`gpui_macos` implements no `applicationShouldTerminate:`; it calls the quit
callback from `applicationWillTerminate:` (`gpui_macos/src/platform.rs:1395`),
and gpui's `shutdown` gives `on_app_quit` futures `SHUTDOWN_TIMEOUT`, 200 ms
(`gpui/src/app.rs:80,1073`).

So for those quits, `on_app_quit(close)` is the main path, not a rare last
resort. It is off-chain (Q2) and bounded at 200 ms. `gpui_macos` is vendored
and stays unpatched.

### Q4. `QUIT_WAIT`: the quit waits 3 s at most

`quit` races the session write and `NoteStore::flush` against a
`QUIT_WAIT` timer, 3 s. A local save takes milliseconds, so 3 s passes only
when the disk hangs: a network volume gone, a sleeping drive. Waiting longer
holds a frozen-looking app; waiting less gives up on a slow but live disk.

The timer bounds the quit, not the write. The flush is not cancelled: a write
that lands after the timer still lands, until the process exits.

### Q5. The prompt: only when something is still unsaved

After the wait, `quit` reads `NoteStore::unsaved`. Empty: it quits, with no
prompt. A failed or still-hung write leaves its note unsaved, so the prompt
lists exactly the notes whose text is not on disk:

- A native warning alert, "Some changes are not saved.", with the detail
  "Not on disk: “a”, “b”." The titles are `NoteStore::title`, sorted;
  "Untitled" when a note has none.
- **Quit Anyway** quits, and leaves `leaving` set: the app is going away.
- **Cancel**, or a prompt dismissed without an answer, clears `leaving`, so
  the next quit flushes and asks again.

`leaving` also keeps one prompt at a time: a second `⌘Q` while the first
prompt is open does nothing.

### Q6. The logger: the `log` facade, filtered by target, stderr

`logger.rs` holds the process's only `log::Log`. `run` installs it first.
`flush_all` reports each failed write as a `Failure`, which logs itself at `error`
(`Failure::report`): a Dock quit has no window left to ask in.

- **The `log` facade**, which gpui already uses: gpui's own errors reach
  the same stderr.
- **By target, no environment filter.** `inkra*` targets print from `Warn`,
  every other target from `Error` only: gpui warns of a duplicate font on
  every launch, and a line must mean something failed. Zed's `zlog` reads
  `ZED_LOG`/`RUST_LOG`, filters per scope and writes a log file; Inkra has
  one user-facing failure channel, the notice, and needs none of that yet.
- **A launch failure is a `log::error!`** in `run`, then exit 1.
  `tests/cli.rs` asserts its `ERROR inkra_app…` line, so a `run` that
  installs no logger fails a test.
- **One line, never a panic:** `LEVEL target: message`, written with
  `writeln!` and its error ignored. `eprintln!` panics on a closed stderr.
  That writer, `logger::stderr`, is the one way `app` writes to stderr; the
  ast-grep rule `no-eprint-in-app` enforces it.

`flush_all` keeps its synchronous copy (Q2), which takes each note's title too.
Its future joins the background writes and reports each `Err` as a `Failure`
with that title. A `None`, a write overtaken by a newer one, is not an error.

### Q7. A rename's new path, before its rescan lands

`Fs::rename` runs on the background. Once it returns `Ok`, the rename's next
foreground update calls `Scans::renamed`, which moves the entry, and a folder's
subtree, to the new path. A scan running at that update was based on the old
paths, so its walk is dropped at its swap and a scan that reads everything
follows (open-first O2). A swap that lands between the call and the update is
read against the old paths too: the update moves the note if that walk still
lists it at the old path, and keeps the walk's answer otherwise. The vault is
the one answer to "where is this note"; the store keeps no path of its own.
Every fs op on a note resolves its path through `NoteStore::path_of`:
`write_path`, `trash_target`, `open_note`, `NoteStore::read_bytes` and
`create`'s parent.

- **A row the vault lists at the new path is stale** (`Fs::rename` refuses an
  occupied destination). It loses its path, not its identity: its file may be
  elsewhere, and a walk that finds the inode lists it there under its id.
  `Scans::renamed` answers like a swap, with the state before the rename as the
  replaced one. The store runs `after_swap` on it, F7's open-note check: an
  open note at that row turns gone, as if a walk had found its file deleted; a
  closed one leaves the vault. F9 then applies unchanged.
- **Our tree mutations reach the vault in the order the disk saw them.** Our
  rename, trash and create each hold `NoteStore::tree_mutations`, one
  store-wide `futures::lock::Mutex`, from reading their paths in the vault to
  their `Fs` call's return. A rename holds it on to its update, which writes
  the vault; trash's and create's updates do not. Each mutation
  therefore reads the paths the one before it left. Without it, a folder
  renamed while its child's `Fs::rename` ran moved the child's old row, and the
  child's update then found it off its old path: the vault listed the child
  under a name the disk no longer had, and its save made a file there. A trash
  inside a folder whose rename ran read the folder's old path and failed with
  `TrashFailed`. A create there read the old path too, and failed with
  `NotFound`.
- **Lock order: a note's chain first, then the lock.** Rename and trash take the
  lock inside their chain link. Create runs on no chain, and releases the lock
  before it awaits its rescan. Nothing waits on a chain while it holds the
  lock, so no cycle forms.
- **`Renaming` holds the id whose `Fs::rename` runs.** `path_of` answers `None`
  for it: no path is safe. The link sets it before the `await` and clears it in
  the update after it, on success and failure alike. The lock makes it one id.
- **The quit flush closes the store to renames.** `NoteStore::close` is the
  store's last act: its two callers, the quit hook and the vault switch, drop
  the store after it. It calls `Renaming::close`, then `flush_all`, in the
  update that reads the paths. `flush_all` alone leaves renames as they are,
  and only `close` calls it. A rename still waiting for the lock is abandoned:
  its path read answers nothing, so it starts no `Fs::rename` and answers
  `false`. Without
  this, a rename that started after the flush read its paths moved the file,
  and the flush's write landed beside it, at the old path. A rename already
  inside its `Fs::rename` keeps answering no path, so the flush skips its note.
  Trash and create stay open: the flush skips a trashing note, and a create
  moves no path the flush reads.
- **A write, a trash, an open or a second rename queued behind the rename** runs at
  once, at the new path. An open is queued too: off the chain, it read no path during the
  rename and answered `None`. The autosave does not wait for the rescan.
- **The rename answers when its link ends.** `true` means the file moved. A
  failed `Fs::rename` answers `false` and reports through
  `NoteStore::fail(id, Op::Rename, ..)`.
- **The link's update checks its own note.** A swap during the `await` skips
  the note, whose path is not safe then. If that swap removed the note's id, the
  update turns the note gone, at the new path on success and the old one on
  failure, so its saves do not fail with no path.
- **The follow-up rescan is not awaited.** It brings the vault in line with
  the disk (an outside change, a spelling the volume normalised, a folder's
  mtime). A failed walk is a scan failure: logged, not retried, as open-first
  decides. The vault already lists the rename, so no path waits on that walk.
- **`flush_all` skips the note whose rename runs.** It cannot join the chain.
  Its text stays unsaved. `write` cannot meet that state: it runs on the chain,
  after the rename's link.

Edge cases left:

- An outside move between our rename and the next swap: the vault says the new
  path until a walk sees the move. A save in that window recreates the file at
  the new path. No design closes this without a walk.
- A note inside a folder whose `Fs::rename` runs is not on the folder's chain,
  and saves stay outside the lock. Its save in that window fails with
  `NotFound`, since `Fs::save` fails on a missing folder, and the failure is
  reported. `NotFound` is not transient, so no retry follows: the text stays
  unsaved in the buffer until the next edit or `⌘S`, which saves at the new
  path. Closing it takes a rename exclusive with every own `Fs` call on a vault
  path, with those calls shared among themselves: a read-write lock whose read
  side every save takes. Not built: the window is one `Fs::rename`, and the
  save is the hot path. The roadmap carries it, triggered by the tree
  organizer, whose moves make the window routine.

Replaced (2026-12-03, audit VAULT-05): `NoteStore.moves` held a rename's path
until the rename's own rescan answered. "A failed rescan keeps the move. The
next swap that lists the note does not drop it; only the rename's own rescan
does." A failed walk then left the path forever, and a later save recreated the
note at it after an outside move.

`MemFs::block_after_rename` parks a rename after the move, the gate
`the_quit_flush_while_the_rename_runs_writes_nothing` needs. `mem_fs.rs` ends
near 400 lines and is not split here; its new test lives in
`mem_fs/fault_tests.rs`, because `mem_fs/tests.rs` is over 500.

### Q8. A failed save: the failed dot, transient retries, one conflict copy

`NoteStore::failed` handles both failures in `write`: a note with no path in
the vault and a failed `Fs::save`. It counts the failure on
`OpenNote.failures`, and reports it through `NoteStore::fail`, as
`Failed { id, Failure { op: Save, .. } }`; a note with no path is
`Cause::NoPath`. `write` and `flush_all` take the path from `write_path`,
which answers the path or that `Failure`, so neither skips such a note
unreported.
A landed write or an applied reload zeroes the count, where `saved_version`
moves.

- **The failed dot.** `Indicator::of(dirty, failed)` picks the tab's and the
  tree row's dot: `Failed` in `theme::failed_dot()` when the note is dirty and
  its last write failed, `Dirty` when only dirty, nothing when clean.
- **Transient errors retry.** `Interrupted`, `WouldBlock`, `TimedOut` and
  `ResourceBusy` reschedule the save through `schedule_save`, on the note's
  chain, never on a side timer. The wait doubles from 1 s to a 30 s cap
  (`retry_delay`). Other errors wait for the next edit or `⌘S`.
- **Retries are capped at `RETRY_LIMIT` (8).** After 1 + 8 attempts the
  failed dot and the log stay. An edit or `⌘S` still schedules a save, and a
  landed write zeroes the count.
- **A pending autosave absorbs a retry**, because `Queue::arm` returns `None`.
  A keystroke during a retry's wait does not shorten it. `⌘S` and the quit
  flush do: a zero delay preempts.
- **A failure after preserve is `VaultError::Unwritten`.** `Fs::save`
  preserves the note's bytes before it writes. When the write after the
  preserve fails, the error carries the copy's path and the stamp of the
  bytes it kept. `write_through` adopts that stamp, so the retry's
  `Fs::save` finds no mismatch and preserves nothing more: N retries leave
  one conflict copy. `NoteStore::failed` emits `ConflictPreserved` for it and
  requests the rescan, as a landed preserving save does. `is_transient`
  judges an `Unwritten` by its cause.
- **Accepted TOCTOU.** Bytes that change between the preserve and the
  adopted stamp's next save are overwritten unpreserved. Today's save has
  the same window between its stat and its replace.

`MemFs::fail_next_saves` and `MemFs::fail_next_saves_after_preserve` are the
fault seams. The second fires only on a save that preserved.

### Q9. The notice: one line, the latest failure

`shell/notice.rs` holds `Notice` and `AppShell.notice`, the one failure
surface. The store reports a failure as an event; the shell subscribes
(detached, as its other subscriptions) and words it. A view never holds
another view.

- **One failure event.** A failed save, rename, open or trash is
  `Failed { id, failure }`. `Failure { op, title, cause }` is built only by
  `Failure::report`, which logs it at `error`. `NoteStore::fail(id, op,
  cause)` titles it from the id it emits for, so a title and an id cannot
  disagree. `flush_all` titles its no-path failures through the same
  `NoteStore::failure`; each of its writes calls `Failure::report` with the
  title it copied before the write, as `NoteStore::failure` would. A failed save
  logged at `warn` before; it now logs at `error` once per attempt, up to
  `1 + RETRY_LIMIT` lines per edit. `ConflictPreserved` sets the notice too;
  `NoteSaved` clears it. `SaveFailed`, `RenameFailed` and `OpenFailed`, named
  in older specs, are this event with that op. So is `TrashFailed`: a failed
  trash's one event is `Failed` with `Op::Trash`, the trash's outcome for the
  tabs beside `NoteClosed`. The shell's tabs rebind on it, and its notice
  words it.
- **The note is the caller's, never the error's.** `VaultError::Io.path` is the
  path the failing call touched (a temp, a conflict copy, a folder): diagnosis
  for the log. No reader titles a note from it. The leave's `NoteStore::close`
  returns `Vec<Failure>`, titled by the old store when it copied the buffers.
- **A failed trash** reads "Couldn't move “a” to the Trash: <reason>".
- **One line, no path.** The text names the note by the `Failure`'s title,
  for every op and for the left-behind list alike, and gives the OS reason
  (`reason`): "Couldn't save “a”: permission denied". One function words
  every op (`failure_text`). A
  `VaultError::Unwritten` shows its cause's reason. The line is truncated,
  never wrapped, under the gone banner and above the editor.
- **Latest wins; two ways out.** A new failure replaces the notice. The
  dismiss button (`IconButton`) clears it. A failed save's notice also clears
  when a write of that note lands (`Notice.cleared_by_save`). So does a trash
  refused for unsaved changes (`Cause::Unsaved`): the landed write makes it
  untrue (`Failure::ends_on_a_save`). Other notices
  have no such note, so a later save leaves them. `write` emits `NoteSaved`
  before `ConflictPreserved`, so a conflict notice survives its own write.
- **Deviation from Zed.** Zed stacks workspace toasts. A note app reports
  rarely, and two stacked failures would hide the note. One line stays.
- **Colours.** `theme::notice_background` and `notice_text`; the
  `save-failed` and `open-failed` shots show the contrast is readable.

`MemFs::make_unreadable` now covers a file's load as well as a folder's
listing, for the `open-failed` scene and its test.

### Q10. The refused watch and the refused create

- **The refused watch.** `NoteStore::watch` returns its error. The store logs
  it and keeps it in `unwatched`. `AppShell::new` takes it once and opens with
  the notice "Inkra can't follow changes made outside the app: <reason>". The
  store is built before the shell, so an event would be missed.
- **A create keeps its field open until it resolves.** `Phase::Creating`
  (was `EditState.creating`; sidebar-rows spec, 2026-12-05) ignores a second Enter, so a second create cannot hit `AlreadyExists` on the
  first. `NoteStore::create` returns `Fs::create`'s error. `AlreadyExists`
  shows the Duplicate message; any other error shows `Rejection::Refused`
  ("The file could not be created.") and a warning log. Escape during a create
  closes the field; the create still lands and is selected.
- **Deviation from closing at once.** The field now stays open until the
  rescan lands, which costs one rescan of latency before the row shows.
- **Logging.** Every `eprintln!` outside tests became `log::warn!` (the launch
  failure, `log::error!`, as Q6 has it). Three sites write a plain line through
  `logger::stderr` by design: `timeline.rs`, `vault_search` and `shot/mod.rs`.

## Accepted limits

- **Dock quit, app-menu quit, logout and restart** run only `NoteStore::close` and
  the session's `on_app_quit`, with 200 ms. A slow disk can lose the write,
  and a note whose rename runs is skipped (Q7). Closing this
  needs `applicationShouldTerminate:` in the vendored `gpui_macos`.
- **The quit's tests cannot see `cx.quit()`.** gpui's test platform quits as a
  no-op (`gpui/src/platform/test/platform.rs:536`). A test sees the step after
  `QUIT_WAIT` through the prompt (`pending_prompt`), and a quit with nothing
  unsaved through its writes.

## As built (S1)

- `vault/save.rs`: `NoteStore::unsaved` and `NoteStore::flush`. `flush_all` is
  unchanged.
- `shell/quit.rs`: `QUIT_WAIT`, `AppShell::quit`, `AppShell::begin_quit`,
  `AppShell::quit_on_close`. `AppShell.quitting` is the guard.
- `shell/session.rs`: `write_session` became `pub(super)`, because the quit in
  its sibling module calls it. This file is outside S1's file list; the
  contract's call to `write_session` from `quit.rs` requires the change.
- `shell/tests/quitting.rs`: the close, `⌘Q`, a quit behind a rename, a second
  `⌘Q`, and a hung save past `QUIT_WAIT`.

## As built (S2)

- `shell/quit.rs`: `begin_quit` folded back into `quit`. The prompt makes the
  step after `QUIT_WAIT` observable, so no test needs the quit's task.
- `vault/save.rs`: `flush_all` returns the writes' errors.
- `vault/store.rs`: the `on_app_quit` wrapper logs them.
- `logger.rs`, `bootstrap.rs`: the logger, installed first in `run`.
- `shell/tests/quitting.rs`: the prompt, Cancel, a second `⌘Q`, Quit Anyway.
  The hung-save test now asserts the prompt at `QUIT_WAIT`, not the task's end.

## As built (S3)

- `vault/store.rs`: `NoteStore.moves`; `open_note` resolves through `path_of`.
- `vault/tree_ops.rs`: `path_of`, `trash_target` through it, and `rename`'s
  short chain link with its detached cleanup.
- `vault/save.rs`: `write_path` resolves through `path_of`.
- `inkra-vault`'s `MemFs`: `block_after_rename`, and its test in
  `mem_fs/fault_tests.rs`.
- `vault/tests/moves.rs`: the autosave, the quit flush during the rescan and
  during the rename, a trash, an open, two renames, and the dropped task.
- Superseded by Q7 as rewritten on 2026-12-03: `moves` became `Renaming`, and
  the rename writes into the vault (`Scans::renamed`). The fix round of the same
  audit moved the lock to `NoteStore::tree_mutations`, held by trash and create
  too, and added `Renaming::close` for the quit flush.

## As built (S4)

- `inkra-vault`: `VaultError::Unwritten`; `RealFs::save` and `MemFs::save`
  return it when the write after a preserve fails. `RealFs::save`'s write
  moved into `overwrite`, so one `map_err` wraps all three failing steps.
- `vault/session/writer.rs`: `write_through` adopts an `Unwritten` stamp.
- `vault/save.rs`: `retry_delay`, `RETRY_LIMIT`, `is_transient`,
  `NoteStore::failed`. `vault/store.rs`: `save_failed`.
- `ui/indicator.rs`: `Indicator` became an enum with `of` and `selector`.
  The shell's `eprintln!` subscriber is gone: the store logs.
- `vault/mod.rs` exports `AUTOSAVE_DELAY` under `feature = "shot"` too, for
  the `save-failed` scene. This file is outside S4's file list.
- `a_failing_note_stops_retrying_after_the_limit` injects 1 + `RETRY_LIMIT`
  faults, not 20, and counts `SaveFailed` events: one more retry would land
  the edit, so the limit shows without reading the fault's remaining count.

## As built (S5)

- `shell/notice.rs`: `Notice`, `watch_failures`, `render_notice`; `shell.rs`
  holds `notice`, `render.rs` draws it under the gone banner.
- `vault/events.rs`: `RenameFailed { id, error }`, `OpenFailed`. `rename` and
  `open_note` emit them.
- `inkra-vault`'s `MemFs`: `refused_load`, called by `load`.
- `shell/tests/notices.rs`: the six notices, dismiss and clear. The conflict
  test types a second edit, so a notice cleared by any `NoteSaved` fails it.
- `shot/scenes/failures.rs`: `open_failed`; `save-failed` shows the notice too.

## As built (S6)

- `vault/watch.rs`, `vault/store.rs`, `shell.rs`: the refused watch (Q10).
  `reason` in `shell/notice.rs` is `pub(super)` for the opening notice.
- `inkra-vault`'s `MemFs`: `make_unwatchable`, with its test in
  `mem_fs/fault_tests.rs`.
- `vault/tree_ops.rs`, `sidebar/edit.rs`: `create` returns the result;
  `Sidebar::created` lands it. The tests use the existing
  `rejection_message`, not a new accessor.
- `shot/stage.rs`, `shot/scenes/failures.rs`: `unwatched` and `create-refused`.
- Sites outside the contract's list that call `create` and now unwrap its
  result: `vault/tests/scans.rs`.

## As built (audit 2026-12-03, VAULT-B1 and VAULT-04)

- `vault/events.rs`: `Op`, `Cause`, `Failure` and `Failed` replace `SaveFailed`,
  `RenameFailed` and `OpenFailed`; the quality pass below removes `TrashFailed`.
- `vault/store.rs`: `NoteStore::fail(id, op, cause)` titles a `Failure` from
  `id` and emits it; `save.rs`, `tree_ops.rs` and `store.rs` report through it.
  Only `flush_all`, which returns its failures, builds them without emitting:
  see "One failure event". The trash keeps its `Result`: on `Err` it runs
  `Lifecycle::trash_failed`, then reports `Op::Trash`.
- `vault/tree_ops.rs`: `Owner::of` classifies the file at a gone note's last
  path in one `match`: ours, theirs (absent, another stamp, not UTF-8) or
  unknown (any other load error), which fails the trash (watcher spec, F9).
  This supersedes the design note's `LastWrite` bullet, which closed the note.
  A stat would make `NotUtf8` impossible, but `Fs` has none; the method would
  be `Fs::stamp(path) -> Result<Stamp>`.
- `shell/notice.rs`: one `Failed` subscriber and `failure_text`.
- `test_support.rs`: `failures`, beside `conflicts`. `vault/tests/failures.rs`
  holds one row per `Op`, and one for the leave's `NoteStore::close`.
- `vault/save.rs`: `flush_all` returns `Vec<Failure>`, a dirty note with no
  path included (`write_path` answers its `Cause::NoPath`, shared with
  `write`). The quit hook and
  `left_unsaved` log nothing; `left_unsaved` words the first with
  `failure_text`. `failed_path`, which titled a note from an error's path, is
  gone.
- `inkra-vault`: `VaultError::Io.path` documents that it is diagnosis.
  `MemFs::save_text` follows `RealFs::save`'s steps: a conflicting save into a
  read-only folder fails at the conflict copy, and a failed temp write at the
  temp. `fail_next_saves` still fires before the conflict check, so on a
  conflicting save it preserves nothing, where `RealFs`'s failed temp write
  would preserve first.
- Deviation from Zed: Zed's initiator awaits the operation and owns its subject.
  Our operations run on the note's chain with no initiator, so the store attaches
  the subject to the event.

## As built (quality pass 2026-12-04)

- `TrashFailed` is gone. A failed trash emits `Failed` with `Op::Trash` once;
  the shell's tabs rebind on it (`AppShell::trash_failed`), beside the notice's
  subscriber. Before, one failure was two events, and a new failure path that
  emitted only `Failed` would have left the tab on `Shown::Trashing`.
- `open_note` loads on the note's chain (`queue`, `PendingSave::Keep`); a bound note still
  answers at once. Measured on a restored 50 KB note, release build, 25 interleaved launches
  each: `opening` to `landed` median 1231 µs before, 1234 µs after.
- An open queued behind another re-checks `NoteStore::bound` in its link and answers that
  buffer without a load. Only `NoteStore::track` binds, from the detached constructor and from
  that link, so the guard that kept a second load off a typed-into buffer is gone.
