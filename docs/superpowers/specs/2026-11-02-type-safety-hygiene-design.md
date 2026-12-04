# Type safety and hygiene: batches 3 and 4 of the 2026-11-02 audit

Status: **S1 to S6 built 2026-11-02.**

## Method

- One stacked branch per slice, type slices first.
- Every type slice is test-first and changes no behaviour. Where practical, a
  `compile_fail` doctest shows the old misuse no longer compiles.
- A `compile_fail` doctest passes on any compile error, and rustdoc checks error
  codes only on nightly. So every `compile_fail` block is followed by a positive
  control that differs from it only in the forbidden token. The control proves
  that the token, not a typo, is what fails.
- No pixel changes: the off-screen shots before and after each slice are
  byte-identical (`cmp`).
- `cargo mutants` reports zero missed after each change to `text`, `editor`,
  `markdown`, `index` or `tabs`.

## Decisions

1. **Offset types name positions; counts and lengths stay `usize`.** An offset
   plus a length is an offset. Two offsets differ by a length. Two positions do
   not add. `Indent` (`inkra-markdown`) names a column past a line's quote part,
   opaque outside `gutters.rs`; columns from the line's start stay `usize` and
   never cross lines.
2. **The gpui protocol keeps `Range<usize>`.** `EntityInputHandler` speaks
   UTF-16 positions as `usize`, so `text_input.rs` converts at that boundary
   and nowhere else.

## T1+T2 offsets

The audit found three ways to misuse an offset:

- A `pub` field let any crate build or read an offset from a bare `usize`,
  which bypassed the type.
- The UTF-16 range conversions took and returned `Range<usize>`, so a byte
  range could pass where a UTF-16 range was due.
- Code sliced the buffer text with `&text[a.0..b.0]`.

### As built (S1)

- `ByteOffset`, `Utf16Offset` (`text/src/offset.rs`) and `DisplayOffset`
  (`markdown/src/display.rs`) have a private field. `new` builds one, and `get`
  reads it.
- One local `macro_rules!` gives `ByteOffset` and `Utf16Offset` the same
  operators: `Add<usize>`, `Sub<usize>` and `Sub<Self>` with `Output = usize`.
  `Sub<Self>` panics in debug when `b > a`, exactly as the `usize` subtraction
  it replaces. That is a caller bug.
- `DisplayOffset` has no operators: no code does arithmetic on it. The one
  difference of two display offsets (`layout/runs.rs`) reads both with `get`.
- `Buffer::slice(Range<ByteOffset>) -> &str` replaces `&text[a.0..b.0]` on the
  buffer text. Slices of a `&str` that is not the buffer text (a markdown
  source, a line) index with `get()` values, as the local code already did.
- `Buffer::to_utf16_range` returns `Range<Utf16Offset>`, and
  `from_utf16_range` takes `&Range<Utf16Offset>`.
- `EditorState::target_range`, `replace_in_range` and
  `mark_and_replace_in_range` take `Option<&Range<Utf16Offset>>`.
  `mark_and_replace_in_range`'s `selected_utf16` stays `Option<Range<usize>>`:
  it is relative to the inserted text, so it holds lengths, not positions
  (decision 1). `Buffer::from_utf16_within(span, relative)` is the one place
  that turns it into positions, inside `span` (audit 2026-12-03, CORE-13).
- `app/src/text_input.rs` converts with two private free functions, `to_typed`
  and `to_raw`. `editor/tests/protocol.rs` is unchanged and pins the protocol.
- `compile_fail` doctests, each with its control: building an offset from a
  bare `usize`, reading `.0`, adding two offsets, mixing a byte and a UTF-16
  offset, building a `DisplayOffset` from a bare `usize`, and passing a
  `Range<usize>` to `from_utf16_range`.
- `.cargo/mutants.toml` matches the equivalent `transform` mutant by column.
  The column moved from 48 to 44 when `offset.0` became `offset`.

## T3 Txn and T5 Version

The audit found two holes in `Buffer`:

- `replace`, `insert` and `delete` were `pub` on `Buffer`. An edit outside any
  transaction recorded its own step, and an `undo` inside an open transaction
  needed a runtime `assert!` to stop it applying stale offsets.
- `version()` returned a `u64`. Code could order two versions, but an undo
  moves the version back, so the order meant nothing.

### As built (S2)

- `Txn<'a>` (`text/src/buffer.rs`) holds `&mut Buffer` and the transaction's
  edits. It has `replace`, `insert` and `delete`, and derefs to `&Buffer` for
  reads. It has no `DerefMut`, so the closure cannot call `undo`, `redo`,
  `transact` or `anchor`.
- `transact` and `transact_at` pass `&mut Txn<'_>` to the closure. After the
  closure, `close` records the edits with today's merge rule: within
  `GROUP_INTERVAL` unless `finalize_transaction` blocked grouping.
- The private `Buffer::edit` holds the old `replace` body and returns `None`
  for a no-op edit. An empty transaction records no step and does not move the
  version.
- The `open` and `depth` fields, `record`, and the `assert!`s in `undo` and
  `redo` are gone. `compile_fail` doctests on `Buffer::transact` replace three
  tests: nested transactions, undo inside a transaction, and redo inside a
  transaction.
- A former bare edit now runs in an untimed `transact`. Both record one step
  that no later edit merges into, so the undo history is unchanged.
- `Version(u64)` derives `Debug`, `Clone`, `Copy`, `PartialEq`, `Eq` and
  `Default`. `Version::default()` is the version of a buffer with no edit,
  which was `0`. It has no `Ord`, `Display` or `Hash`: no holder needs them.
- Retyped holders: `Diff.base_version` and `diff()`, `ParkedSelection.version`,
  `DocumentLayout.version`, `EditorView.parsed_at`, `OpenNote.saved_version`,
  and the save and reload paths in `app/src/vault`. The session file's
  `version: u32` and the index revision are different things and stay.
- `version_moves_whenever_a_timed_edit_changes_the_text` keeps every earlier
  version and asserts that the new one is not among them, instead of `>`.

## T4 DETACHED and T6 OnNote

The audit found two sentinels:

- `EntryId::DETACHED` had three meanings: the id of a note opened by path, a
  found row that `mint` has not given an id yet, and "no source" for a link
  resolved from a detached note.
- `Place` and `Parked` held a `note: Option<EntryId>` beside a
  `view: Option<..>`, so a view with no note was representable.

### As built (S3)

- `Vault::applied` builds private `Row`s (`vault.rs`) with `id: Option<EntryId>`.
  A kept entry has `Some(id)`. A found file has `None` until `mint` gives it an
  id. `sorted` takes and returns `Vec<Row>`.
- `mint` (`vault/identity.rs`) consumes the rows and returns
  `(Vec<(Entry, FileIdentity)>, u32)`: the entries and the next id to mint.
  It keeps the old order and the old decisions: a `None` row is dropped when
  its identity is already claimed (hard links), else it takes the known id,
  else the replaced one, else a new one. `replaced` filters `row.id.is_none()`.
- `Key::of(entry)` is gone. `Key::new(path, kind)` builds every key, so
  `reclaim.rs` and the oracle tests build no `Entry` to sort.
- `NoteIndex::resolve` and `resolve_link` take `source: Option<EntryId>`, and
  so do the table's `resolve`, `query` and `join`. A source outside the table,
  `None` or an id the table does not hold, resolves names and absolute paths
  but no relative link. A test pins that `None` and `Some(EntryId::DETACHED)`
  resolve the same. `backlinks` passes `Some(source)`.
- `AppShell::follow` passes `self.showing()`, not `unwrap_or(DETACHED)`.
- `DETACHED` now means only the id of a note opened by path. The guards in
  `reidentify`, `reclaim` and `Scans`'s claims stay for that meaning.
- `OnNote<V> { note, view: Option<V> }` (`shell/tabs.rs`) is a tab on a note.
  `Place(Option<OnNote<ViewState>>)` and `Parked(Option<OnNote<ParkedView>>)`
  wrap it, so a view with no note does not compile. `Place::default()` is the
  empty tab. The tabs spec's "`Parked` holds `(EntryId, Option<ParkedView>)`"
  now holds by type.
- The session file format and the restore are unchanged.

## T7 Phase, T8 HeadingLevel and T9 one panic form

The audit found three more loose types:

- `Picker` held three flags, `awaiting_matches`, `confirm_on_update` and
  `confirmed`. Twelve combinations were representable; `Phase` has five values.
- A heading level was a `u8`. `Styles::heading` needed an `assert!` for 1 to
  6, and `theme::heading_metrics` needed a `_` arm.
- Invariant panics used two forms: `unwrap_or_else(|| panic!(..))` and
  `let .. else { panic!(..) }`.

### As built (S4)

- A private `Phase` enum (`picker/mod.rs`) replaces the three flags:
  `Current`, `Awaiting { queued: Option<Open> }` and `Confirmed`. `refresh`
  moves `Current` to `Awaiting`. `land` moves `Awaiting` to `Current` and takes
  `queued`, in today's order: select, scroll, the phase, the queued confirm,
  then the re-run. `confirm` confirms in `Current`, overwrites `queued` in
  `Awaiting` (the last `enter` wins, as before), and does nothing in
  `Confirmed`. `confirm_selected` moves to `Confirmed`.
- **Decided behaviour change:** the delegate confirms at most once per picker.
  Before, a click while an `enter` was queued confirmed twice: the click, then
  the queued `enter` when the answer landed. Now the click confirms once, and
  any confirm after `Confirmed` is ignored.
  `a_click_while_an_enter_is_queued_confirms_once` pins it.
- `inkra-markdown` re-exports pulldown-cmark's `HeadingLevel` and adds
  `HEADING_LEVELS`, the six levels in order. `Heading.level` is a
  `HeadingLevel`, and `parse` passes pulldown-cmark's level through without a
  cast.
- `Styles::heading(HeadingLevel)` is infallible. The bit layout is unchanged
  (`LEVEL = 0b111`), so every styled range is identical. `heading_level` reads
  the bits with `HeadingLevel::try_from`, so 0 and 7 read as `None`. Before, 7
  read as `Some(7)`, but no code built it: `parse` never produces 7.
- The two `should_panic` tests for levels 0 and 7 are gone: no caller can pass
  those levels now.
- `theme::heading_metrics(HeadingLevel)` matches every level; `H5 | H6` take
  the body metrics, as the `_` arm did. `margin_width` iterates
  `HEADING_LEVELS`.
- Every invariant panic on an `Option` uses `let Some(x) = .. else {
  panic!(..) };`: `inkra-tabs` (`active_index`, `last`, `close`'s takeover),
  `Buffer::resolve`, `shot/stage.rs` and four test helpers. Messages and
  `# Panics` docs are unchanged. `unwrap_or_else(|error| panic!(..))` on a
  `Result` stays, because it prints the error. `closed.rs`'s match arm and
  `lib.rs`'s `assert!` stay: neither unwraps an `Option`.

## H1 and H2

`buffer.rs` held every concern of `Buffer` in 570 lines. Three bodies ran past 80
lines: `shape_document`, `request_layout` and `Vault::applied`. Both changes move
code. No signature, visibility of a public item or behaviour changes.

### As built (S5)

- `buffer.rs` keeps `Buffer`, its fields, `new`, `text`, `len`, `is_empty`,
  `slice` and `splice`, and re-exports `GROUP_INTERVAL`, `Txn` and `Version`.
  One child module holds each other concern, in `impl Buffer` blocks, after the
  `sidebar/{tree,edit,render}.rs` pattern:
  - `history.rs`: `Edit`, `Transaction`, `Version`, `Txn`, `version`, the
    `transact` family, `undo`, `redo`
  - `utf16.rs`: the UTF-16 conversions and the checkpoint walk
  - `lines.rs`: line counts and ranges
  - `graphemes.rs`: grapheme steps and clipping
  - `anchors.rs`: `anchor`, `resolve`, `forget`
- A child sees the private fields of `Buffer` already. Three items widen to
  `pub(super)` because `splice` stays in the parent and `tests.rs` reads them:
  `shift_anchors`, `utf16_len`, and the fields `Edit::removed`, `Edit::inserted`
  and `Transaction::edits` (one test counts the bytes an undo stack records).
  `Edit` and `Transaction` become `pub(super)` so the parent can name them in
  `Buffer`'s fields. Nothing is visible outside the `buffer` module.
- `tests.rs` imports `Bias`, `Anchor`, `transform`, `Duration` and `Instant`
  itself, since the parent no longer imports them.
- `Buffer::clip` keeps its path, so the `.cargo/mutants.toml` note stays true.
  No mutants exclude names `buffer.rs`.
- `./scripts/test-names.sh` before and after differs only in the `(line N)`
  suffix of the nine moved doctests.
- `request_layout` gains `widths` (the width to lay out at and the width to
  report) and `layout_at` (reuse the last layout or shape). It drops from 87
  lines to 56.
- `shape_document` gains `line_metrics`, `heading_opening`, `rows_height` and
  `carry_or_shape`, which replaces `carried`. It drops from 110 lines to 97, not
  to 60: the line cursors and the row totals are one running state, and folding
  them into a function needs a type, which this slice does not add.
- `Vault::applied` gains `collect_rows` (a method) and `kept_folders` (a free
  function). It drops from 90 lines to 37. `vault.rs` ends at exactly 400 lines;
  the next addition to it splits a module.
- The shots before and after are byte-identical (`cmp`).

## H3-H5 tooling

### As built (S6)

- **H3.** A root `clippy.toml` sets `allow-unwrap-in-tests` and
  `allow-expect-in-tests`. It replaces 46 of the 49 `#[allow]` attributes for
  `unwrap_used` and `expect_used`, in 28 files. Each sat on a `#[cfg(test)]`
  module or inside a file compiled only as one. The workspace deny on both lints
  is unchanged, and clippy still runs `-D warnings` on every target. Without
  `clippy.toml` the same tree fails clippy with 297 errors.
- Three allows stay, file-level, where the config does not reach:
  `crates/vault/benches/vault.rs`, `crates/vault/tests/real_fs.rs` and
  `crates/vault/tests/conflict_proptest.rs`. A bench or an integration-test
  helper outside a `#[test]` is not test code to clippy, and clippy flags all
  three without their allow.
  `crates/vault/tests/identity_proptest.rs` loses its allow: clippy passes
  without it.
- **H4.** `crates/vault/Cargo.toml` drops the `futures` dev-dependency, a
  duplicate of the normal one. The self dev-dependency stays. The audit called
  it redundant, but without it `cargo test -p inkra-vault` alone fails to
  compile (`unresolved import inkra_vault::mem_fs`). In `cargo test --workspace`
  `app` and `index` enable `test-support` already, which hides the need.
- **H5.** `check.sh` lists no crate. `cargo fmt -- --check` formats the
  workspace members: its file set equals the old `-p` list's (`cargo fmt -v`),
  and no file under `vendor/`. The gpui check runs one
  `cargo tree --workspace --exclude inkra-app` with the same flags and the same
  here-string. On a match it prints `cargo tree -i gpui` and exits 1. A
  `cargo tree` failure trips `set -e` at the assignment, so the check fails
  closed.
- `CLAUDE.md` drops the rule that a new member joins two lists by hand.

## Deviations from Zed

1. **Private fields.** Zed's offsets have a `pub` field: `MultiBufferOffset`,
   `BufferOffset` (`multi_buffer/src/multi_buffer.rs:226`, `:303`) and
   `OffsetUtf16` (`rope/src/offset_utf16.rs:4`). Inkra makes the field private,
   because the audit found a `pub` field to be the hole that let a bare `usize`
   pass as an offset.
2. **Fewer operators.** Zed also has `AddAssign`, `SubAssign` and
   `saturating_sub` (`multi_buffer.rs:415-470`). Inkra adds only the three
   operators that existing code needs. It adds no `AddAssign`, `SubAssign`,
   `From<usize>` or `Into<usize>`.
3. **One conversion site.** Zed wraps the protocol's `usize` at each use in
   `editor/src/input.rs` (`text_for_range` builds
   `MultiBufferOffsetUtf16(OffsetUtf16(..))` inline). Inkra converts in two
   named functions, because both hosts share one `TextInput`.
4. **A closure guard, not a depth counter.** Zed's `History` counts
   `transaction_depth` in `start_transaction` and `end_transaction`
   (`text/src/text.rs:238-275`), so nested editor operations join the
   outermost transaction. A note app has no nested editor operation that needs
   the counter. Inkra hands the closure a `Txn` instead, and nesting does not
   compile.
5. **An opaque stamp, not a vector clock.** Zed's `version()` is a
   `clock::Global` (`text/src/text.rs:829`) with a partial order, for
   concurrent replicas. `Buffer` has one writer, so a `Version` compares only
   for equality.
6. **One confirm per picker.** Zed's `confirm_on_update` is an `Option<bool>`
   beside the picker's other state (`picker/src/picker.rs:133`), and nothing
   stops a second confirm. Inkra's `Phase` ends in `Confirmed`, because a
   picker dismisses on its first confirm.

## Non-goals

- No change of behaviour or pixels, except the one decided in S4: the picker confirms at most once.
- No new offset type, and no offset type for lengths.
- No operators on `DisplayOffset` until code does arithmetic on it.
