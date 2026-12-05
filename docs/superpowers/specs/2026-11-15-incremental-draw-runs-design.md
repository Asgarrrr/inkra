# Incremental layout: rebuild only the lines an edit changes

Status: **built 2026-11-16**, S0 to S4. Proposed 2026-11-15, amended after red-team review the same day.
Builds on the perf batch (`2026-11-02-perf-batch-design.md`, S2 and S3 carry
shapes), soft wrap (`2026-09-23-soft-wrap-design.md`, D2 and D6), the
decoration layer (`2026-11-13-decoration-layer-design.md`, D7 and D11) and
code highlighting (`2026-11-14-code-highlighting-design.md`). Read their
decisions first.

## Why

An audit proposed building draw runs only for changed lines. It claimed a
gain of about 2 ms and 10–16 MB per keystroke on a 500 KB note. The
measurement below shows a larger and different cost.

- `shape_document` costs 17–22 ms per keystroke at 500 KB, and allocates
  129–238 MB.
- A reshape with identical inputs costs the same. So CoreText is not the
  cost: one `shape_text` call runs per keystroke. The O(lines) loop is.
- Runs are about 30 % of that loop. Display lines, prefixes, rows and the
  collect of 3144-byte `LineLayout`s make up the rest.

So building runs for changed lines only is not enough. The fix is to carry
the whole layout of every unchanged line, and to rebuild only dirty lines.

## Measured baseline

Method. A throwaway `#[ignore]` test ran on a copy of `main` (`git archive`),
in release, on an Apple M5 Pro with rustc 1.98.1. It used the real CoreText
system through `gpui_apple::AppleTextSystem`, since
`gpui_platform::current_platform` panics off the main thread. Settings: wrap
700 px, margin 76 px, the built-in dark theme. The test landed highlight marks
as `open_chunks` would, then typed 41 times. Each keystroke inserted `x` at an
advancing offset, then ran the parse, `catch_up` + `batch` + `publish` as the
listener does, and `shape_document(Some(previous))`. Tables give medians.
A counting global allocator summed the bytes requested by each `alloc` and
`realloc`. That is churn, not live memory. Ranges span three runs.

Notes:

- *1000 blocks*: `# Title`, then 1000 × (a prose section with a heading,
  emphasis, links, a quote, a list, a task, and a Rust block cut from
  `highlight/benches/fixtures/rust-5000.txt`). 528,389 B, 19,399 lines.
- *One block*: about 200 KB of the same prose, then one 300 KB Rust block.
  500,099 B, 15,454 lines.

Per keystroke:

| Case | Parse | Highlight | `shape_document` | Same inputs | Requested |
|---|---|---|---|---|---|
| 1000 blocks, colours, type in prose | 1.92–2.04 ms | 5–7 µs | 20.2–21.9 ms | 19.8–21.7 ms | 238 MB, 153,701 allocs |
| 1000 blocks, no colours | 1.93–2.04 ms | 0–1 µs | 16.4–17.6 ms | 16.5–17.6 ms | 227 MB, 120,478 allocs |
| One block, colours, type in prose | 1.39–1.43 ms | 2 µs | 17.4 ms | 16.8–19.1 ms | 129 MB, 134,081 allocs |
| One block, colours, type in block | 1.39–1.41 ms | 2.19–2.26 ms | 17.0–17.1 ms | 16.6–16.8 ms | 129 MB, 134,064 allocs |

Parts, measured alone on the final state of each note:

| Part | Colours | No colours |
|---|---|---|
| `Drawn::colors_in` over every line | 927–940 µs | 111–118 µs |
| `line_runs` over every line (`colors_in` included) | 5.8–6.4 ms | 2.4–2.6 ms |
| `runs == runs` over every line | 0.67–0.85 ms | 0.28–0.35 ms |
| Collect N items of 3144 B through a map | 2.8–4.9 ms | — |
| Same collect at 192 B | 0.07–0.36 ms | — |
| Collect N placed records of 32 B, with an `Rc` clone each | 14–20 µs | — |
| Parse diff, common prefix and shifted suffix over the five vectors | 44–75 µs | — |
| Opening from scratch, `shape_document(None)` | 105–157 ms | 28–29 ms |

The two opening figures are low because both notes repeat their lines. gpui's
line cache returns a line already shaped in the same frame, so most lines were
never shaped. A bind of a real note costs far more ("Alternative considered",
the bind).

Runs per note: 50,400 → 99,412 with colours (1000 blocks), 36,473 → 102,103
(one block). Sizes: `TextRun` 144 B, `LineLayout` 3144 B, `Option<Prefix>`
3024 B, `ShapedLine` 2984 B, `DisplayLine` 40 B, `Row` 24 B. `ShapedLine`
holds `SmallVec<[DecorationRun; 32]>` inline (`gpui/src/text_system/line.rs:43`).
`Prefix` holds it inline in `Hanging` and `GutterLayout`.

About 8–11 ms of the loop stays unattributed: display lines, prefixes,
`rows`, the shown `String`, labels, blocks and bars. This design skips all of
them for clean lines, so their exact split does not change it.

The audit's claims, checked:

| Claim | Measured | Verdict |
|---|---|---|
| Parse 1.29 ms | 1.39–2.04 ms | Roughly right |
| Highlight 5 µs | 2–7 µs in prose; 2.2 ms typing in the 300 KB block | Right for prose only |
| Draw all lines 0.89 ms | `colors_in` alone is 0.93 ms; the whole loop is 17–22 ms | Wrong scope |
| Total 2.2 ms and 4.1 ms | 19.5–24 ms | Wrong by 5–10× |
| `colors_in` 908–1184 µs | 927–940 µs | Right |
| Runs 37.8k → 103.8k, 144 B each | 36.5k → 102.1k; 144 B | Right |
| 10–16 MB churn | Runs alone: 14–15 MB. Total: 129–238 MB | Runs right; total wrong |

The perf batch measured 11–13 ms end to end at 500 KB on another note, before
the syntax layer. The two are not comparable. The S0 bench reproduces both
notes in the repo.

## Terms

- **Dirty line**: a line whose `LineLayout` may differ from the previous one.
  It is rebuilt.
- **Clean line**: any other line. Its layout is carried and only placed.
- **Placement**: a line's `start`, `top`, `first_row` and `block`. It is the
  only data that changes on a clean line when lines above it change.
- **Full rebuild**: every line is dirty. It is today's path.

## Design

### D1. The unit is the line, and a clean line carries its whole layout

Runs are 30 % of the per-line work, so carrying only runs leaves about 12 ms.
A clean line therefore carries its shape, display line, rows, prefix and
label. Its runs are not rebuilt or compared, and `colors_in` is not called
for it. A dirty line runs today's per-line code unchanged.

### D2. Every line stays shaped; runs exist for dirty lines only

A frame needs every line's row count. The measured height, `top_for_row`,
`row_for_y` and the scroll clamp read all lines (soft-wrap D2). A row count
needs a shape built from styled runs: heading sizes, bold and conceals change
glyph widths. So runs cannot exist for drawn lines only. They are built for
dirty lines, and a carried line keeps the shape its runs produced. The open
risk the audit flagged, soft wrap, is closed this way: a shape is carried only
when its line is clean, and the wrap inputs are part of what makes it dirty
(D5). Shaping visible rows only is the alternative; see "Alternative
considered".

### D3. Lines become line-relative and shared

`DocumentLayout.lines` becomes `Vec<Placed>`:

```rust
struct Placed {
    start: ByteOffset,
    top: Pixels,
    first_row: usize,
    /// The index in `code_blocks` of the block holding this line.
    block: Option<usize>,
    line: Rc<LineLayout>,
}
```

A carried `LineLayout` must hold nothing that a change above it can move.
Every field of today's `LineLayout` (`editor/layout/mod.rs`), audited:

| Field | Today | After |
|---|---|---|
| `shape` | No offset. `LineShape::new` takes `start` only for a warning | Unchanged |
| `range` | Absolute | A length |
| `display` | Absolute `line` and hidden ranges | Relative to the line (open question 3) |
| `first_row`, `top` | Running sums | Move to `Placed` |
| `rows` | `Row.start` and `Row.caret_end` absolute | Relative |
| `row_height` | No offset | Unchanged |
| `prefix` | `Hanging.range` and `GutterLayout.range` absolute; `GutterLayout.geometry` from the line above | Ranges relative; geometry is cross-line state (D7) |
| `block` | An absolute index into `code_blocks` | Moves to `Placed` |
| `label` (new) | The label shape sits in `BlockLayout.label` | The fence line keeps its label shape, boxed (D7) |

`block` cannot stay in `LineLayout`. A fence typed above shifts every later
index, and `block_scroll`, `scroll_bar` and `block_clip` index `code_blocks`
directly, so a stale index paints with another block's scroll or panics. The
placement pass derives `Placed.block` with a cursor over the new
`code_blocks`, as `line_holder` does today.

Readers go through `Placed`, which adds the start back. All readers are in
`editor/layout/` (about 45 sites in six files). `Placed` is 48 B. The 14–20 µs
collect was measured at 32 B.

The previous layout is an `Rc<DocumentLayout>` shared with the element
(`editor/mod.rs`, `layout_at`). `shape_document` sees it by reference and
cannot move lines out. An `Rc<LineLayout>` is carried by a clone, and shifting
it writes only the `Placed`.

### D4. A prefix's shape moves to the heap

`Hanging.shaped` and `GutterLayout.shaped` become `Option<Box<ShapedLine>>`.
`LineLayout` drops from 3144 B to under 256 B. The collect then drops from
2.8–4.9 ms to under 0.4 ms, and the churn by about 100–200 MB per keystroke.
This holds on its own, before any carry, so it ships first (S0). As built,
the gain is larger: see "As built".

### D5. The dirty set comes from four sources, in new coordinates

`shape_document` takes a sorted, merged list of dirty line ranges in the new
text. It is the union of:

1. **Splices.** `buffer.edits_since(previous.at)`, each grown to whole lines.
2. **The parse.** `inkra_markdown::changed(old, new, splices)` (D6).
3. **Decorations.** `Drawn::changed_since(previous revision, buffer)` (D8).
4. **Selection and composition.** The marker line of each conceal whose
   activity flipped (D9). Also the lines of the old and new marked range.

The marked range changes with no splice. `unmark_text` clears it
(`text_input.rs`, `EntityInputHandler::unmark_text`). A restore drops it
through `TextInput::reset_state`. So the marked lines are a source of their
own, and they ship with the first carry (S1a): without them a carried line
keeps a stale IME underline.

Any source that cannot answer makes the whole note dirty:

- the splice log no longer reaches the mark (256 entries);
- the previous layout was shaped from another buffer;
- the decoration log cannot answer (D8).

The existing `is_shaped_from` clauses still force a full rebuild on a style,
theme, wrap width, margin or `code_block_wrap` change.

**Buffer identity.** An `EditMark` counts from zero in every `Buffer`, and
`Version` does too. A layout from another buffer would find no splices and
carry every line. Production avoids it today only because `TextInput::rebind`
drops `last_layout`. `Buffer` gains a process-unique id from an atomic
counter, read by `Buffer::id`. `Buffer` is not `Clone`, so no two buffers
share one. `DocumentLayout` records the id next to its mark. A mismatch is the
second fallback above.

### D6. The parse diff compares what the layout reads, mapped through the splices

`changed` lives in `inkra-markdown`, which owns `Markdown`. It returns byte
ranges in the new text. It scans each vector by common
prefix, then by common suffix shifted by the net delta. The layout reads this
projection:

| Item | Compared | Lines dirtied when it differs |
|---|---|---|
| `Span` | range, styles | its line |
| `Conceal` | element, marker, replacement | its marker's line |
| `Gutter` | range, quotes, depth | its line, then D7 |
| `Heading` | range, level, marker | all its lines |
| `CodeBlock` | range, language; not `shape` | its fence lines, and the lines whose membership changed |

`changed` comes in two forms.

- **Coarse (S1a).** The items between the common prefix and the common suffix
  are the middle. Prefix items are unshifted and suffix items shifted, so
  every old middle item maps inside the new middle region. That region is
  dirty, grown to whole lines. Typing in prose dirties the spliced line and
  its neighbours. Typing inside a code block dirties the whole block, since
  its `CodeBlock` range changed.
- **Mapped (S2).** It maps each middle item through the splices. A splice
  strictly inside an item grows it, as `map_chunk` does. A mapped item equal
  to its new counterpart is clean. Typing in a 300 KB block then dirties one
  line.

`CodeBlock.shape` changes on every edit inside the block: it fingerprints the
content line ranges. The layout never reads it, so comparing it would dirty all
7,000 lines of the 300 KB block on each keystroke. A new or removed block
dirties all its lines. So typing a fence restyles every line after it, which
is correct.

The mapped form needs to map an offset through splices. Two crates need it, so
it goes in `inkra-text` beside `Splice`. No public helper exists today: only
`Diff::map` and the private `map_mark` in `inkra-editor` (`layer.rs`,
`Layer::shift` → `map_chunk` → `map_mark`).

### D7. Cross-line state runs until it stops feeding forward

The loop has three cross-line dependencies.

- **`GutterCarry`.** A lazy quote line takes its geometry from the last line
  with all its `>` (`2026-09-30-markdown-blocks-design.md`, D3).
  `GutterCarry::layout` measures only a line with `quotes.len() == depth`.
  Every other gutter line keeps the carried geometry, partly lazy lines
  included, and the full pass never resets it on a line with no gutter.
  - **Stop.** After a dirty run, the rebuild continues while the next line has
    a gutter with `quotes.len() < depth`. It stops at a line with no gutter or
    with `quotes.len() == depth`; the latter measures afresh. `Gutter.range`
    is empty only on a fully lazy line, so it is not the test.
  - **Seed.** A dirty run's carry starts from the geometry of the nearest line
    above with a gutter, at any distance, not from `Geometry::default()`. The
    forward walk keeps the last gutter geometry it passes, carried lines
    included. The rule relies on a parser property: a line with no gutter
    closes every quote, and a quote's first line holds all its `>`. So no lazy
    line follows a line with no gutter. A debug assertion and the oracle check
    it.
- **`Blocks` and bars.** A block's background, width and maximum scroll read
  every line of the block. The placement pass rebuilds `BlockLayout`s and bars
  over every line from carried data. It reads widths only and shapes nothing.
  The fence line keeps its label shape in its `LineLayout`, so the pass needs
  no `Labels` for clean lines.
- **Placement.** `top`, `first_row` and `block` are running values over every
  line. The placement pass writes them.

The placement pass stays O(lines). It is the floor of this design: a 48-byte
write per line, plus block and bar arithmetic (unmeasured, see Unverified).

### D8. Every decoration bump logs what moved

Today `Entry::bump` moves the entry's revision, and `is_shaped_from` compares
it. With highlighting on (`default_on`), the revision moves on every edit:
`HeardLayer::catch_up` reports a move whenever a non-empty layer trails the
buffer, and `decorations::sync` bumps. A carry that treats any revision change
as "whole note" therefore gains nothing with colours on. So the bump carries
its kind, and S1b ships the log:

```rust
enum Moved {
    /// `catch_up` mapped every mark through the splices; no colour changed off them.
    Shift,
    /// Marks changed colour over this range, at this edit mark.
    Range(EditMark, Range<ByteOffset>),
    /// Anything may have changed.
    Whole,
}
```

`Entry::bump(revisions, moved)` appends `(revision, moved)` to a bounded log.
No site can bump without logging. The four sites:

| Site | Symbol | Logs |
|---|---|---|
| Sync | `decorations::sync`, when a layer's `catch_up` moved | `Shift`; `Whole` when a layer was lost |
| Publish | `decorations::publish`, when the marks changed | `Whole` until S3, then `Range` |
| Switch | `enable` in `decorations/mod.rs`, which `decorations::install` calls, per entry whose layer a switch-off cleared | `Whole` |
| Seed | `decorations::seed`, when a layer's `HeardLayer::land` changed its marks | `Whole`: the marks cover the note |

`HeardLayer::catch_up` returns `Option<Moved>` instead of `bool`, so
`sync` can tell a lost layer from a shift. `Layer::catch_up` already returns
`Lost` and clears its marks.

`Drawn::changed_since(revision, buffer)` walks the log after `revision`.
`Shift` adds nothing. `Range` maps its range forward through
`edits_since(mark)`. It answers `None` on any `Whole`. It also answers `None`
when the log no longer reaches `revision`, or when the entry never held it:
`declare` clears the entries, and a new entry restarts its log.

`Shift` adds no range because of `map_mark` (`layer.rs`). It splits a mark
around a splice and shifts the rest. So a mark changes colour only on bytes the
splice touched, and those lines are already dirty through D5.1. The D10 oracle
checks this claim.

`decorations::publish` bumps only when the marks changed. Typing in prose
publishes nothing new, so prose typing with colours logs one `Shift` and
rebuilds one line from S1b on. Typing in a block publishes a change, which is
`Whole` until S3.

**S3.** `Layer::publish` returns `Result<Option<Range<ByteOffset>>, Lost>`
instead of `Result<bool, Lost>`. `replace` already compares the marks before
and after in each chunk. It now returns the span from the first to the last
differing mark, not the chunk. Typing in a 300 KB block then recolours a few
lines, not the whole block. `HeardLayer::publish` passes the range through,
and the publish site logs `Range`.

### D9. A selection dirties the marker lines of flipped conceals

Every per-line read of the selection goes through `is_active` on the line's
own conceals: the label (`label_text`), the prefix reveal (`line_prefix`) and
the display line (`display_line`), all in `shape.rs`. A conceal is inactive
when its element touches the selection (`inkra_markdown::is_active`). So a
line depends on the selection only through the conceals whose marker it
holds.

The dirty lines are the marker lines of the conceals whose element is in
exactly one of `touched(old)` and `touched(new)`. `is_shaped_from` already
walks both. Nothing else is dirtied, not even the lines of either selection.

- A conceal's `element` can span lines: the fence conceal's element is the
  whole block (`shape.rs`, `label_text`). A caret entering a block therefore
  rebuilds its fence lines, far from the caret.
- A drag that grows the selection by one line flips only the conceals at its
  moving edge. It rebuilds those lines, not every line it covers.
- A caret move that flips no conceal rebuilds nothing.

### D10. Tests

- **Layout oracle**, a `proptest` in `inkra-app` under `#[gpui::test]`. It
  generates a note from a markdown alphabet: fences, quotes with lazy and
  partly lazy lines, ATX and setext headings, emphasis, links, wikilinks and
  tasks. It drives one `Buffer` through random steps, and lays out after each:
  - single inserts, deletes and replaces at char boundaries, newlines and
    backticks included;
  - batches of k edits before one layout: an `apply_diff` with several hunks,
    and undo or redo of a transaction holding several splices;
  - selection moves, drags and caret jumps across fences;
  - setting and clearing marked text, and a restore's `reset_state`;
  - publishes of a fake syntax layer, a layer switch and a seed landing;
  - occasional wrap width, margin, `code_block_wrap` and theme flips. A flip
    is a full rebuild. The oracle checks that the next step carries from it.

  After each step it compares the incremental layout with
  `shape_document(None)`, line by line (placement, rows, display, prefix,
  label, shape text, runs, wrap), plus `row_count`, `height`, bars and
  `code_blocks`. `NoopTextSystem` gives each char a fixed em width scaled by
  font size (`gpui/src/platform.rs:1659`). So wrapping is deterministic and
  follows heading sizes. Commit the `.proptest-regressions` file.
- **`changed`**, a `proptest` in `inkra-markdown`. For random text and splices,
  every line whose projection differs between the mapped old parse and the new
  parse lies inside a returned range. It covers both forms.
- **`publish` range**, a `proptest` in `inkra-editor`. Every mark that differs
  between before and after lies inside the returned range.
- **The `shape()` helper** (`editor/tests/shapes.rs`, also used by
  `code_blocks.rs` and `margin.rs`) builds a fresh `Buffer` per call. With
  buffer identity (D5), a call with `previous` from another buffer is a full
  rebuild. Its tests stay correct. But `a_carried_line_matches_a_fresh_shape`
  would then never exercise a carry. S1a adds a one-buffer form: it applies
  `after` to the same buffer through `inkra_text::diff` and `apply_diff`, as a
  reload does. The tests that pass `previous` move to it:
  `a_carried_line_matches_a_fresh_shape` (its `===` → `---` case is the setext
  restyle) and `a_composition_reshapes_only_its_line`.
- **Counts.** A test counter `line_build_count` beside `line_shape_count`
  counts dirty lines rebuilt. Named `#[gpui::test]`s in `editor/tests/shapes.rs`:
  - `a_keystroke_rebuilds_only_its_line`, with and without colours
  - `a_newline_above_shifts_without_rebuilding`
  - `a_fence_typed_above_moves_every_block_index`
  - `opening_a_fence_rebuilds_every_line_after_it`
  - `a_setext_underline_restyles_the_line_above`
  - `a_lazy_quote_line_follows_its_gutter`
  - `a_changed_gutter_reaches_its_lazy_lines_and_stops`
  - `unmarking_rebuilds_the_marked_line`
  - `a_layout_from_another_buffer_rebuilds_the_whole_note`
  - `an_overflowed_splice_log_rebuilds_the_whole_note`
  - `landing_a_seed_rebuilds_the_whole_note`
  - `switching_a_layer_rebuilds_the_whole_note`
  - `typing_in_a_large_block_rebuilds_one_line`, with and without colours
  - `a_publish_rebuilds_only_the_lines_it_recolours`
  - `moving_the_caret_into_a_block_rebuilds_only_its_fence_lines`
  - `a_drag_rebuilds_only_its_moving_edge`

  The 13 existing `shapes.rs` tests stay green. Two of them move to the
  one-buffer helper, as above. Since D13, `a_composition_reshapes_only_its_line`
  is `a_composition_rebuilds_only_its_line_and_hands_none_to_shape_text`: the marked line
  is dirty (D5.4) and rebuilt, and its underline is paint, so it keeps its shape.

### D11. The bench

`crates/app/benches/layout.rs` uses criterion (a workspace dependency) and
gpui's `bench-support` feature, with `gpui_platform::bench_text_system()`. A
criterion `main` runs on the main thread, which the Mac platform needs. It
builds the 1000-block note above and two one-block notes: about 200 KB of the
same prose, then one Rust block of 100 KiB or 250 KiB, both under
`BLOCK_LIMIT`. It also builds a dense note: 1600 distinct lines of about
390 B, each with 40 hidden ranges, 628 KB. Group `layout/frame` measures one
keystroke's or one caret move's `shape_document`: the 1000 blocks typing in
prose, the dense note typing inside a strong element, and each one-block note
typing in prose, typing in the block, and moving the caret into and out of the
block. Each case runs with and without colours. With colours, a
keystroke lands every pending block before the frame, as if its background
task had landed, and the setup panics on a block left uncoloured. Until the
design audit of 2026-12-05 the one block was 300 KB, over `BLOCK_LIMIT`, so
its coloured cases coloured nothing. Group `layout/quote` types `"`, then `x`,
then `"` at the start of the code of a lone Rust block of 8 KiB or 64 KiB, with
colours, and measures the frame after each key once its colours have landed.
Each quote recolours every line below it, which rebuilds them. Until D13 it
also reshaped them, although no width changes. Group `layout/bind` lays out
7100 of the 1000-block note's sections, about 4.2 MB, from scratch with
colours, as the first frame after a
bind does. gpui shapes a repeated line once a frame, so its lines repeat no
more than a real note's: each prose line ends with its number, and a code line
ends with one space for each earlier pass over the fixture, which adds no
token. Within a pass, code lines repeat as code does. Every
setup but one draws two empty frames, so gpui's line cache holds no shape the
note does not hold when the timing starts, as in the app: since gpui `0c0ff098`
a layout stays cached while anything holds it, and a line shaped two frames ago
that nothing holds is gone. A bind's setup drops the whole layout first, the
one it replaced included, so a bind starts cold. Before 2026-12-05 the bench
window never drew, so every iteration after the first could time cache hits
for the lines it reshaped. Group `layout/walk` is that one: it lays the dense
note out from scratch with colours while every shape hits gpui's line cache, so
it times the walk around the shapes, which a bind's CoreText cost hides. Run it with
`cargo bench -p inkra-app --features bench --bench layout -- --quick`. The
`bench` feature gates `inkra_app::bench`, which reaches the `pub(crate)`
layout as `shot` does. It is a before/after
comparison, not a gate. Each slice records its numbers in an "As built"
section here.

Expected after S4: `shape_document` per keystroke under 0.5 ms (parse diff,
placement pass, a few dirty lines), and under 1 MB requested. That is a gain of
about 17–21 ms and 130–240 MB per keystroke. The parse, 1.4–2 ms, becomes the
largest cost of a keystroke.

Measured after S4 (see "As built"): a keystroke costs 0.38–0.61 ms in a quiet
sitting (S3's table; S4 does not change a keystroke's work) and allocates
1.01–1.32 MB. A caret move into or out of the 300 KB block costs 0.35–0.51 ms
and allocates 1.02 MB. So the one-block cases meet 0.5 ms, the 1000-block note
misses it by about 0.1 ms, and every case allocates slightly over 1 MB. Against
the baseline table, the gain is about 16–21 ms and 128–237 MB per keystroke.

These figures hold only while an edit's dirty set stays small. As built,
`carry` (`layout/dirty.rs`) gives up, and every line is rebuilt, when:

- there is no previous layout, or it was shaped from another buffer. An open
  and a tab switch start from none: `bind` makes a new editor or rebinds the
  group's, and `TextInput::rebind` drops the layout;
- the style, the theme, the wrap width, `code_block_wrap` or the margin
  changed (S1a deviation 4). The wrap width changes on a resize below the
  column cap;
- the splice log no longer reaches the previous layout's mark (256 entries);
- the decoration log cannot answer: a lost layer, a switch or a seed logs
  `Whole`, the log keeps 64 bumps, and a layer behind the buffer has no
  revision (S1b deviation 4).

A structure edit dirties most lines with no fallback. A fence or an unclosed
`<!--` changes how every later line parses. A front matter opener on line one
restyles each line up to the `---` that closes it, as front matter
(`markdown/src/parse/open.rs`, `tag_styles`; the test
`frontmatter_marks_its_fences`). `changed` dirties each line whose items
differ (D6). In each case a line shaped the frame before, with the same text,
font size, font runs and wrap width, hits gpui's line cache. Every other line
costs what it costs in a bind ("Alternative considered", the bind).

### D12. Crate ownership

| Crate | Change |
|---|---|
| `inkra-text` | `Buffer::id`; map an offset through splices, with a bias |
| `inkra-markdown` | `changed(old, new, splices)`, coarse then mapped |
| `inkra-editor` | `HeardLayer::catch_up` reports `Lost`; `Layer::publish` and `HeardLayer::publish` return the recoloured range |
| `inkra-app` | `Placed`, line-relative `LineLayout`, the boxed prefix shape, the dirty set, the carry loop, `Moved` and the decoration log, the bench |

No gpui type goes below `app`. Each new function in `text`, `markdown` and
`editor` takes offsets and returns offsets.

### D13. Colour is painted, never shaped

Added by the design audit of 2026-12-05 (lane S-C). A line's glyphs depend on
its text, fonts, size and wrap width. Its colour, underline and strikethrough
do not, so they stay out of what is shaped.

- `LineShape` holds `wrapped: Arc<WrappedLineLayout>`, the shown text, the
  size, the wrap width and `fonts: Vec<FontRun>`: a length and a `Font` per
  run. No field can hold a colour, and the shape is keyed on these fields
  alone. `LineShape::carry_or_shape` returns a candidate's shape with these
  arguments, else shapes a new one.
- `LineLayout.paint_runs` holds the line's paint runs, gpui `DecorationRun`s:
  colour, underline, strikethrough. `runs::apart` splits `line_runs`' output
  into font runs and paint runs, each with equal neighbours merged.
- A colour-only change still dirties its lines (D5), and a dirty line is
  rebuilt. Its shape is found among the candidates as before, and colour is
  not part of its key, so the dirty set cannot cause a reshape on a colour
  change. A theme change rebuilds every line and reshapes none.
- gpui cuts a font run wherever colour, underline or strikethrough changes
  (`gpui/src/text_system.rs:744-774`), and each run has a fixed cost ("Alternative
  considered", the bind). `LineShape::new` gives every run the same colour, so a
  colour boundary cuts no font run.
- A `WrappedLine` keeps gpui's decoration runs private, so it cannot be
  painted in other colours. At a line's first paint, `rows::cut` cuts its
  glyphs at the wrap boundaries into one `gpui::LineLayout` per row, held in
  `LineShape::row_layouts`. `DocumentLayout::paint` paints each row one row
  below the last with the public `LineLayout::paint`, which takes the paint
  runs. A row keeps the line's byte indices, so the line's paint runs colour
  every row. A line with no wrap paints its unwrapped layout, with no copy.
- After its first paint, a wrapped line holds its glyphs twice: in
  `wrapped.unwrapped_layout`, and copied into its row layouts. Hit testing and
  `rows` read the first; paint reads the second. The copy lives as long as the
  shape.
- Which inline style falls on which side: bold, headings (weight), emphasis
  (italic) and code (family) change the font; colour, links, quotes, markers,
  strikethrough, a done task and the composition underline are paint. No
  style sets a background.
- Prefixes (`show`), list marks and block labels still shape with their
  colour through `shape_line`. They are a few short runs per line, and gpui
  holds them only for two frames.

Kerning and ligatures across a colour boundary in one font now apply, as they
would in plain text: a glyph after a link or a strikethrough can sit up to a
pixel from where it sat.

Known limit: a ligature across a paint boundary paints in one style. In
`[f](x)ire` with a font that joins `fi`, the link's `f` and the plain `i` would
shape into one glyph at the `f`'s index. gpui's `paint_line` skips a paint run
that starts inside a glyph (`gpui/src/text_system/line.rs:646-656`), so the
ligature takes the `f`'s colour, and a paint run on the `i` alone paints
neither its colour nor its underline. Before D13 the colour boundary cut the
font run, and gpui's own `shape_line` does the same (`text_system.rs:871-905`:
a font run ends at any colour, underline or strikethrough change), so the two
letters shaped apart and no ligature formed. The limit is latent today. On
2026-12-05 a probe shaped `afib`, `affb`, `aflb`, `affib`, `a->b`, `a=>b`,
`a!=b`, `a==b` and `awwwb` through CoreText at 18 px, in `.SystemUIFont` and
in Menlo, the body and code fonts. Every case gave one glyph per byte, with the
same glyph ids whether the text was one colour or two
(`target/audit/2026-12-05/colour-apart/ligatures.txt`). A font with default
ligatures, such as a coding font a later setting picks, would show it.

## Slices

Each slice is vertical: it ends with a bench-visible gain, the oracle extended
to its source, and its count tests. Each ends green on `./scripts/check.sh` and
records its bench numbers.

- **S0. Bench and the boxed prefix shape.** Add `benches/layout.rs` (D11) and
  record the baseline. Box the prefix shape (D4). Add a `const` assertion that
  `size_of::<LineLayout>()` stays under 256 B. Acceptance: the bench shows the
  collect saving.
- **S1a. Carry through a prose edit, colours off.**
  - D3: `Placed` with `block`, line-relative `LineLayout` and the label field.
  - The placement pass and the `GutterCarry` rule (D7).
  - `Buffer::id` (D5).
  - The dirty set from splices, the coarse parse diff and the marked lines
    (D5.1, D5.2, D5.4 marked part).
  - The oracle with every step except decorations and selection. Any
    decoration revision change or touched-conceal change is still a full
    rebuild.
  - The one-buffer helper and the count tests for edits and marked text.

  Acceptance: prose typing in the 1000-block note without colours under 1 ms
  of `shape_document`; mutants at zero missed on the coarse `changed`.
- **S1b. Carry with colours on.** `Moved`, the bump at the four sites and the
  log (D8 without S3's range), `HeardLayer::catch_up` returning `Lost`, and
  `Drawn::changed_since`. The oracle gains publishes, a switch and a seed. The
  count tests: a keystroke with colours, landing and switching. Acceptance:
  prose typing in the 1000-block note with colours under 1 ms.
- **S2. The mapped parse diff.** `inkra-text`'s splice mapping and the mapped
  `changed` (D6), with their proptests. The count tests for a large block
  without colours, the setext restyle and fence membership. Acceptance: typing
  in the 300 KB block without colours rebuilds one line and costs under 1 ms;
  mutants at zero missed on both crates.
- **S3. Layer ranges.** The publish range across `inkra-editor` and `app` (D8,
  S3 paragraph), the oracle with ranged publishes, and the publish count tests.
  Start after `layer-compact-marks` merges: it rewrites `layer.rs`. Acceptance:
  typing in the 300 KB block with colours under 1 ms of `shape_document`.
- **S4. Selection.** D9, the oracle with selection moves and drags, and the
  caret and drag count tests. The touched-conceal clause of `is_shaped_from`
  stops forcing a full rebuild. S4 also updates the roadmap's Virtualization
  row with the trigger from "Alternative considered". Acceptance: a caret move
  into a block rebuilds only its fence lines; a one-line drag rebuilds only its
  moving edge.

S1a is the largest slice: about 45 reader sites plus the oracle. If it
overruns one session, it splits by stage, never by layer. First comes the
carry with splices only and the coarse diff answering `None` for any middle
item that reaches outside the spliced lines. Then the coarse region and the
marked lines follow.

## Risks

- **Soft wrap.** A carried shape is valid only if its text, runs, font size
  and wrap match. Text and runs are covered by D5. A wrap width,
  `code_block_wrap` or margin change rebuilds everything. A line's wrap also
  reads its block membership and prefix, and D6 and D7 make those lines dirty.
- **A missed source.** A layout input that D5 does not cover leaves a stale
  line. The oracle is the guard. Any new `LayoutInputs` field must join D5 or
  the full-rebuild clauses. Any new `Entry::bump` call needs a `Moved`, so it
  cannot skip the log.
- **An absolute value left in `LineLayout`.** It would be stale on every
  carried line below a change. D3's audit lists every field. A new field must
  be line-relative or go into `Placed`.
- **Old-to-new line mapping.** A clean new line at `s` maps to the old line at
  `s` minus the net delta before it. A debug assertion checks that both lines
  have the same length.
- **Typing a fence.** It restyles every line after it, so those lines cost
  what they cost in a bind ("Alternative considered", the bind). This is not
  a regression. See the open questions.
- **`layer-compact-marks`.** That branch changes `layer.rs`. S3 rebases on it.
  This spec cites `layer.rs` by symbol for that reason.

## Alternative considered: shape visible rows only

CodeMirror 6 lays out only the viewport. Off-screen lines keep estimated
heights in a height map, which measurement corrects as they scroll into view.
Zed is close: it wraps unstyled text in the background
(`wrap_map.rs`, `WrapMap::flush_edits`) and shapes visible rows only
(`element.rs`, `layout_lines`). Xi's rope science notes discuss the limits of
incremental wrap (part 6; not read for this spec, see Unverified).

What this design leaves as a full rebuild is listed under D11, as built: a
bind, a settings change such as a resize below the column cap, an overflowed
log, a lost, switched or seeded layer, and a structure edit. Above the column
cap a resize changes no wrap width, so it stays cheap.

The viewport alternative bounds every one of these by the screen. It was not
chosen now for three reasons:

- Our row heights depend on styled runs: heading sizes, bold widths and
  conceals. An estimate is wrong for most unmeasured lines, so the element's
  height, `row_for_y`, reveals and link landing (`Reveal::Top`) would jump as
  lines get measured. The editor has no scroll bar; only a code block has one.
- It needs the element to own its vertical scroll. That is the roadmap's
  `TextElement` scroll-anchor row, not built yet.
- It does not remove this design's need: a viewport layout still needs to know
  which visible lines an edit changed. The dirty set carries over unchanged.

It would win when full rebuilds, not keystrokes, are what a user feels. The
roadmap's Virtualization row is this alternative. Its trigger today is "a
profile on a real note showing per-frame shaping costs anything". S4 replaces
it with this: "after incremental layout ships, a profile on a real note shows
a full rebuild above 16 ms on a common gesture (open, theme switch, resize
below the column cap, typing a fence)". The bind below meets it on real notes.

**The bind, measured cold on 2026-12-05.** A bind shapes every distinct line:
`TextInput::rebind` drops the layout, and gpui's line cache keeps a line only
until the frame after it was drawn. The repo's 73 specs, with colours and a
700 px wrap, bind in 1.9–4.2 ms per KB. That is 18 ms at 5 KB, 70 ms at
24 KB, 126 ms at 50 KB and 293 ms at 151 KB. Synthetic notes bind in 180 ms
for 518 KB of plain prose, 4.2 s for 709 KB of dense markdown and about 24 s
at 4.2 MB. A tab switch pays it again. The 28–157 ms at 500 KB this spec
quoted were low because their notes repeat their lines ("Measured baseline").

The cause is a fixed 37–58 µs per font run. gpui's macOS layer makes a new
`CTFont` for every run (`gpui_apple/src/text_system.rs`, `layout_line`), and
CoreText rebuilds that font's shaping data each time: 52–56 % of a bind. gpui
ends a font run at each colour change, so 21–26 % of runs split on colour
alone. Upstream reuses the sized fonts since 2026-12-02 (`0c0ff0988182`); our
pin, `a1f2e21c`, is 375 commits before it. Spike S-J carried the same change:
the specs' bind fell by 71–91 %, 151 KB to 38 ms, with identical glyphs.
Neither that fix nor colour kept apart from glyph shape makes a bind
proportional to the screen (design audit 2026-12-05, R-S-A and S-J).

The walk around the shapes is the rest of a bind. It was quadratic in a line's
markup: `line_runs` mapped each cut through `to_display`, which scans the
line's segments from the start. It now maps a line's cuts in one pass
(`to_display_sorted`). Group `layout/walk`, the dense note with every shape
cached, fell from 21.2 ms (21.1–21.6) to 13.1 ms (12.8–13.2), over four quiet
rounds. A bind barely sees it: `layout/bind` read 3.88–4.06 s before and
3.89–4.01 s after. A keystroke in the dense note stays at 0.90–0.95 ms. The
largest part of the walk left is `rows`, with 16 % of its samples. It maps two
offsets per row back through `to_buffer`, and each call scans the line's
segments from the start.

## Open questions

1. *Keep `LineShape.runs`?* They are compared only for dirty lines now, but they
   stay resident: 14–15 MB at 100k runs. **Recommend** keeping them. The churn
   goes away with S1a, and residency belongs to the memory lead of the
   2026-11-08 bench refresh. Since D13 they are `LineShape.fonts`, one per
   font, and the colours sit in `LineLayout.paint_runs`.
2. *Typing a fence in a large note.* **Recommend** accepting today's cost. If a
   profile shows it, the answer is the viewport alternative above or Zed's
   background rewrap with an interpolated snapshot (`WrapMap::flush_edits`).
   S4's roadmap update covers it.
3. *Make `DisplayLine` line-relative in `inkra-markdown`, or convert in `app`?*
   **Recommend** building it over `0..len` in `app`, since `app` builds one per
   line anyway. Check the other `DisplayLine` users in S1a first.
4. *The parse becomes the floor at 1.4–2 ms.* **Recommend** leaving it out of
   scope. Add a roadmap row, "incremental parse", triggered by the S4 bench.
   Done in S4: the row's trigger is a real-note profile, not the bench.
5. *The oracle's text system.* **Recommend** `NoopTextSystem` for the proptest,
   plus one `#[ignore]` test on CoreText for bold widths.
6. *Where buffer identity lives.* An id on `Buffer`, recorded by
   `DocumentLayout`, or an id inside `EditMark`, so that `edits_since` answers
   `None` for a foreign mark. **Recommend** the id on `Buffer`. `EditMark` is
   `Default` and layers compare it with `edit_mark()`, so changing it reaches
   every layer path for one caller's need.

## Deviations from Zed

1. Every line stays shaped. Zed shapes visible rows only (`element.rs`,
   `layout_lines`) and wraps unstyled text with `LineWrapper`
   (`wrap_map.rs`, `WrapMap::update`). Our wrap depends on styled runs. See
   "Alternative considered".
2. A `Vec<Placed>` is rebuilt per edit in tens of µs. Zed uses a `SumTree` with
   relative summaries, which costs O(log n). At note scale, the vector is
   simpler.
3. One dirty set, from four sources, is built at layout time. Zed composes
   `Patch<WrapRow>`s through a chain of maps (`wrap_map.rs`). We have one
   layout stage.
4. The rebuild is synchronous, with no background rewrap and no interpolation.
   A keystroke dirties a few lines.
5. The parse stays a whole-document pass. Zed reparses incrementally with
   tree-sitter. That is out of scope here (open question 4).

## As built

S0, release, M5 Pro, colours on. The bench times `shape_document(Some(prev))`
alone; the edit, parse and highlight run untimed. `LineLayout` went from
3144 B to 176 B. The allocation count did not change, only the bytes.

| Case | Before | After | Requested before | Requested after |
|---|---|---|---|---|
| 1000 blocks, type in prose | 21.25 ms | 11.87 ms | 238.3 MB | 43.8 MB |
| One block, type in prose | 17.60 ms | 10.18 ms | 128.7 MB | 31.5 MB |
| One block, type in the block | 18.02 ms | 10.09 ms | 128.7 MB | 31.5 MB |

Without colours (`plain`), after the box only. The case was added after the
review, so it has no pre-box figure. Neither lexing nor publishing runs, and
`Drawn` holds an empty layer.

| Case | After | Requested after |
|---|---|---|
| 1000 blocks, type in prose | 7.83 ms | 32.6 MB |
| One block, type in prose | 4.95 ms | 16.5 MB |
| One block, type in the block | 4.91 ms | 16.5 MB |

gpui's `bench-support` turns on criterion's default features (plotters,
rayon), against `docs/tooling.md`; only under the `bench` feature. The
tooling doc records the exception.

S1a, release, M5 Pro, the `plain` cases. Before is draw-s0, after is S1a, both
measured in one sitting.

| Case | Before | After | Requested before | Requested after |
|---|---|---|---|---|
| 1000 blocks, type in prose | 8.95 ms | 0.96 ms | 32.6 MB | 7.5 MB |
| One block, type in prose | 5.83 ms | 0.53 ms | 16.5 MB | 1.0 MB |
| One block, type in the block | 5.65 ms | 2.60 ms | 16.5 MB | 5.6 MB |

Typing in the block rebuilds the whole block: the coarse diff dirties every
line whose `CodeBlock` range changed, until S2. The colours-on cases still
rebuild the whole note on each keystroke, since the decorations revision
moves (S1b): 12.98 ms, 10.69 ms and 10.17 ms after, against 12.82 ms,
11.58 ms and 11.24 ms before.

After review, each block's label is an `Rc<ShapedLine>` shared by its line and
its `BlockLayout`, and `Blocks` sizes its list from the parse. Before, every
layout cloned each label inline, about 3 KB a block, into a list grown from
empty. Before is the table's S1a, after is with the shared label, both measured
in one sitting:

| Case | Before | After | Requested before | Requested after |
|---|---|---|---|---|
| 1000 blocks, type in prose, plain | 0.97 ms | 0.59 ms | 7.46 MB | 1.32 MB |
| One block, type in prose, plain | 0.48 ms | 0.44 ms | 1.03 MB | 1.03 MB |
| One block, type in the block, plain | 2.47 ms | 2.49 ms | 5.59 MB | 5.59 MB |
| 1000 blocks, type in prose, colours | 11.23 ms | 11.28 ms | 39.70 MB | 30.57 MB |
| One block, type in prose, colours | 9.65 ms | 9.99 ms | 29.30 MB | 29.29 MB |
| One block, type in the block, colours | 9.68 ms | 9.63 ms | 29.28 MB | 29.28 MB |

S1a deviations from this spec:

1. `changed(old, new, edit)` takes one `Splice`, the composed splice of every splice since
   the previous layout, and never answers `None`. The coarse form reads only
   the edit's start, the end of the removed bytes and the shift after them,
   and the composed splice gives all three.
2. `Splice::map(offset, bias)` ships in S1a, not S2. The old marked range must
   map into the new text (D5.4), and the composed splice is a `Splice`.
3. `inkra_highlight::dirty` makes the composed splice: it already composes
   the splices. The dirty lines are the composed splice's lines; growing each
   splice separately would give the same lines or fewer, for more code.
4. A margin change rebuilds the whole note, even where `is_shaped_from` keeps
   the layout because no line reads the margin. Carrying across it would need
   the per-line reads that `reads_margin` scans for, for a resize-only gain.
5. The line types moved to `layout/line.rs` and the prefix build to
   `layout/prefix.rs`. `shape.rs` and `mod.rs` would otherwise pass their line
   ceilings.
6. The bench's `Typing` moves `Drawn.revision` when the colours move, as
   `decorations::sync` does. With the revision fixed at 0, a carry would keep
   stale colours and the colours-on cases would time the wrong work.
7. A selection change rebuilds the whole note only when a conceal on a clean
   line flips activity, where S1a said any touched-conceal change does.
   Comparing the touched sets through the composed splice is unsound: an old selection
   inside the removed bytes maps onto the composed splice's edge, and two elements
   collapse into one. A flip on a dirty line costs nothing, since the line is
   rebuilt.
8. A line with no gutter passes no geometry on, which replaces D7's seed. The
   oracle found a lazy line after a line with no gutter: `gutter()` counts only
   spaces before an inner `>`, so `> \t> ` reads as depth 2 with one `>`. The
   seed's parser property is false, its debug assertion fired, and a lazy line
   could read a gutter far above whose rebuild it did not follow. With the
   reset, a lazy line reads only the line above, so D7's stop rule is enough.
   A fresh layout differs from draw-s0's only on such a line below an earlier
   quote, where draw-s0 drew that quote's bars.
9. The count tests live in `editor/tests/carry.rs`, since `shapes.rs` would
   pass 400 lines. The colours variant of the keystroke test is S1b's.

Architecture run 5 replaces deviation 3: `Splice::compose` in `inkra-text`
composes the splices into one, and `inkra_highlight::dirty` is gone. It
derives the removed length from the splices' net length delta, where `carry`
read the old length from the previous layout's last line.

S1b, release, M5 Pro. Before is draw-s1a, after is S1b, both measured in one
sitting. Bytes are gpui's bench report, "allocated bytes per iteration".

| Case | Before | After | Allocated before | Allocated after |
|---|---|---|---|---|
| 1000 blocks, type in prose, colours | 11.29 ms | 0.60 ms | 30.57 MB | 1.32 MB |
| One block, type in prose, colours | 9.84 ms | 0.44 ms | 29.29 MB | 1.03 MB |
| One block, type in the block, colours | 10.09 ms | 7.28 ms | 29.28 MB | 20.58 MB |
| 1000 blocks, type in prose, plain | 0.62 ms | 0.63 ms | 1.32 MB | 1.32 MB |
| One block, type in prose, plain | 0.45 ms | 0.46 ms | 1.03 MB | 1.03 MB |
| One block, type in the block, plain | 2.47 ms | 2.48 ms | 5.59 MB | 5.59 MB |

Typing in the block still rebuilds the whole block, as without colours: the
coarse parse diff dirties it (S2), and so does the publish's range (S3). Its
lines cost more with colours: `colors_in` and about twice the runs.

The decoration log keeps the last 64 bumps. The oracle drives the real
`decorations` module: publishes at any edit mark seen, with cleared ranges and
chunks; seeds; switching the layer on and off; losing the splice log; and a
splice laid out before its `sync`. With the decoration ranges dropped from the
dirty set, the oracle fails within a few cases from an empty regressions file,
three runs out of three. It also checks D8's `Shift` claim on every step.

S1b deviations from this spec:

1. `Moved` and the log, `RevisionLog`, live in `inkra-editor`, not `app` (D12).
   They take offsets and an `EditMark` and return offsets, and need no
   `Window`, so they get `#[test]` and a proptest there. `app`'s `Entry` holds
   one, and `Drawn` reads it.
2. A publish logs `Range` from S1b on, not `Whole` until S3. The range spans
   the publish's cleared ranges and chunks, at its edit mark. `replace` changes
   marks only inside those ranges once mapped, so the span holds every
   recoloured byte. S3 narrows it to the marks that differ. Without it, a
   recolour of one block rebuilds the whole note, and typing in a block with
   colours could not carry.
3. `HeardLayer::publish` returns `Result<bool, Lost>`, like `catch_up`. The
   publish site logs `Whole` for a lost layer and the range for a recolour; a
   `bool` merged the two. S3 still turns the `bool` into the range.
4. `Drawn::revision` is `Option<u64>`: `None` while a layer with marks trails
   the buffer's edit mark. `colors_in` draws no such layer, and the `sync` that
   brings it back logs only a `Shift`. So a layout drawn without its colours
   would carry uncoloured lines after the `sync`, and a layout drawn with them
   would carry coloured lines into a frame that draws none. A `None` on either
   side rebuilds the whole note, and `is_shaped_from` never reuses a layout
   while the inputs hold `None`: two `None`s compare equal, yet another layer
   may have recoloured in between. `EditorView::refresh` syncs before every
   layout, so production never pays it. The oracle fails without it.
5. `sync` logs `Whole` for a lost layer even when it held no marks. A layer
   catches up on every `sync` while it is on, so only a layer switched on after
   more than 256 splices is lost there, once.

S2, release, M5 Pro. Before is draw-s1b, after is S2, both measured in one
sitting. Bytes are gpui's bench report, "allocated bytes per iteration".
`--quick` varies by about 5–15 % between runs. In two earlier rounds,
`one-block-prose/colours` on draw-s1b measured 426–441 µs; the 647.76 µs
below rests on 2 samples.

| Case | Before | After | Allocated before | Allocated after |
|---|---|---|---|---|
| 1000 blocks, type in prose, colours | 0.56 ms | 0.57 ms | 1.32 MB | 1.32 MB |
| One block, type in prose, colours | 0.65 ms | 0.43 ms | 1.03 MB | 1.03 MB |
| One block, type in the block, colours | 6.96 ms | 0.38 ms | 20.58 MB | 2.24 MB |
| 1000 blocks, type in prose, plain | 0.58 ms | 0.60 ms | 1.32 MB | 1.32 MB |
| One block, type in prose, plain | 0.45 ms | 0.46 ms | 1.03 MB | 1.03 MB |
| One block, type in the block, plain | 2.47 ms | 0.38 ms | 5.59 MB | 1.01 MB |

Typing in the block without colours rebuilds one line. With colours, the
per-sample bytes range from 1.08 MB to 20.58 MB. A keystroke whose publish
changes no mark logs only a `Shift` and rebuilds one line. A keystroke whose
publish recolours logs its whole chunk. The 20.58 MB sample equals draw-s1b's
rebuild of the whole block, so the block's lines probably all rebuild there,
until S3 narrows the range. S3 is still needed for that case.

The middle walk pairs items in order. It compares an old item, mapped, with the
next new item. If they differ, it advances the side whose sort key comes first:
`marker.start` for a conceal, `range.start` for every other item. Pairs that
match keep their order, so each clean line keeps its items in order. A range
maps its start with `Bias::Right` and its end with `Bias::Left`, so an edit
strictly inside it grows it, as `map_chunk` does. An unpaired item dirties its
reach. Two blocks with the same mapped start dirty the opening line and the
text between their two ends: only the opening line reads the start and the
language, and every other line reads only whether a block holds it.

The `changed` proptest compares, per line outside the answer, what
`layout/shape.rs` reads. That is the spans, conceals and gutters that start on
the line, plus the heading and block that hold it. Each value is relative to
the line's start, and an item that reaches past the line shows only its part
on the line. A conceal also shows whether its element equals the block's range,
which `label_text` reads. The proptest fails when the tie's membership range is
dropped, or when the walk drops an unpaired item on either side. Parsed text
seldom makes some cases, so synthetic `#[test]`s cover them:

- a heading tie where the old heading reaches further than the new one;
- a code block tie with no conceals, where the old end reaches past the new
  one, which pins the opening line;
- a span over an insertion that keeps its length, which pins the prefix bound;
- a span that lands elsewhere after a deletion, which pins the suffix shift;
- a conceal added before a closing marker whose element starts earlier, which
  pins the conceal's sort key.

The oracle lays its notes out at a 14 px body, off `CODE_BLOCK_TEXT_SIZE`, so a
line that joins or leaves a block changes its shape. Every run below starts
from the committed regressions file. The oracle fails 3 runs out of 3 when an
unpaired old item's reach is not mapped through the edit. It also fails 3 out
of 3 when `flips` does not map the old markers, and when it maps the new
element back by its marker's side, as S1a did. With the tie's membership range
dropped, it fails 6 runs out of 6. At a 16 px body it failed 1 run out of 3.

Two mutants are excluded in `.cargo/mutants.toml` as equivalent. `<=` in
`Carry::was` is one, since no clean line starts at `edit.at`. Deleting the `!`
in `Carry::revealed` is the other, since `flips` then compares the complements
of the same two sets. `deleting_a_revealed_conceal_at_a_line_end_rebuilds_only_its_line`
pins the dirty lookup in `revealed`: a deleted marker maps onto the end of the
dirty line, and that is not a clean line.

The count tests are `typing_in_a_large_block_rebuilds_one_line` (without
colours; the colours form is S3's), `a_setext_underline_restyles_the_line_above`
and `closing_a_block_rebuilds_its_opening_and_the_lines_it_releases`.
`a_fence_typed_above_moves_every_block_index` and
`opening_a_fence_rebuilds_every_line_after_it` shipped in S1a.

S2 deviations from this spec:

1. A selection flip reads each parse's own conceals. It compares the markers
   that each selection reveals on clean lines, the old ones mapped through the
   edit. S1a mapped the new element back by its marker's side (S1a deviation
   7). With the mapped diff, a fence conceal's marker line stays clean while
   its element spans the edit, so that mapping gave a wrong element and could
   underflow. The oracle fails 3 out of 3 with it. Each parse holds the same
   conceals at the same markers on clean lines, so the revealed markers agree
   iff no conceal flips. A selection touches few elements, so the check costs
   what S1a's did. Reading every conceal of both parses cost 30–40 µs per
   keystroke on the 1000-block note.
2. S2 changes no code in `inkra-text` and adds no proptest there.
   `Splice::map` shipped in S1a (S1a deviation 2), and the `transform` unit
   tests cover it.

S3, release, M5 Pro. Before is draw-s2, after is S3, both measured in one
sitting. Bytes are gpui's bench report, "allocated bytes per iteration".

| Case | Before | After | Allocated before | Allocated after |
|---|---|---|---|---|
| 1000 blocks, type in prose, colours | 0.62 ms | 0.61 ms | 1.32 MB | 1.32 MB |
| One block, type in prose, colours | 0.49 ms | 0.46 ms | 1.03 MB | 1.03 MB |
| One block, type in the block, colours | 0.45 ms | 0.40 ms | 2.24 MB | 1.02 MB |
| 1000 blocks, type in prose, plain | 0.60 ms | 0.61 ms | 1.32 MB | 1.32 MB |
| One block, type in prose, plain | 0.48 ms | 0.47 ms | 1.03 MB | 1.03 MB |
| One block, type in the block, plain | 0.40 ms | 0.38 ms | 1.01 MB | 1.01 MB |

Typing in the block with colours: the per-sample bytes ranged from 1.10 MB to
20.58 MB before, and are 1.018 MB in every sample after. A recolouring
keystroke now rebuilds its line, not the whole block.

`replace` compares the marks of each change of a batch, clipped to its mapped
range, before and after, by common prefix and common suffix. Its answer runs
from the first to the last mark left between them, on either side. `publish`
returns the span of these answers. The batch's answer can hold a mark that a
later change of the batch put back: each change is compared alone. Before S3,
`replace` stopped comparing after the first change of a batch; it now compares
every change, which costs one more collect of the change's marks inside
`publish`, outside `shape_document`. The range is in the text at the buffer's
edit mark, where the layer stands after `publish` catches it up, so both
publish sites log `Moved::Range` at that mark, not at the publish's `at`. The
oracle fails 3 runs out of 3 when the sites log at `at`.

Two marks of one style that touch count as differing from the one mark they
equal, so a range can hold bytes whose colour did not change. That is safe and
rare: only a deletion between two marks makes them touch.

The oracle gains a recolour: one held chunk published again at the buffer's
edit mark, with one of its marks in the next colour. Every run below starts
from the committed regressions file. It fails 3 runs out of 3 when the range
stops at the end of the first differing mark, and when the range starts at the
first differing mark of the old list only.

The `inkra-editor` proptests check two properties. Every byte whose style
changed lies inside the range, for a removal or a chunk, late or not. And for
a publish at the buffer's edit mark, the range runs from the first to the last
mark inside the chunk that is in one list and not the other. That second
property fails when the range widens to the chunk. A batch answers the span of
its changes published one at a time.

S3 deviations from this spec:

1. `typing_in_a_large_block_rebuilds_one_line` with colours is
   `typing_in_a_large_block_with_colours_rebuilds_one_line` in
   `shell/tests/highlighting.rs`, not in `editor/tests/carry.rs`. It needs the
   real syntax layer and its listener, which only a shell with the
   highlighting catalog runs.
2. `a_publish_rebuilds_only_the_lines_it_recolours` replaces S1b's
   `a_recolour_of_one_block_rebuilds_only_its_lines`. That test published one
   mark on a block's fence and counted the block's three lines; with S3 the
   fence's line alone rebuilds. The new test recolours two lines of a
   five-line block in one chunk and counts two.

S4, release, M5 Pro. Before is the bench commit on draw-s3's logic, after is
S4, in two rounds in one sitting: before then after, then after then before.
Bytes are gpui's bench report, "allocated bytes per iteration". Other builds
ran on the machine, at a load average of 16–18. The keystroke times therefore
swing by 10–40 % between rounds, in both directions, against S3's quiet table.

| Case | Before | After | Allocated before | Allocated after |
|---|---|---|---|---|
| 1000 blocks, type in prose, colours | 0.88, 1.12 ms | 0.96, 1.04 ms | 1.32 MB | 1.32 MB |
| One block, type in prose, colours | 0.78, 0.68 ms | 0.66, 0.56 ms | 1.03 MB | 1.03 MB |
| One block, type in the block, colours | 0.62, 0.59 ms | 0.67, 0.55 ms | 1.02 MB | 1.02 MB |
| One block, caret in and out of the block, colours | 11.78, 11.81 ms | 0.41, 0.35 ms | 29.28 MB | 1.02 MB |
| 1000 blocks, type in prose, plain | 0.99, 0.80 ms | 1.00, 0.95 ms | 1.32 MB | 1.32 MB |
| One block, type in prose, plain | 0.67, 0.67 ms | 0.67, 0.75 ms | 1.03 MB | 1.03 MB |
| One block, type in the block, plain | 0.64, 0.46 ms | 0.90, 0.52 ms | 1.01 MB | 1.01 MB |
| One block, caret in and out of the block, plain | 6.51, 6.38 ms | 0.39, 0.51 ms | 14.28 MB | 1.02 MB |

The six keystroke cases allocate the same bytes before and after, and S4 adds
no work to a keystroke whose selection flips nothing: the revealed markers were
walked before too. Their times show no direction that both rounds share. The
caret case rebuilt the whole note before, and now rebuilds the block's two
fence lines.

`flipped` walks the markers each selection reveals on clean lines, the old ones
mapped through the edit. Both walks are sorted, so one merge gives the markers
revealed on one side only. Their lines join the dirty set after the other
sources merge, since a flip on a dirty line needs nothing more. The equivalent
mutant on `revealed`'s `!` stays excluded: the symmetric difference of the two
complements is the same difference.

The oracle gains a caret step and a drag step. A drag holds the selection's
start and moves its end. Every run below starts from the committed regressions
file, which gains one case: a caret leaving a quote marker. The oracle fails
3 runs out of 3 with each of these bugs:

- the markers revealed only by the old selection are not dirtied;
- the markers revealed only by the new selection are not dirtied;
- the lines of both selections are dirtied instead of the flipped markers' lines;
- the old markers are not mapped through the edit;
- the flipped lines join the dirty set unsorted.

Dirtying the markers that both selections reveal fails it too, through the
check that a second layout with the same inputs builds no line.

The count tests are `moving_the_caret_into_a_block_rebuilds_only_its_fence_lines`,
which also moves the caret back out, `a_drag_rebuilds_only_its_moving_edge`,
which grows the drag by one line and shrinks it back, and
`a_caret_move_that_flips_no_conceal_rebuilds_nothing`.

S4 deviations from this spec:

1. `is_shaped_from` is unchanged. Its touched clause decides only whether a
   layout is reused whole. The full rebuild on a flip was `carry`'s since S1a
   (S1a deviation 7), and S4 removes it there. When the clause fails,
   `shape_document` now carries every line the selection leaves unflipped.
2. The bench gains a fourth case, `one-block-caret`, with and without colours.
   Its caret moves between the prose at 20 % of the one-block note and the
   block at 70 %, so each iteration enters or leaves the block. Like the other
   cases, it times `shape_document` alone, not `is_shaped_from`.
3. S2's `a_conceal_below_an_edit_that_the_caret_leaves_rebuilds_the_whole_note`
   becomes `a_conceal_below_an_edit_that_the_caret_leaves_rebuilds_its_line`.
   It counts the edited line and the conceal's line, 2, not the whole note.

Deviations after S4, from architecture run 5:

1. `HeardLayer::catch_up` returns `Option<Moved>`, not `Result<bool, Lost>`
   (D8): `None`, `Shift`, or `Whole` when the layer was lost.
   `HeardLayer::publish` returns `Option<Moved>` too: `None` when no mark
   changed, `Range` at the buffer's edit mark, or `Whole` when the layer was
   lost. The sites bump what they get, and `sync` still lets `Whole` win over
   `Shift`.
2. The layout bench is `frame`, group `layout/frame`, not `keystroke`: it
   measures caret moves too. Criterion baselines saved under
   `layout/keystroke` no longer compare.

Bench baseline of the design audit, 2026-12-05, with cold shapes (D11):
`cargo bench -p inkra-app --features bench --bench layout -- 'one-block|quote|bind'`,
three runs on a machine shared with other builds (load 4–7). Each cell gives
the median of the three runs, then low–high. A run marked * was far off the
other two.

| Case | Colours | No colours |
|---|---|---|
| 100 KiB block, type in prose | 335 us, 332–338 | 338 us, 335–626* |
| 100 KiB block, type in the block | 272 us, 270–276 | 227 us, 225–268* |
| 100 KiB block, caret into or out of it | 185 us, 185–186 | 185 us, 184–187 |
| 250 KiB block, type in prose | 438 us, 432–476 | 426 us, 424–437 |
| 250 KiB block, type in the block | 418 us, 394–654* | 319 us, 317–326 |
| 250 KiB block, caret into or out of it | 272 us, 271–298 | 269 us, 269–273 |

Group `layout/quote`, with colours:

| Key | 8 KiB block | 64 KiB block |
|---|---|---|
| `"`, opens a string to the block's end | 1.55 ms, 1.54–1.57 | 7.96 ms, 7.90–8.02 |
| `x`, inside it | 13.9 us, 13.8–14.0 | 65.0 us, 64.4–71.0 |
| `"`, closes it | 5.21 ms, 5.17–5.25 | 33.6 ms, 33.4–33.6 |

Group `layout/bind`, 4.2 MB with colours, its code lines made distinct by
trailing spaces: 2.71 s, 2.55–2.73. The same session measured the earlier
note, with a number ending every line, code lines included, at 2.71 s,
2.69–2.74: the number's token and run cost nothing measurable. While the bench
window never drew, the same cases read 0.14–0.15 ms for the 8 KiB opening
quote and 2.1–2.3 ms for the 64 KiB closing one. A bind of 8000 sections whose
lines repeat read 117–124 ms warm, also with a window that never drew, and
204–217 ms cold in a one-off measure no committed case reproduces.

D13, 2026-12-05: the base and D13 bench binaries run in turn, three times each,
under load 4–28 from other builds. Each cell gives the median, then low–high.

| Case | Base | D13 |
|---|---|---|
| 8 KiB block, `"` opens | 2.37 ms, 2.36–2.38 | 178 us, 176–180 |
| 8 KiB block, `"` closes | 8.01 ms, 7.97–8.02 | 305 us, 304–306 |
| 64 KiB block, `"` opens | 12.09 ms, 12.07–12.22 | 1.28 ms, 1.27–1.29 |
| 64 KiB block, `"` closes | 51.63 ms, 51.32–52.85 | 2.38 ms, 2.33–2.82 |
| bind, 4.2 MB with colours | 3.88 s, 3.87–3.89 | 2.49 s, 2.46–2.80 |

In a second round of `layout/frame`, every D13 median but one sits 7–25 %
below its base median. Typing in the 100 KiB block without colours reads 3 %
slower, inside its 10 % spread, and read 4 % faster in the first round.

## Unverified

- The cost of the placement pass's block and bar arithmetic, alone: the bench
  measures it only inside a whole `shape_document`. The placed collect was
  measured at 32 B, not 48 B.
- The number of `DisplayLine` users outside `editor/layout/` (open question 3).
- The split of the 8–11 ms not attributed above.
- That `catch_up` never changes colour off a spliced line (D8). This comes
  from reading `map_mark`; the oracle checks it.
- The content of Xi's rope science part 6, cited from the review, not read.
