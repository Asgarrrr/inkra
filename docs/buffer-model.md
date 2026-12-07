# Text model

Living reference for `crates/text`. Rules live in `CLAUDE.md`; this explains
why they are what they are. Update it when the model changes.

## Offsets

Two newtypes, never mixed:

- `ByteOffset` — position in the UTF-8 bytes. Storage coordinate, and the one
  GPUI's text shaping indexes by (`ShapedLine::x_for_index` and friends take
  byte indices).
- `Utf16Offset` — position in UTF-16 code units. The coordinate platform text
  input protocols speak.

Both are opaque: `new` builds one, `get` reads it. An offset plus a length is an
offset, two offsets differ by a length, and a count or length stays `usize`
(`2026-11-02-type-safety-hygiene-design.md`).

There was a third, `CharOffset`, removed after the input spike. It bought
nothing byte offsets don't — every consumer wanted either storage positions or
protocol positions — and it added a conversion hop on a path already crossing
two coordinate systems.

Byte ↔ UTF-16 conversion lives in `text` rather than next to the protocol code
in `app`. It is a property of the text with no layout input, so the boundary
rule puts it there; keeping it in one place also means a future rope can make
it sub-linear without touching `app`.

`from_utf16` snaps forward when an offset lands inside a surrogate pair, so a
platform probing an arbitrary position never yields a split character.

### The UTF-16 checkpoint

`Buffer` keeps the last conversion's answer as a checkpoint, one
`(ByteOffset, Utf16Offset)` pair. `to_utf16` and `from_utf16` walk from it,
forward or backward, and leave it at their answer. A conversion costs the
distance from the previous one, not the distance from byte 0. A range
conversion leaves the checkpoint at its start and walks to its end from there.

The platform's input protocol asks near the caret after each keystroke, so
that distance is short. A query far from the previous one still walks the gap,
at most the whole text.

`splice` is the one text mutation, so the checkpoint follows every edit, as
the anchors do. The shift costs O(edit). Invariant: its byte is a char boundary,
and its UTF-16 position counts the text before that byte. The checkpoint is a
`Cell`, so `Buffer` is not `Sync`. No caller shares a `Buffer` across threads.

The performance batch added it (`2026-11-02-perf-batch-design.md`, item 4).
`buffer_utf16_after_insert` measures the round trip after one keystroke near
the end. At 100k lines it fell from 3.71 ms to 21.8 µs, and the insert itself
is the residual.

## Editing

Every edit happens inside `transact` or `transact_at`. The closure gets a
`Txn`, the only value with edit methods. `Txn::replace(Range<ByteOffset>, &str)`
is the single primitive, and `insert` and `delete` are wrappers. Every other
operation in the system reduces to it. A `Txn` derefs to `&Buffer`, so the
closure reads its own edits.

An out-of-range or non-boundary offset is a caller bug, not a runtime
condition: `debug_assert!` and panic, no `Result`. The stdlib's own slicing
catches the same cases in release, so compiling the assertions out costs only
a less descriptive message.

## Undo

Each edit records `{ at, removed, inserted }` — both sides of the replacement.
Cost is proportional to the edit, not the buffer. The earlier design snapshotted
the whole text per edit, which is O(file) memory per keystroke.

A `Transaction` is a group of edits that undo and redo as one step.

### Grouping

`transact` makes one closed step. `transact_at(now, …)` merges into the newest step
when that step is open and the two fall within `GROUP_INTERVAL` (300 ms, matching
Zed's default), so a typing run undoes as a unit rather than one step per character.
A step is open only while it is the newest step and the last change to the history
was a timed edit to it: the buffer holds it in `open`, outside the undo stack, and
every step on a stack is closed. `finalize_transaction` closes the open step; so does
any new step, an undo, or a redo. A closed step therefore stays closed through undo
and redo.

Zed keeps a `suppress_grouping` flag and both stamps on every history entry and
groups backwards after each transaction (`text.rs:288-304`). Our transaction is one
synchronous closure and only the newest step can grow, so one slot replaces the
per-entry state. Unlike Zed, a redone step does not absorb the typing after it: its
stamp predates the undo, so a merge would time the window from an edit the user
undid, and one `⌘Z` would remove more than was just typed.

`text` never reads a clock. The caller supplies `now`. A buffer that calls
`Instant::now()` internally needs a `cfg(test)` override to be testable, and a
type that behaves differently under test than in production is exactly where
bugs hide. Zed takes the override approach (`text.rs:226-230`); we took the
injection one.

### A step changes the text

A step exists only while its net effect changes the text. A transaction whose edits
leave the text as they found it records nothing, as an empty one does. It closes no
step either: `a` at t0, a `transact` that replaces `a` by `a` at t0+50 ms, and `b` at
t0+100 ms make one step `ab`. An open step
that comes back to the text it started from drops, so typing `x` then `⌫` in one run
leaves no step. The editor restores no selection on undo (see "The range undo and redo
return"), so a step that changed no text would undo into nothing visible. Zed keeps
such a step (`end_transaction` pops an entry only when it holds no edit,
`text.rs:263-286`) because its undo restores the selections from before the step
(`editor.rs:8016-8027`).

Redo follows one rule: a change of the text clears the redo stack, and a transaction
that changes nothing clears nothing. A run that cancels has already cleared redo with
its first key, which did change the text.

An open transaction (`Txn`) and the open step each hold a `Hull`: their edits, composed
into one splice, with the text that splice replaced (`before`). The edits and `before` live
in one value, so no check reads one step's `before` against another step's edits. Each edit
folds into it as `Splice::then` folds lengths. An
edit inside the splice changes nothing of `before`. An edit that reaches past either end
adds the bytes it newly covers: no earlier edit of the step touched them, so they are
old text. The step changes nothing when `before` equals the text the splice inserted. The
lengths decide first, in O(1); only a level splice is compared, once, and the compare
stops at the first byte that differs. No check replays an edit, so its cost does not
grow with the step's edits.

Until an edit reaches past the splice, `before` is the first edit's removed text, read
where the edit keeps it. The first edit that reaches past copies it into the hull once,
and the copy grows from there. A transaction folds its own edits the same way, and the
step folds the transaction's hull. So a one-edit transaction copies nothing, and no
byte is copied twice, except when a transaction whose own hull made a copy joins an open step.

The copy lives only on the open step, and goes when the step closes or drops. A typing
run holds none. A `⌫` run into old text holds the bytes it erased: 10,000 `⌫` hold
about 10 KB. Select-all then type holds the note once, in the first edit. A run that
types at one end of a note and, within `GROUP_INTERVAL`, at the other holds the note:
its first far edit copies the gap. Measured 2026-12-04 on a 512 KB note, release build,
paired with the commit before the rule: a plain key costs 38–47 ns against 33–41 ns; a
`⌫` into old text 42–52 ns against 32–40 ns; select-all then delete, or then a key,
7–8 µs, as before; the first far edit about 15 µs against 8–10 µs. A `transact` with an
edit at each end of the note, as a reload diff with hunks at both ends, copies the gap
even when its lengths differ: 9–10 µs against 0.04–0.08 µs.

### Re-entrancy

Re-entrancy is unrepresentable. A `Txn` derefs to `&Buffer` and never to
`&mut Buffer`, so the closure cannot call `undo`, `redo`, `transact` or
`anchor`. Each of these takes `&mut Buffer`. `Buffer` itself has no edit
method, so no edit happens outside a transaction.

The hazard this removes: `apply` addresses edits by absolute byte offset. That
is sound only while "top of the undo stack" is also "most recent change to the
text". An open transaction breaks that: its edits have mutated the text but are
not yet on the stack, so the transaction below them describes an older state.
An undo inside it would delete the wrong bytes:

```rust
let mut buf = Buffer::new("abc1");
buf.transact(|txn| {
    txn.insert(ByteOffset::new(0), "X"); // "Xabc1"
    txn.undo();                          // does not compile
});
```

Before the `Txn`, a depth counter joined nested transactions, and `undo` and
`redo` asserted that the depth was zero. The `compile_fail` doctests on
`Buffer::transact` replace those runtime checks.

### Version

`Buffer::version` returns a `Version`: the id of the newest step's last edit.
Equal versions mean equal text. A `Version` has no `Ord`: an undo moves
the version back to an older id, so a smaller version can name the newer text.
A step that drops moves it back the same way, to the step below, whose text is the
text again. Every edit mints a fresh id, a dropped one too, and no id is minted
twice, so a version a save recorded never names a later text.

### The range undo and redo return

Both return the region touched by the **last edit they applied**, not a union
over the transaction.

For a multi-edit transaction, every earlier range has been shifted by the edits
applied after it — only the last one is still addressable in the resulting
text. A union across intermediate states can point past the end.

Undo and redo therefore report different positions for the same transaction.
That is correct, not an asymmetry to fix: they produce different texts.

A caller that needs the exact selection from before an edit has to remember it
itself. Zed does this with a side table in the editor layer keyed by
transaction id (`editor.rs:1437-1450`), deliberately not inside the buffer.

## Anchors

A position that survives edits. `Buffer::anchor(offset, bias)` returns an
`Anchor`; `resolve` reads it back as a `ByteOffset`, `forget` drops it, and
`take` does both, for an anchor's last read. Every
mutation of the text — `Txn::replace`, and the edits `undo` and `redo` replay —
runs each live anchor through `transform` in `anchor.rs`. That function is the
whole model: shift past the edit, or, at the edit's own start, let `Bias` pick
a side.

Not Zed's `Anchor`. Zed's carries a Lamport timestamp and a replica id and
resolves by walking a `sum_tree` of insertion fragments. That machinery answers
a question we do not have — which of two concurrent inserts at the same offset
wins. `Buffer` is single-writer, one `String`, one edit-list undo stack. The
shape that fits is the classic one: Emacs markers, relocated in place on every
insertion and deletion.

`Anchor` is an opaque handle into a table `Buffer` owns, not an offset a caller
can read. So the representation can be swapped — for a CRDT, if collaborative
editing is ever built — without touching a call site. It is deliberately not
`Ord`: the handle is creation order, not document order, and comparing two
anchors means resolving both first. It also carries no buffer identity, so
resolving one against a *different* `Buffer` panics only when its slot is not
live there; otherwise it is silently wrong, an unrelated offset. Every open note has its own `Buffer`, so ownership holds the risk: a
`ParkedView` owns its buffer, and its anchors resolve only there.

Slots are never reused. `forget` tombstones one, and resolving a tombstoned
handle panics — the caller-bug contract. Reuse without a generation counter
turns that panic into a confident answer about somebody else's anchor. The
price is that each edit walks every slot ever created rather than every live
one. That is fine for a note: at 3000 tombstones, the walk adds about 0.7 µs
per edit (`2026-11-02-perf-batch-design.md`, item 6).

### What an anchor does not survive

An anchor strictly inside a deleted span collapses onto the edit's boundary and
does not come back inside the text on undo. That is scope, not a limit of the
model: Emacs restores markers through exactly this edit with a per-edit
adjustment in its undo list, and `Edit { at, removed, inserted }` is the same
shape of record and could carry the same adjustment. The cost is roughly
another transform pass over the undo path. Nothing needs it yet.

The boundaries are not symmetric, and the asymmetry is deliberate. A
`Right`-biased anchor at the exact end of a *pure deletion* does round-trip
through delete-then-undo. An anchor collapsed from *inside* a span moves
boundary to boundary instead, and never re-enters the restored text. Both are
pinned by tests, so a later "fix" to one cannot quietly be applied to the
other.

Whole-buffer reload is the case to watch. `replace(0..len, new_text)` puts
every anchor inside the touched span, so every one of them collapses. File
watching therefore needs anchors *and* diff-based reload, not anchors alone.

## Graphemes

Cursor movement and deletion step by grapheme cluster, via
`unicode-segmentation`. "e" plus a combining acute is one step; so is a ZWJ
emoji sequence. Stepping by char splits both.

## Cost

`previous_grapheme` and `next_grapheme` cost one step, not one document. Each
starts a `GraphemeCursor` at the offset and reads only the text around it.

One case is not local. A long run of regional indicators or emoji modifiers
makes the cursor look back through the whole run.

## Deferred

Decisions made with reasons, so they are not relitigated from scratch:

- **Rope.** Not yet. A `String` with a UTF-16 checkpoint has no measured
  problem at the sizes handled so far — a note, not a repository. The trigger
  is a measured one: a real vault, a real file. When it fires: `ropey` is the
  leading candidate,
  but it ships no grapheme segmentation. `previous_grapheme`/`next_grapheme`
  already use a `GraphemeCursor`; under a rope, they must feed it chunks
  (~40-60 lines) — not a dependency swap. Both `ropey` and `crop` were outside our 12-month freshness
  rule as of 2026-09-20; adopting either is a deliberate exception.
  Code highlighting added two consumers on 2026-11-16 (its spec, D10).
  `inkra_highlight::backlog` copies the pending code blocks' content lines
  out of the buffer for the syntax layer's background task, and
  `lex_backlog` lexes that copy on the background executor. Under a rope,
  `backlog` would take a snapshot instead, and `lex_backlog` would read the
  lines from it. One copy holds at most `TASK_BYTES` (32 KiB) of blocks, or
  one block of at most `BLOCK_LIMIT` (256 KiB), so it never triggers the rope
  alone.
