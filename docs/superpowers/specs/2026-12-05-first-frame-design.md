# The first frame shapes one screen

Status: **proposed 2026-12-05**; F1 built 2026-12-06 (As built), F2 to F4 not built. Red-teamed twice (`R-FIRST-FRAME.md`,
`R-FIRST-FRAME-2.md`), revised with spikes S-A4, S-A5 and S-A6.
From the design audit of 2026-12-05: spikes S-A, S-A2 to S-A6, the reviews R-S-A and
R-FIRST-FRAME, the lane R-MD-DISPLAY and the trial gpui bump. Their reports are untracked, in the
main checkout's `target/audit/2026-12-05/verdicts/` (`S-A2.md` to `S-A6.md`, `R-S-A.md`,
`R-FIRST-FRAME.md`, `R-MD-DISPLAY.md`, `LANES-RUN.md`), `target/audit/2026-12-05/s-a4/`,
`target/audit/2026-12-05/s-a6/` and `target/audit/2026-12-05/gpui-bump-figures.md`. S-A6's
limited fill is on `spike-da-screen-only` at `cdfc86bd`. "Spike" names below are on branch
`spike-da-first-frame` (`crates/app/src/editor/layout/widths.rs`,
`crates/app/src/editor/layout/shape/first.rs`, `crates/app/src/bench/preload.rs`) or on
`spike-da-screen-only` at `e2c98d98` (the same `widths.rs`, `crates/app/src/bench/screen.rs`,
`crates/app/src/bench/long.rs`). Reference only.

Builds on, and read first:

- `2026-11-15-incremental-draw-runs-design.md`: `Placed`, `LineLayout`, the dirty set, the oracle.
- `2026-09-29-editor-geometry-design.md`: `Viewport`, `TopLine`, `CaretRows`, `hit_test`.
- `2026-09-23-soft-wrap-design.md`: rows, the wrap rule, the caret at a wrap.
- `2026-09-29-tabs-design.md`, As built (S0): the reveal in prepaint, `ParkedTop`.
- `2026-11-07-code-block-scroll-design.md`: `content_x`, `x_on_row`, the block's widest line.

## Why

Today a note's first frame shapes every line of it. The measure closure needs the document's
height, and a frame reads every line's rows for `top_for_row`, `row_for_y` and the end clamp
(draw spec D2).

- A full bind costs 0.38 ms per KB with gpui `0c0ff098` (measured, S-A2). 16 ms is gone at
  about 43 KB. A 4.2 MB note binds in 2.71 s cold (measured, draw spec As built, 2026-12-05).
- On today's pinned gpui (`a1f2e21c`), each font run costs 37–58 µs (measured). Every full
  rebuild pays it: open, theme, resize below the column cap, margin, a typed fence, a seed.
- gpui's `LineLayoutCache::finish_frame` walks every layout the editor holds, each frame
  (`keep_held_layouts`). The editor holds one `WrappedLine` per line. At 4.2 MB that walk is
  14.0 → 276 µs per frame after the bump (measured, `gpui-bump-figures.md`).

Zed shapes the rows a frame shows, one by one, and holds nothing else (`layout_lines`,
`vendor/zed-reference/crates/editor/src/element.rs`). This spec does the same for a note.

## What the spikes measured

All on an Apple M5 Pro, release, gpui `0c0ff098` unless marked pinned.

| Figure | Value | Kind |
|---|---|---|
| First frame, worst spec of 73, estimate included | 7.43 ms | measured |
| First frame, dense 4 MB / plain 4 MB | 5.59 / 3.04 ms | measured |
| A landing, median over the specs | 0.86 ms | measured |
| Weighted height estimate at 4 MB | 2.3 ms, within 2.1 % (specs), 0.3 % (dense) | measured |
| Rows from width tables over 2 px past the shaped width | 0 of about 95k (max +0.08 px) | measured, latin and some CJK |
| Same, Arabic | up to +11.3 px | measured (R-S-A) |
| Exact pass over dense 4 MB in 2 ms slices | 214 ms wall | measured |
| Batched ASCII fill of one face | 0.3 ms | measured |
| A script's fallback font, first meeting per process | 0.2–3.1 ms per script, 19 scripts about 17 ms | measured (S-A3) |
| Preload through the app's own text system | main-thread stall up to 12.2 ms | measured, killed |
| Preload through a second platform text system | main-thread shape max 0.16 ms | measured |
| Script scan, 2.33 MB | 1.38 ms | measured |
| `to_display_sorted` (lane `da-run-cuts`) on the 500 KB walk | 29.5 → 6.3 ms | measured |

S-A2's figures include a height estimate and an exact pass that this spec does not adopt (D1).

S-A4 and S-A5 ran this spec's model: screen lines carried by start, band rows shaped alone. Three
rounds, fresh process each, parse excluded; median [min–max] over rounds.

| Figure (S-A4, S-A5) | Value | Kind |
|---|---|---|
| Carry by start against a build from nothing | 0 of 35,178 frames differ, 78 notes | measured |
| First frame, worst of the 73 specs, cold / warm tables | 4.04 [3.12–7.74] (S-A6, CJK-block batch) / 3.19 ms | measured |
| First frame, dense 4 MB / plain 4 MB, cold | 3.23 / 1.16 ms | measured |
| Scroll frame, 200 wheel deltas of 120 px, specs cold: p99 / max | 0.31 [0.30–0.32] / 2.77 [0.62–7.19] ms (S-A6, CJK-block batch) | measured |
| Scroll frame, dense 4 MB cold: p99 / max | 0.38 / 0.56 ms | measured |
| Rows shaped per frame / lines walked per frame | 2.05 on the specs, 5 at most / 8 at most | measured |
| Memory held, dense 4 MB / plain 4 MB: today → screen only | 300.9 MB → 335 KB / 113.8 MB → 198 KB | measured |
| A carry with no edit, dense 4 MB | 0.68 ms, 97 % of it the conceal scan of `flipped` | measured |
| CJK 500 KB, first frame cold, first Han font load included | 24.10 [22.00–42.36] ms | measured |
| Same, font loaded: per-character fill / CJK-block batch (S-A6) / warm | 11.26 / 5.35 [5.23–5.40] / 2.17 ms | measured |
| Arabic 100 KB, first frame cold / warm | 31.04 / 17.14 ms; about 14 ms is CoreText shaping one screen | measured |
| Batch of every non-ASCII character, width error: CJK / Arabic / 61 spec characters | 0.0013 / 43.7 / 43.3 px | measured |

S-A6 compared each batched character's width with its width alone, over the specs, S-A's corpora,
`cjk`, `arabic` and a probe of 22 scripts. It then timed the batch limited to the CJK, Kana and
Hangul blocks: worst landing, three rounds under the machine-wide lock, load 4.9–7.9.

| Figure (S-A6) | Value | Kind |
|---|---|---|
| D8's first property split (R, AL, joining fill alone): characters off by more than 0.5 px | 29: 13 `Bidi_Class` AN, 3 lone marks, 13 batched after U+202B or U+202E | measured |
| A widened property split (below, D8): batched rows off by more than 0.5 px | 0 of 22,260 | measured |
| Graphemes of several characters, batched whole: rows off | 126 of 577 | measured |
| The 61 spec characters of S-A4 | 12 Hebrew or Arabic; U+0E44 −10.70 px, only beside them; 48 within 0.5 px | measured |
| CJK-block batch, first frame, CJK 500 KB / specs, worst landing | 5.35 [5.23–5.40] / 4.04 [3.12–7.74] ms | measured |
| CJK-block batch, specs scroll max | 2.77 [0.62–7.19] ms | measured |
| Wrapped lines at a 769 px column that break at another word than gpui's | 137 of 2,411; no row overflows (widest −0.11 px) | measured |
| A key mid-line, 200 KB prose line: whole-line re-walk / incremental rewrap | 12.28 / 3.18 ms median (4.53 max); 2.81 ms of it the style walk | measured |
| A key mid-line, 4 MB JSON as prose: whole-line / incremental rewrap | 150.8 / 1.97 ms median (2.45 max) | measured |
| A key mid-line, 4 MB fenced JSON: whole row / x window from the line start / indexed x window | 123.2 / 84.5 / 0.34 ms median (1.74 max) | measured |
| The x index of a 4 MB line, built once | 70.3 [69.8–70.6] ms | measured |
| A 1 MB fenced line entering the band, with the x window | 17.6 [17.2–17.8] ms, all of it D10's reach scan | measured |
| Caret x as one `f32` sum over a 2 MB prefix, against the indexed x | 448–466 px apart | measured |
| Incremental rewrap against a whole-line wrap | 0 mismatches over 150 keys per case | measured |

## Terms

- **Screen lines**: the consecutive whole lines one layout holds. They cover the viewport, plus
  one line above and one below for the paint overhang.
- **Band**: the rows of the screen lines whose box meets the viewport, plus one row on each side.
  Only band rows are shaped and held.
- **Top line**: `TopLine { offset, below }`, the existing type. `offset` is the start of the row
  at the viewport's top; `below` is how far the viewport's top sits below that row's top.
- **Live top**: the top line a showing view holds, with its offset kept as a buffer `Anchor`.
- **Walk**: the per-line pass `shape_document` runs today (`Build`), started at any line start.
  It yields a line's shown text, runs, metrics, prefix and rows, and shapes nothing but markers.
- **Width tables**: per face, the advance of each character and cluster met so far.
- **Landing**: a scroll whose target is an offset, not a pixel delta.
- **Build**: one call that turns the inputs, the live top and the viewport height into a layout.

## Design

### D1. The layout holds the screen lines and nothing else

A `DocumentLayout` holds the screen lines, exact, walked from the live top. No line outside them
has a height, an estimate or a row in the layout. So no unmeasured line can be read as measured:
it cannot be read at all.

There is no exact pass, no height estimate and no threshold. A note that fits the viewport has
every line on screen. So a small note takes the same path and holds every line, with no `if`.

This is not the model S-A2 proposed. Open question 1 sets the two side by side.

Why it holds: no consumer today needs a line's `y` off the screen (the consumer table below).
The editor draws no vertical scrollbar. The end clamp is computed by walking up from the end
(D6), so it reads exact rows only.

### D2. The live top is the scroll's truth

`TextElement` owns its vertical scroll (roadmap row 24). The `div` loses
`overflow_y_scroll`, `track_scroll` and `restrict_scroll_to_axis`. `TextElement` becomes as tall
as the editor's area and stops using `request_measured_layout`.

- The `div` sets `overflow_hidden`. Its bounds become the content mask, as `overflow_y_scroll`
  makes them today (`editor/mod.rs:373`). The overhang rows paint inside that mask, never over
  the title row or the next split.
- The `div` keeps its horizontal padding. Its vertical padding moves into the element: a
  negative `below` at the top, the end clamp's margin at the bottom (D6).
- `Viewport` holds the live top and the waiting request. `ScrollHandle`, `text_top`,
  `Resolution::moved` and the prepaint shift go.
- The live top's offset is one buffer `Anchor` with `Bias::Left`, as Zed's `ScrollAnchor`
  (`editor/src/scroll.rs:35`). An edit anywhere, from this view or another split, moves it
  with the text.
- The view owns that one slot for as long as it shows one buffer. A scroll re-points the slot in
  place through a new `Buffer::move_anchor(anchor, offset, bias)`; it never takes a new one.
  `Buffer::anchor` pushes a slot and `forget` tombstones it forever, and `shift_anchors` walks
  every slot on every edit (`text/src/buffer/anchors.rs:19,34,65`). A slot per scroll would leak.
- A restore onto the bound buffer (a back step, a tab switch on one note) re-points the slot too.
  Only `open_buffer` onto another buffer and dropping the view forget it. A view takes one slot
  each time it binds a buffer, so tombstones grow with notes opened, not with scrolls or restores.
- `ParkedTop` already is `{ Anchor, below }`. It becomes the live top's type, renamed
  `AnchoredTop`. Parking a view moves it as is; nothing converts.
- `TopLine` stays the plain value: the session file, `view_state`, `capture`, tests.
- `below` lies in `[-padding, row height)`. A negative value exists only on the note's first row.

The other shape maps a plain offset through the layout's `EditMark` at each build, with no slot.
It is not chosen: the splice log holds 256 splices (`text/src/buffer/log.rs:7`). A reload or a
renumbering past that leaves the offset unmapped, and the view would jump.
- Geometry is relative to the top row. No consumer sees a document `y`, so `f32` precision
  never depends on the note's length.

### D3. One build per frame, in prepaint, from the live top

`TextElement::prepaint` knows its bounds. It resolves a waiting request (D5) into a new live top,
then builds. Every walk runs forward, from a known line start to the lines after it. The
cursors (`line_items`, `line_holder`) and `Carry::clean` never step back
(`layout/shape.rs:367-401`, `layout/dirty.rs:108-131`). The build:

1. Finds its start line: the live top's line, then one line above for the overhang. A step up
   finds the previous line start in the text, then asks the carry for that line (D7). Only a
   line the previous layout does not hold is walked alone (`Walker::at`, D9). So a wheel
   moving one row per frame below a 4 MB line carries that line as the overhang each frame.
2. From the start line, walks down once, placing lines, until one whole line lies below the
   viewport's bottom. The lines walked in step 1 are reused, not walked again.
3. If the text ends first, applies the end clamp (D6), which finds a new start line, then
   repeats step 2 from it.
4. In step 2, carries every clean line the previous layout holds (D7). Every other line is
   rebuilt by D4's one rule: from its first changed row, or from row 0 when it has no old rows.
5. Shapes the band rows whose text changed (D4); the others carry their shapes.

The measure closure, `Stash`, `Measured` and `is_shaped_from` go. `EditorView::reshape` builds
against the live top outside a draw. Prepaint reuses that layout when its inputs, live top and
height match: a keystroke whose reveal leaves the top in place builds once. A reveal that moves
the top makes prepaint build again. That second build carries every line it still holds, so it
walks only the lines entering.

### D4. Rows come from width tables, and each band row is shaped alone

A line's rows come from width tables, by `LineWrapper`'s rule widened to one face per run
(spike `wrap_rows`). No line is shaped to find its rows.

- Each band row's slice of the shown text is shaped alone with `shape_line`, its runs cut to the
  row (spike `slice_runs`). It is painted at the row's `x = indent`.
- `Row` becomes `{ start, caret_end }`; `start_x` goes. An `x` on a row is `x_for_index` of
  that row's own shape, plus the indent.
- A row's shape may be wider than its table width. The bound is 2 px for latin and the CJK met
  (measured), 11.3 px for Arabic (measured). The right margin is at least 16 px; Zed accepts
  the same overflow. At a 769 px column no row overflowed (widest −0.11 px, S-A4).
- A line with joining or right-to-left graphemes is measured the same way: rows from tables
  that hold each such character's isolated width (D8), with the 11.3 px bound above. No line is
  shaped whole to find its rows, whatever its script.
- What S-A6 changes for the 11.3 px bound: Arabic and Hebrew now always fill alone (D8), so the
  tables hold the isolated widths R-S-A measured the bound with. No batch error adds to it.
  What it does not change: S-A6 compared one character's widths, not a row's shape with its
  table sum. It gives no new Arabic figure. The bound stays R-S-A's 11.3 px, and the Arabic
  screen stays S-A4's 31.04 ms cold and 17.14 ms warm (Known limit 1).
- Rows break where the tables say. Tables sum advances without kerning, so they overestimate
  SF Pro by a median 0.5–0.7 px per 100 px of row (S-A). A row may break one word earlier than
  gpui's wrap: at a 769 px column, 137 of 2,411 wrapped lines did, moving 156 rows (S-A4).
- A row outside the band is shaped when a consumer asks, and not kept (the consumer table).
- Why per row, not per line: a 50 KB paragraph on screen shapes one screen of rows, not its 700.
  And gpui's frame cache keeps the band's shapes alive only, so `keep_held_layouts` walks
  O(band) each frame. A frame shaped 2.05 rows on the specs and 5 at most (S-A4).

**A line is rebuilt from its first changed row.** This is the one way a line gets rows; a line
with no old rows is the case where the rebuild starts at row 0.

1. **Changed bytes.** A line's changed bytes are the dirty set's ranges (D7) that meet it,
   clipped to it, before `whole_lines` widens them. The dirty set keeps each range as its source
   gives it, and widens a range to whole lines only to find the dirty lines. Its sources are the
   ones `carry` collects today (`layout/dirty.rs:49-78`): the splices, the parse diff's ranges,
   each conceal flip's marker, the old marked range mapped through the edit, the new marked range
   and the recoloured ranges. So a caret moved into a concealed `[[link]]` in a 200 KB line
   changes the bytes of the link's markers, and restarts at the row before the link's row.
2. **Restart row.** The restart row is the row before the one holding the first changed byte:
   an edit can pull a word back onto it. A change in the prefix restarts at row 0.
3. **Restart state.** The walk restarts at the restart row's first byte, the restart byte. No
   byte before it changed, so the old `LineLayout` still describes everything before it:
   - The span cursor starts at the first of the line's spans that ends past the restart byte. Spans
     are sorted, never overlap and never cross a `\n` (`markdown/src/parse.rs:17`), so their
     ends sort too: a binary search on the end finds it. A bold run that opened two rows up
     is kept. `Walker::at`'s search on the start (spike `shape/first.rs:60`) would drop it.
   - The conceal cursor starts the same way, by a binary search on the marker's end. Markers never
     overlap and never cross a `\n` (`parse.rs:19`).
   - The restart byte's shown offset comes from the old `display`.
   - The font size, row height, prefix and label come from the old `LineLayout`. A change to any
     of them is a change in the prefix or at the line's start, which restarts at row 0.
   - The walk splices the line's shown text, display and runs from the restart byte on.
4. **Old rows.** A rebuilt line's old rows are the rows of every old line that holds its bytes,
   each row start mapped through the edit (`Splice::map`). The carry finds them by binary search
   on the old starts, from the old line holding `was(start)` to the last old line starting at or
   before `was(end)`. A row start counts only when its old line had the same wrap width and font
   size as the new line. So `⌫` joining a short line to a 4 MB line realigns against the long
   line's old rows. A paste of `a\nb` mid-line realigns its second line against the first line's
   old rows.
5. **Realign.** The wrap restarts at the restart byte too (spike `wrap_rows_from`). It runs
   forward until it pushes a row start equal to an old row start, past the last changed byte.
   From that point the old rows, shown text, display and runs are kept, shifted by the edit.
6. A line with no old rows has no such point: the walk and the wrap run to the line's end. Such a
   line is one whose bytes the previous layout did not hold: it is entering the screen lines.
7. Only band rows whose bytes changed are shaped again.

The wrap part is measured (S-A5). It matched a whole-line wrap on 150 keys per case. At a 200 KB
prose line a key cost 3.18 ms median and 4.53 ms max, against 12.28 ms re-wrapping the whole
line. At a 4 MB line it cost 2.45 ms max. The spike still walked styles over the whole line: 2.81 ms of
the 3.18 ms. Step 3's restarted style walk is unmeasured; `screen s-long`, case `prose-200K`,
settles it against S-A5's gate of 4 ms. Step 4's realignment across lines is unmeasured too:
F3's new `s-long` cases (Slices) time a join, a split and a caret move into a link.

**An unwrapped row is shaped in its x window.** A code line with `code_block_wrap` off is one row.
Its band row is shaped over the bytes that cover the viewport's width at the block's scroll, not
over the whole line.

- `XIndex`: every 4 KiB of the line's shown text, the byte and its `x` as `f64`. The table pass
  that gives the block's reach (D10) builds it, and `BlockScrolls` keeps it (D10).
- An edit moves the entries after it by its width change: the table sum, new minus old, over
  the grapheme clusters the edit meets, from the start of the cluster holding its first byte
  to the end of the cluster holding its last. A combining mark typed after a character joins
  that character's cluster, so the delta covers the widened cluster, not the mark alone.
- An `x` on the row is the nearest entry's `x` plus a table sum over at most 4 KiB. The window
  is located the same way.
- An `x` counted from a line's start stays `f64` until it is made relative to the viewport;
  only a viewport-relative `x` becomes `Pixels`. At 37.8M px one `f32` step is 4 px, so a
  1–3 px trackpad delta would be lost and the scroll would stall. Every value on the
  horizontal path becomes `f64`:
  - the block's scroll offset, `BlockScroll.x` (`layout/scrolls.rs`), and `block_scroll`;
  - `BlockLayout.max` and the widest line it comes from (`layout/blocks.rs:27`, `:130`);
  - `on_wheel`'s clamp (`block_scroll.rs:121`) and `reveal_block`'s caret and left;
  - `scroll_bar`'s total and offset, before its thumb is placed in `Pixels`;
  - the scroll entries a view state keeps, `ViewState.scrolls` (`view_state.rs:13`).
- Paint and hit test subtract the scroll offset from an entry's `x` in `f64`, then convert. So
  no `Pixels` value holds an `x` beyond a viewport plus 4 KiB of text, and `f32` cannot drift:
  one `f32` sum over a 2 MB prefix was 448–466 px off (S-A5).
- Measured: a key in a 4 MB fenced line costs 0.34 ms median, 1.74 ms max with the index;
  84.5 ms locating the window from the line's start; 123.2 ms shaping the whole row (S-A5).
  The spike's index held `f32` entries; the `f64` entries are unmeasured.
- Wrapped rows need no index: an `x` on a wrapped row comes from that row's own shape.

### D5. Every scroll is a request or a delta, resolved in prepaint

- A wheel event adds its delta to the live top's `below`, through the existing gesture filter
  (`block_scroll.rs`, `on_wheel`), then notifies. The build normalizes `below` before step 1 of
  D3: past the row it steps down a row, below zero it steps up a row. A step up into the line
  above takes that line as D3 step 1 does: from the carry, else walked alone from its start.
- Every landing is a `ScrollTo` request, as today. Prepaint resolves it before the build.
  `Viewport::reveal`'s branch that scrolls at once goes: one path, the request.
- A landing finds a new live top, then the build runs from it. `Top` puts the target row at the
  top. `Center` steps up half the viewport from the target row.
- `Minimal` keeps today's three outcomes (`minimal`, `viewport.rs:337`). A caret row above the
  top margin goes to the top margin: the live top steps up the margin from it. A caret row below
  the bottom margin goes to the bottom margin: the live top steps up the viewport less the margin.
  Otherwise the top stays.
- The side needs no `y` off the screen. A caret outside the screen lines is outside the
  viewport, above when its offset is before the first screen line, below otherwise.
- `Viewport::request`'s rule stays: a reveal replaces a waiting request; a top line fills an
  empty slot.

### D6. The end clamps by walking up from the end

The walk down from the live top may reach the text's end before it fills the viewport. Then the
build steps up from the last line, one line alone at a time, as D3 step 1 does. It moves the live
top until the last row's bottom meets the viewport's bottom less the padding, or the note's start
is reached.

This is today's clamp (`max_offset`), on exact rows. It runs in every build, for every gesture,
so the S-A2 case of a landing 11.2 or 61.8 px past the end cannot arise. `⌘↓` uses it: a
`Minimal` landing on the last row is this walk.

### D7. The dirty set carries lines by start, and an absent line is built

The dirty set (draw spec D5) is unchanged in its sources; the parse diff's gutter reach widens
(D9). Four rules change.

- `Carry::clean` finds the old line by binary search on `was(at)` over the old starts. It
  returns `None` when no old line starts there: the previous layout did not hold that line. The
  cursor `next_old` and its `debug_assert_eq!` go; a mismatch is the absent case, never a
  silent carry of another line. An absent line is rebuilt by D4's rule, against the old rows
  of the old lines that held its bytes (D4 step 4), from row 0 when there are none.
- The dirty set keeps its ranges unwidened, and its lines come from widening them (D4 step 1).
- A whole-note fallback (another buffer, a settings or margin change, a lost splice log) now
  rebuilds the screen lines only. It costs one screen.
- The flips (draw spec D9) are a diff of the conceals the selection reveals, between the
  previous layout's parse and selection and this build's. `revealed` reads every conceal
  (`layout/dirty.rs:177-193`). A build whose parse and selection are the previous layout's has
  no flips, so it computes none. A scroll is such a build. This rule removes the cost S-A4
  measured: a no-edit carry took 0.68 ms on dense 4 MB, 97 % of it the scan of every conceal
  through `is_active`, as `flipped` runs it. The carry without the scan is unmeasured.

A scroll with no edit has an empty dirty set. The old screen lines inside the new screen carry;
the lines entering are walked. `Placed.top` and `first_row` become relative to the first screen
line, so carrying re-places only. `Moved` (draw spec D8) is unchanged.

### D8. Width tables are one process-wide global

`Tables` lives in `crates/app/src/editor/layout/widths.rs`, held as a gpui `Global`: fonts and
faces are per process. A face is keyed by `FontId` and size bits.

- A new face fills its printable ASCII in one shape, an em space after each character so no pair
  kerns (spike `batch`, 0.3 ms per face, measured exact).
- The unit is the grapheme. A grapheme of several characters fills alone by one `layout_line`
  (spike `by_cluster`). Batched whole, 126 of 577 such graphemes were off (S-A6).
- A grapheme of one character fills by one of two means, chosen by its code point:
  - In the batch blocks below, it waits for the build's batch.
  - Anywhere else, it fills alone, through `layout_width`.
- The batch blocks are the spike's `east_asian_block` ranges (`widths.rs`, `cdfc86bd`), less
  the marks inside them:
  - U+3000–U+30FF (CJK symbols and punctuation, Hiragana, Katakana), less U+302A–U+302F and
    U+3099–U+309A;
  - U+3130–U+318F (Hangul compatibility jamo) and U+31F0–U+31FF (Katakana phonetic extensions);
  - U+3400–U+4DBF and U+4E00–U+9FFF (CJK ideographs and extension A);
  - U+AC00–U+D7AF (Hangul syllables) and U+F900–U+FAFF (compatibility ideographs);
  - U+FF00–U+FFEF (half- and fullwidth forms), less U+FF9E–U+FF9F;
  - U+20000–U+3FFFF (planes 2 and 3).
- Why the holes. The spike's ranges hold ten marks: U+3099 and U+FF9E–U+FF9F are
  `Grapheme_Cluster_Break` Extend (`s-a6/props.tsv`), and so are U+302A–U+302F and U+309A
  (Unicode data, not in the corpora). At a line's start such a mark is a grapheme of one
  character. Batched, it attaches to the em space before it: S-A6 measured lone marks up to
  34.6 px off this way.
- The batch is closed by construction. Its blocks hold no bidi control, no `Bidi_Class` R, AL or
  AN character and, with the holes, no mark. So nothing in it reorders the batch or attaches to
  a neighbour. These were the three causes S-A6 found: 13 AN characters, 3 lone marks, and 13
  characters batched after U+202B or U+202E.
- The batch. A build pass that meets an unseen batched character records it and counts it one
  em wide, only to place the lines of that pass. At the end of the pass, one shape per face
  fills every recorded character, an em space after each (spike `fill_pending`). The build then
  runs again. It returns only a pass that recorded nothing, so no layout holds a placeholder
  width. Each pass fills what it met and characters are finite, so it ends.
- Measured with the batch limited to these blocks, holes not yet cut, worst landing (S-A6): a
  cold first frame on CJK 500 KB, font loaded, costs 5.35 ms [5.23–5.40]; on the specs,
  4.04 ms [3.12–7.74], scroll max 2.77 ms [0.62–7.19]. Three locked rounds, load 4.9–7.9.
  Warm, CJK costs 2.17 ms (S-A4). The spike capped the passes at 4; the uncapped loop is
  unmeasured.
- The 61 spec characters S-A4's unlimited batch got wrong by 43.3 px are explained (S-A6). Twelve
  are Hebrew or Arabic, which now fill alone. U+0E44 was 10.70 px off only beside those twelve.
  The other 48 were within 0.5 px.
- **The measured alternative, not taken.** A wider batch takes every character but four kinds.
  The four fill alone: `Bidi_Class` R, AL or AN; `Bidi_Control`; `Joining_Type` other than U
  or T; `Grapheme_Cluster_Break` Extend, SpacingMark, ZWJ or Prepend. It passed: 0 of
  22,260 batched rows off (S-A6). It is not taken for two reasons. It needs Unicode property
  data the workspace does not have: a new dependency or generated tables. And it is untested
  outside the corpora. Reopen it when a script outside the batch blocks has a cold fill above
  the 8 ms budget.
- A colour or theme change keeps the tables: colours are width-neutral (R-MD-DISPLAY).
- `inkra-app` takes two direct dependencies: `unicode-segmentation` from
  `[workspace.dependencies]` for graphemes (F2), then `icu_segmenter` for the wrap (F3), at the
  version gpui already locks in `Cargo.lock`. The batch blocks are a code point match.

### D9. A walk on a lazy quote line seeds its gutter from one line

A lazy quote line takes the quote geometry `GutterCarry` carries from the line above
(`prefix/gutter.rs:142-146`, `:184`). A lazy line passes that geometry on unchanged. So every
line of a lazy run reads the geometry of one line: the nearest line above whose gutter holds all
its `>`.

- The parse records that line on each lazy gutter: `Gutter::seed`, a new
  `Option<ByteOffset>` in `inkra-markdown`. It is the seed line's start, or `None` when a line
  with no gutter breaks the run, which carries the empty geometry.
- A walk that starts on a lazy line walks its seed line alone, then starts. One extra line, not
  the run: a quote opening a 50k-line lazy log costs a landing one line.
- The parse diff reports the whole run when its seed's quote part changes. Today it does not:
  `Gutter::same` (`markdown/src/changed.rs:169-199`) compares positions, depth and the item
  part, never the quote part's text. The geometry measures that text
  (`prefix/gutter.rs`, `GutterCarry::layout`). So `> ` changed to `>\t` passes `same`, and
  `changed` reports the edit's bytes alone; lazy lines on another split's screen keep the old
  indent. Two rules, in `changed.rs`:
  - A gutter whose quote part the edit's bytes meet is not `same`: its text changed.
  - A seed gutter's `reach` runs to the end of the last lazy line it seeds. The parse records
    that end on the seed gutter, `Gutter::run_end`, beside `Gutter::seed`. `differ` already
    pushes the old and new reach (`changed.rs:108-111`), so the run becomes dirty.
- The spike's rule (`starts_lazy`, back up over the run) is O(run) and is not used.

### D10. A code block's widest line comes from table widths

A block's horizontal reach needs every line's width, on screen or not (code-block-scroll D3).
`Blocks::line` stops reading `shape.wrapped.width()`. The build sums table widths over every
line of each block the screen lines meet. D10 ships in F2, with the tables it needs: the moment
the layout drops off-screen lines, a reach from shapes would shrink when the widest line scrolls
away (`layout/blocks.rs:130`). Code faces are monospace with no kerning, so their table widths
are exact (S-A).

- For an unwrapped line, the same table pass builds its `XIndex` (D4).
- `BlockScrolls` keeps the reach and the indexes beside each block's anchored scroll offset.
  Its entries are anchored, so they already outlive the screen. A `BlockScroll` gains each line's
  table width in `f64`, by line order in the block, and the `XIndex` of each line longer than
  4 KiB. It records the `EditMark` it was measured at. Today `set` stores an entry only for a
  nonzero offset; now every block the screen lines meet has one.
- An edit marks the entries it meets dirty. The next build that meets a dirty block reads its
  `edits_since` that mark: it re-measures the edited lines only, splices the width list for
  lines added or removed, and moves the indexes by D4's delta. The reach is the widths' maximum,
  a pass over `f64` values, not over text. A block whose edits the splice log no longer holds is
  measured again once. So the O(line) pass is paid once per view and block, and once per lost
  log, never on each entry.
- The first measure stays O(line): 17.6 ms for a 1 MB fenced line entering the band, 70.3 ms for
  the index of a 4 MB line (S-A5). See "Known limits".
- A block's background and label start at its real first line when that line is a screen line.
  Otherwise they start above the screen; the viewport clips them.
- Block lines are one row each unless `code_block_wrap` is on, so a block's height needs no
  extra walk.

### D11. A preload warms a vault's scripts off the main thread

The first shape of a script in a process loads its fallback font: 0.2–3.1 ms (measured). The
open's background task (`crates/app/src/vault/store.rs`, the `background_spawn` that loads and
parses) also scans the text for script ranges. It hands one character per range to a preload.

- The preload shapes each character in the body, bold, italic, bold-italic and code faces,
  through a second platform text system on the background executor.
- CoreText's fallback caches are process-wide, so the load serves the app's own text system.
- The app's own text system is not used: its `RwLock` write stalls the main thread up to
  12.2 ms (measured, `AppleTextSystem::layout_line` takes `self.0.write()`).
- The open's background task finishes the preload before it hands the note over. So a note's
  first frame after an open never loads a fallback font on the main thread. The open takes
  longer off the main thread: 0.2–3.1 ms per script met for the first time in the process, up
  to 8.89 ms for one spec (S-A3). After a cold boot the wait is unmeasured. Open question 6.
- The preload covers the open only. Text that brings a script the process has not met after
  the open still loads its font in the frame that first shows it: a paste of Han text, IME
  input, a reload that adds a script. Cold, S-A4's first CJK screen cost 24.10 ms; with the font
  loaded, the batch costs 5.35 ms (S-A6). Known limit 4.
- The second text system is the open dependency question 2: `gpui_apple`, `gpui_platform`'s
  `current_platform`, or an upstream API.

D11 is what a first CJK screen needs. Cold, with the first Han font load on the main thread, it
cost 24.10 ms [22.00–42.36] (S-A4); with the font loaded and D8's batch, 5.35 ms (S-A6). Whether a
preload through a second text system brings the app's first Han screen to that figure is
unmeasured: F4's case `cjk-preloaded` (The gate harness) settles it.

### D12. Crate ownership

The layout is in `inkra-app`: the walk reads a `Window` for marker shapes, and the tables read
fonts. The script scan is in `inkra-app` too: it runs in the store's background task and feeds
the font preload. Two crates below `app` gain items, with no gpui:
`Buffer::move_anchor` in `inkra-text` (D2), and `Gutter::seed` with `Gutter::run_end` in
`inkra-markdown` (D9).
`check.sh`'s gpui isolation check already
catches a `gpui_apple` dependency below `app`, since `gpui_apple` depends on `gpui`.

## The model as data

| Today | Becomes |
|---|---|
| `DocumentLayout.lines: Vec<Placed>`, every line | The screen lines only. A `Vec`, not a `SumTree`. |
| `DocumentLayout.row_count`, `height` | The screen lines' rows and height, plus `top`: the first screen line's `y` relative to the viewport's top. |
| `Placed { start, top, first_row, block, line }` | Same fields; `top` and `first_row` count from the first screen line. |
| `LineLayout.shape: Rc<LineShape>` | Gone. `LineLayout` keeps the shown text, runs, font size, rows, prefix, label, display, row height. |
| `LineShape`, `shape_text`, `line_shape_count` | Gone. A row shape is a gpui `ShapedLine`; the test counter becomes `row_shape_count`. |
| `Row { start, caret_end, start_x }` | `Row { start, caret_end }`. The rows are what the rebuild compares and keeps (D4). |
| — | `XIndex`, on an unwrapped line longer than 4 KiB: `(byte, f64)` every 4 KiB (D4), kept in `BlockScrolls` (D10). |
| `BlockScroll { anchor, start, x: Pixels, scrolled_at }`, a nonzero offset only | `x: f64`, plus each line's table width (`f64`), the long lines' `XIndex`es and the `EditMark` measured at; one per block the screen met (D10). |
| `BlockLayout.max`, `ViewState.scrolls` in `Pixels` | `f64` (D4). |
| — | `DocumentLayout.band: Vec<ShapedLine>`, one per band row, in order, with the band's first row index. |
| — | `DocumentLayout` holds an `Rc<WindowTextSystem>` clone, so an off-band row shapes with no `Window`. |
| `Viewport { handle, text_top, pending }` | `Viewport { top: AnchoredTop, pending }`. |
| `ParkedTop` | Renamed `AnchoredTop`; the live top and the parked top are one type. |
| `TopLine` | Unchanged: the plain value for sessions, `view_state` and tests. |
| `BlockLayout` | Keeps its fields; its widest line comes from tables (D10). |
| — | `Tables`, a `Global` (D8). |
| Memory, dense 4 MB | 300.9 MB → 335 KB held (S-A4, measured). |

## Every consumer of a row's `y` or a shaped line

Exact: reads the screen lines. On demand: walks or shapes what it needs, keeps nothing. Landing:
a `ScrollTo` request (D5).

| Consumer | Today | Rule |
|---|---|---|
| Paint (`layout/paint.rs`, `paint`) | `visible_lines` ±1 line | Exact: the band. |
| Selection quads (`selection_quads`) | rows clamped to the visible span | Exact: band rows; a range starting above the screen starts at its first row. |
| Caret rect (`caret_bounds`, `Quads::new`) | any line | Exact on screen. A caret off the screen paints nothing. |
| Hit test and drag (`offset_for_position`, `mouse.rs`) | any `y` | Exact. A point above or below the screen clamps to its first or last row. |
| Drag autoscroll | the `div` scrolls under the pointer | A `Minimal` landing on the dragged head, one per mouse move; it jumps by the overhang line. Open question 4. |
| Link and task under the pointer (`link_under`, `task_under`) | `layout.height()` | Exact: the screen's height. |
| Goal column and vertical moves (`move_vertically`, `CaretRows`) | global rows | On demand: walk the caret's line and its neighbour; shape the two rows touched. Then `Minimal`. |
| Home and End on a row (`to_row_edge`) | `row_bounds` | On demand: walk the caret's line. |
| Page moves | none bound | When one is bound: a landing by the viewport height, then the caret on the same screen row. |
| `⌘↑` / `⌘↓` | `DocStart` / `DocEnd`, then a reveal | Landing: `Minimal` on the target. `⌘↓` resolves through the end clamp (D6). |
| Reveal (`reveal_cursor`, `after_edit`, `after_move`) | scroll now, or request | Landing. |
| Search hit, `select_range` | `Center` | Landing. |
| Link landing, heading (link-landing spec L6, not built) | — | Landing: `Top` on the heading's row. |
| Backlink context rows | read text | Not a consumer: it reads text, not the layout. |
| Autoscroll while typing | `after_edit` reshapes, then reveals `Minimal` | Same: a build at the live top, then a landing. |
| Code block horizontal scroll (`content_x`, `x_on_row`, `scrollable_blocks`) | every line's shape | `x`: an `XIndex` entry plus a table sum, the row shaped in its x window (D4). Reach: table widths (D10). |
| Code block wheel and bars (`on_wheel`, `scroll_bar`) | screen blocks | Exact. |
| Shot example (`examples/shot.rs`, `shot/`) | the same element | Same path. |
| Parked tab views (`ParkedView`) | `ParkedTop` | The `AnchoredTop` moves in and out as is. |
| Reload's top line (`Viewport::reloaded`) | `top_line` from pixels, mapped through the diff | The anchor follows `apply_diff`'s splices; `reloaded` and `follow` go. |
| Restore (`ScrollTo::Top`, `restore_top`) | pixels from `top_for_row` | Landing: `Top`, `below` bounded by the row's height, as today. |
| Swap (`swap_view`) | `Viewport::default()`, then `Top` | Releases the old anchor, then requests `Top`. |
| Resize | the `div` keeps its pixel offset; text shifts | The live top holds; the build re-walks the screen. |
| Theme or settings change | full rebuild | A screen rebuild; tables kept for a colour change. |
| An edit above the viewport | full placement pass | The anchor moves with the text; nothing on screen moves. |
| A fence typed | full rebuild below it | The screen lines rebuild; nothing else. |
| IME (`bounds_for_range`, `character_index_for_point`) | any range | Exact on the band; a range off the band returns `None`. |
| Split probe (`shell/split.rs`, `probe`) | `caret_point` `y` as a fraction | `caret_point` returns the screen's top or bottom edge on the caret's side when it is off the screen. |
| `NameField` (`field.rs`) | `shape_document(.., None, ..)` | The same build, with a zero top and its own height. |
| Test helpers (`row_count`, `scroll_y`, `scroll_to_top`, `offset_at_top`) | whole-note rows, pixels | `row_count` counts screen rows; `scroll_y` goes; the others read and write the live top. |

## S-A2's cases

| Case | Decision | Test |
|---|---|---|
| Scroll thumb | None exists. Under D1 a thumb needs an estimate or a byte-offset mapping: open question 1. | — |
| Wheel or drag into a region not yet walked | Every line entering is walked exact (D5). | Ten screens in one wheel event: the top line equals a fresh build's at the same anchor. |
| `⌘↓` to the end | The end clamp walks up (D6). | On a long wrapped note, the last row's bottom meets the viewport's bottom less the padding. |
| A far heading by `TopLine` | A `Top` landing; nothing above it is walked. | A restored top line near a 4 MB note's end: `line_build_count` stays within the screen's line count. |
| Pane resize | The live top holds; the build re-walks the screen. The row now holding the anchor's offset becomes the top row. | Scrolled, then narrowed: `offset_at_top` stays in the same row's text. Fails today. |
| An edit above the viewport | The anchor moves with the text. | Two splits on one note; type above the second's viewport: its top line's text is unchanged. Fails today. |
| A fence typed | The screen rebuilds; the anchor holds. | Type a fence above the viewport in the other split: `line_build_count` stays within one screen. |
| A revealed marker; a fold | A reveal re-walks its line. A reveal above the live top changes no screen row. No fold exists. | Covered by the carry oracle (D7). |
| A lazy quote line | D9: the walk seeds from one line. | A top line deep in a 5,000-line lazy run: the gutter matches a whole-note build's, and `line_build_count` is the screen's lines plus one. |
| Frame time leaves out gpui layout, paint, raster, other panes | The gates bench the build. The whole frame is checked once in the app at F3. | Unverified: no bench covers paint; S-A4 timed no paint either. |
| Fonts were warm | Bench cases start with empty tables. | `screen s-run` runs a cold-tables case, and F4's case a fresh process; S-A4 ran cold and warm. |
| The anchor check was `f32` arithmetic, not a live scroll | F1 tests drive real wheel events and resizes. | The resize and split tests above. |
| No edit, resize or typing during the pass | No pass exists (D1). | — |
| The 2 px bound holds for latin and some CJK only | Accepted overflow (D4): Arabic 11.3 px. At 769 px no latin row overflowed (S-A4). | Unverified: Thai, Devanagari, Hebrew, emoji. |
| Integer heights, `f32` exact | Geometry is relative to the top row (D2). | — |
| Run noise | Benches take the median of 5 runs. | — |
| A landing past the end | The end clamp is exact (D6). | The `⌘↓` test. |
| A fallback font loads once per process | D11. | F4's gate. |
| Real launches start with empty tables | The batched fill (D8). | The cold-tables bench case. |

## Prerequisites

- **The gpui bump** (owner, lane `da-gpui-bump`, gpui `0c0ff098`, Rust 1.100). Not merged.
  80 of 204 shots differ from it. F1 stands without it. The timing gates of F2 to F4 need it:
  on pinned gpui a screen of dense lines costs one font run each at 37–58 µs.
- **`TextElement` owns its vertical scroll** (roadmap row 24): it is F1.
- **The sorted run-cut walk** (lane `da-run-cuts`, in progress, `to_display_sorted`). Not
  specified here. A long line's walk is quadratic in its cuts without it. F3's long-line gate
  depends on it.
- **Width tables and the batched ASCII fill**: F2 for widths, F3 for the wrap and the batch.
- **Spikes S-A4, S-A5 and S-A6**: ran (see "What the spikes measured"). The second red team
  ran (`R-FIRST-FRAME-2.md`). S-A6 settled D8's batch: the CJK, Kana and Hangul blocks only.
- **The script preload**: F4. Its dependency is open question 2.

## The held-layout walk

`keep_held_layouts` retains each previous-frame layout with `Arc::strong_count > 1`, every frame.
Today the editor holds one `WrappedLine` per line, so the walk is O(lines). Under D4 the editor
holds the band's `ShapedLine`s only, so the walk is O(band): estimated 12–17 µs per frame, the
52 KB figure (measured 12.0 → 16.5 µs). No gpui change is needed.

## Tests

- F1: the resize and split tests above, through simulated wheel events and real window resizes.
  `editor/tests/scroll.rs` and `editor/tests/restore.rs` move from `scroll_y` and
  `scroll_to_top`'s pixels to the live top.
- F1: the slot test. A thousand wheel events, then a keystroke: the buffer's anchor slot count
  is unchanged. `inkra-text` gets a proptest: a moved anchor resolves as a fresh anchor at the
  same offset would, across random edits.
- F1: `↑` on the top row of a scrolled note puts the caret's row at the top margin, not the
  bottom one (`simulate_keystrokes`).
- F2: the carry oracle (`editor/tests/carry.rs`) compares a carried screen with a fresh build at
  the same live top, after random edits and scrolls, up and down, `⌘↓` included (proptest). It
  fails when a step up carries an old line that is not the line at that start.
- F2: build counts. A restored top line in a large generated note builds at most the screen's
  lines plus the overhang. Fails today: every line is built.
- F2: the S-A2 case tests above.
- F2: in `inkra-markdown`'s `changed` tests, a seed's `> ` changed to `>\t` reports every line
  of its lazy run. It fails today: only the edit's bytes are reported. The carry oracle's
  generator writes lazy runs and blanks in quote parts.
- F3: a fit oracle. Over every line of `docs/`, each band row's shape is at most 2 px wider than
  its table width. It fails when a row's runs are cut wrong.
- F3: a 50 KB single-line note scrolled to its middle: `row_shape_count` stays within the band.
  It counts shapes, not time: S-A5's cases time the long line.
- F3: a rebuild oracle (proptest). After random edits in a long line, the rebuilt line's shown
  text, runs and rows equal a build of that line from row 0. It fails when the restart row is
  the edited row, not the one before it, or when the realigned rows are not shifted. Its
  generator writes emphasis, code spans and links that cross rows, so a restart lands inside
  them. Its edits insert and delete `\n`, so lines join and split, and move the caret across
  concealed markers.
- F3: a walked-bytes count (a test counter, as `line_build_count` is). In a 200 KB line, a
  caret moved into a concealed link, `⌫` joining a short line to it, and a paste of `a\nb`
  in its middle each walk under 4 KiB. It fails when a flip or a join restarts at row 0.
- F3: an `XIndex` oracle. After random edits, each entry's `x` equals the table sum from the
  line's start, in `f64`, within 0.01 px. Its edits type combining marks after base characters;
  it fails when the delta sums the typed bytes alone.
- F3: a block whose reach is 37.8M px, scrolled to its end less 10 px: ten wheel deltas of 1 px
  reach the end. It fails while any value on the horizontal path is `f32` (D4).
- F3: a block measured once, then scrolled off the screen and edited from another split: on
  return, a measured-lines count (a test counter) equals the edited lines, and the reach equals
  a fresh measure. It fails when the block is measured again each time it enters.
- F3: a width table test. An ideograph, a kana and a Hangul syllable wait for the batch. An
  Arabic letter, a Hebrew letter, an Arabic-Indic digit, a Thai letter, U+3099 and U+FF9E fill
  alone. It fails when the batch takes a character outside its blocks, or a hole.
- F2: a code block wider than the viewport, scrolled right, then its widest line scrolled off
  the screen: the horizontal reach and the block's scroll stay put.
- F4: `scripts(text)` returns one character per Unicode range met; it fails when a range is
  missed.
- A test reading whole-note geometry on a note taller than its window gets a taller window, or
  reads the live top.
- Every key binding touched keeps its `simulate_keystrokes` test (`cmd-up`, `cmd-down`, arrows).

## The gate harness

Criterion reports medians, not a worst case, a p99 or a max. It also warms Han after its first
iteration, so a cold-font gate run through it cannot fail. So every timing gate below that names
a worst case, a p99, a max or a fresh process runs on S-A4's harness, brought into the product:

- `wrap_spike` and its modules on `spike-da-screen-only` (`examples/wrap_spike.rs`,
  `src/bench/{screen,long,batch,corpora,preload}.rs`) land as the example `screen`, with
  `required-features = ["bench"]` as on the spike. Its subcommands `s-run`, `s-mem`, `s-long`
  and `s-batch` stay; the spike's other modes do not land. `s-batch` takes D8's batch blocks
  in place of the spike's file of characters that fill alone.
- `scripts/screen-gates.sh` builds it in release and runs each case in its own process. It
  reads each case's median, p99 and max, and exits 1 when one misses its bound. A process per
  case is what makes a cold-font case cold.
- `check.sh` does not run it: a release build and the 4 MB corpora take minutes. Each slice's
  pull request pastes its output.
- The cases each slice must write are listed with its gates. A case is new unless it names a
  spike case.
- `layout/bind` and `layout/frame` stay criterion groups: they compare medians with today's.

## Slices

Each slice merges alone, with `./scripts/check.sh` green. The success criterion is written and
fails before the code. Shots: the named scenes may change; every other shot stays byte-identical.

### F1. The live top owns the scroll

The element becomes viewport-tall and owns the vertical scroll, on today's whole-note layout.
`AnchoredTop` with `Buffer::move_anchor`, the wheel delta, the request in prepaint, `Minimal`'s
three outcomes, the end clamp, the padding as negative `below`, the `div`'s `overflow_hidden`.
The `div`'s scroll, `text_top`, the prepaint shift and the measure closure go.

- Criterion: the resize and split tests fail before, pass after. The slot test fails on a
  scroll that takes a new anchor.
- Gates: `layout/frame` and `layout/bind` within noise. Shots byte-identical.
- Stands on: pinned gpui. Riskiest unknown first: the live scroll with real gestures.

### F2. The layout holds the screen lines

The build walks from the live top, forward only, carries by start, places relative to the first
screen line (D3, D5 to D7, D9). Lines are still shaped whole, one `WrappedLine` each. `Tables`
with the ASCII batch, per-character `layout_width` and `table_width` (D8, no wrap, no screen
batch yet) give a code block's reach (D10). `Gutter::seed`, `Gutter::run_end` and the two
`changed.rs` rules land here. Every consumer moves to
the rules above.

- Criterion: the build-count test fails before, passes after; the carry oracle passes. The
  code block reach test fails on screen lines with `widest` from shapes, passes with D10.
- Gates, `screen s-run` on S-A4's corpora (specs, dense 4 MB, plain 4 MB), cold and warm
  tables: worst first frame ≤ 8 ms; scroll p99 ≤ 4 ms and max ≤ 8 ms over the spike's sweep,
  200 wheel deltas of 120 px each way. The cases: S-A4's, with F2's build in place of the
  spike's.
- Reported, `screen s-mem` on dense 4 MB: a no-edit carry, against S-A4's 0.68 ms with the scan.
- Reported, new `screen s-long` case `prose-1M-enter`: a 1 MB prose line scrolled into the band,
  ten times. F2 shapes it whole at each entry; today it is held after bind.
- Gates, criterion: `layout/bind` at 4.2 MB under 16 ms (today 2.71 s cold). `layout/frame` at
  or below today's 0.38–0.61 ms per keystroke at 500 KB.
- Shots byte-identical: lines are still shaped whole, and code table widths are exact.
- Stands on: F1, the gpui bump.
- **F2 merges alone but does not ship without F3.** No release is cut between their merges.
  Why: F2 shapes lines whole, so a long line pays a whole shape at each entry, where today it
  pays one at bind. Only F3's per-row shapes remove that cost, so a gate on `prose-1M-enter` in
  F2 would pull F3 into F2. Merged apart, the carry and the consumers are reviewed apart.

### F3. Rows from tables, shaped per row

`wrap_rows`, the band, per-row shapes, `Row.start_x` gone, the rebuild from the first changed
row, `XIndex` and the x window, the screen batch of the CJK, Kana and Hangul blocks (D4, D8).

- Criterion: the 50 KB single-line test, the fit oracle, the rebuild oracle, the `XIndex`
  oracle and the width table test fail before, pass after.
- Gate, correctness, `screen s-batch` over S-A6's probe of 22 scripts, `classes`, `cjk`,
  `arabic` and the specs: each batched character's batch width equals its width alone within
  0.5 px. S-A6's case, with D8's blocks. It fails when the batch takes a character it measures
  wrong.
- Gates, `screen s-run`: F2's bounds on the specs, dense 4 MB, plain 4 MB and CJK 500 KB warm;
  CJK cold with the font loaded ≤ 8 ms (S-A6: 5.35 ms), at most 3 batch passes per build. The
  pass count is a new column of the case.
- Gates, `screen s-long`, 50 keys mid-line, parse excluded, max per key. The spike's cases:
  `prose-200K` ≤ 4 ms (S-A5: 4.53 ms before the restarted style walk); `json-4M-prose`
  ≤ 16 ms (S-A5: 2.45 ms); `json-4M-fenced` ≤ 8 ms (S-A5: 1.74 ms with `f32` entries). New
  cases: `join-4M`, `⌫` joining a short line to a 4 MB prose line, ≤ 16 ms; `split-200K`, a
  paste of `a\nb` mid-line, ≤ 4 ms; `flip-200K`, the caret moved into a concealed link, ≤ 4 ms.
- Reported, not gated (Known limits): `prose-1M-enter` (F2's case); a 1 MB fenced line
  entering the band (S-A5: 17.6 ms); Arabic 100 KB first frame (S-A4: 17.14 ms warm).
- Shots: rows break where the tables say (D4), so wrapped prose may reflow by whole words, a
  word earlier; S-A4 found 137 of 2,411 wrapped lines moved at a 769 px column, none
  overflowing. Every scene with a wrapped line may change: `editor-wrapped`,
  `editor-wrapped-selection`, `split-narrow-heading`, and any other scene with a line wider than
  its column. The gate lists every changed shot; each is inspected for a break at most one
  word earlier and no glyph past the right margin. Every other shot stays byte-identical.
- Stands on: F2, the gpui bump, lane `da-run-cuts`.

### F4. Script preload

The scan in the store's background task, the second text system, the five faces, the open
waiting for the note's preload (D11).

- Criterion: `scripts(text)` unit tests fail before, pass after.
- Gate, new `screen s-run` case `cjk-preloaded`: CJK 500 KB in its own process, Han never
  shown before, the preload run through F4's code first. First frame ≤ 8 ms. The script also
  runs the case without the preload and expects it above 8 ms (S-A4: 24.10 ms); if it is not,
  the case is not cold and the gate fails. It reports the preload's wait, for open question 6.
- Gate, the same case: while the preload runs, the main thread shapes a line every frame; its
  max ≤ 1 ms (S-A3: 0.16 ms).
- Stands on: F3 (the batch), the gpui bump, open question 2.

## Budgets

| Budget | Figure | Kind |
|---|---|---|
| First frame, worst spec, cold / warm | ≤ 8 ms; 4.04 / 3.19 ms | measured, S-A6 / S-A4 |
| First frame, dense 4 MB / plain 4 MB, cold | ≤ 8 ms; 3.23 / 1.16 ms | measured, S-A4 |
| First frame, CJK 500 KB, font loaded, CJK-block batch | ≤ 8 ms; 5.35 ms | measured, S-A6 |
| Batched width against width alone | within 0.5 px; 0 of 22,260 rows off under the widened split, whose batch holds these blocks less their marks | measured, S-A6; the CJK-block batch alone is F3's `s-batch` gate |
| First frame, Arabic 100 KB, warm | 17.14 ms, a known limit | measured, S-A4 |
| Bind at 4.2 MB | under 16 ms, against 2.71 s today; the screen-only first frame is the bind | measured, S-A4 |
| Keystroke at 500 KB | at or below 0.38–0.61 ms, parse excluded | measured today |
| Keystroke mid-line, 200 KB prose / 4 MB JSON / 4 MB fenced | ≤ 4 / 16 / 8 ms; 4.53 / 2.45 / 1.74 ms max | measured, S-A5; the 200 KB figure before D4 step 3's restarted style walk |
| Parse at 500 KB / at a 4 MB line | 1.4–2 ms / 10.87 ms, unchanged, not in this spec | measured |
| Scroll frame, specs cold: p99 / max | ≤ 4 / 8 ms; 0.31 / 2.77 ms | measured, S-A6 |
| A no-edit carry, dense 4 MB | 0.68 ms with the conceal scan; without it, unmeasured | measured, S-A4 |
| Held-layout walk | O(band), about 12–17 µs | estimated from the 52 KB figure |
| A fenced line's first measure, once per view and block | 17.6 ms at a 1 MB fenced line, 70.3 ms for a 4 MB line's index | measured, S-A5; known limit 2 |
| A prose line entering the screen, each time | 12.28 ms at 200 KB, 150.8 ms at 4 MB | measured, S-A5; known limit 3 |
| Memory, dense 4 MB / plain 4 MB | 335 KB / 198 KB held, against 300.9 / 113.8 MB | measured, S-A4 |
| A new script, first meeting | 0.2–3.1 ms once per process, off the main thread after F4 | measured, S-A3 |

## What this overturns

Other specs are not edited here. Each line below is for the architect.

- `2026-11-15-incremental-draw-runs-design.md`: D2 "Every line stays shaped"; "Alternative
  considered: shape visible rows only"; Deviations from Zed 1 and 4; the whole-note fallbacks
  in D5 become screen rebuilds.
- `2026-09-29-editor-geometry-design.md`: the deviation that keeps the scroll offset in
  `ScrollHandle` pixels; `top_line` from pixels.
- `2026-09-23-soft-wrap-design.md`: D2, height measured through `request_measured_layout` and
  the stash keyed by width.
- `2026-09-29-tabs-design.md`, As built (S0): the prepaint shift and the only-child invariant.
- `2026-11-07-code-block-scroll-design.md`: the widest line read from every line's shape.
- `.claude/rules/editor.md`: the measure closure and `is_shaped_from` lines; `last_bounds`
  "already scrolled"; `Viewport::request` stays, resolved before the build.
- `docs/roadmap.md`: row 20 (Virtualization) and its `### Virtualization` section become
  shipped by this spec; row 24 (`TextElement` owns its vertical scroll) is F1. Row 21
  (Incremental parse) becomes the keystroke's floor and the open's.

## Deviations from Zed

1. Rows wrap from per-run width tables, one face per run, not one buffer font.
2. The screen is walked on the main thread, not in a background `WrapMap`
   (`wrap_map.rs`, `rewrap` with `block_with_timeout`). The wrap needs styled runs, and
   gpui_apple shapes under one `RwLock`.
3. The end clamps as today. Zed's `ScrollBeyondLastLine::OnePage` lets the last line reach the
   top (`element.rs`, `max_scroll_top`).
4. The screen lines are a `Vec<Placed>`, not a `SumTree`: there are no global display rows.
5. No layout holds a row's `y` off the screen; Zed's wrap snapshot knows every row.

## Open questions

1. **Screen only (D1), or screen plus estimated heights and an exact pass (S-A2's model)?**
   S-A2's model adds per line `Height { Exact(rows), Estimated(rows) }`, the weighted estimate
   in the open's background task, and a 2 ms-slice exact pass on the main thread. Its only
   consumer is a proportional position: a scrollbar thumb, a "60 %" indicator. Example: a user
   drags a thumb to the middle of a 4 MB note; D1 has no `y` to map it to. It would be a slice
   after F3, triggered by a scrollbar entering the roadmap. Its end-clamp question: Zed's
   `OnePage`, or D6's walk from the end. **Recommendation:** D1 now, and D6's clamp under either.

   The red team found no consumer that reads a `y` for the whole note (a grep of `top_for_row`,
   `height()`, `row_count` and `caret_point`). The estimate model's only gain is a proportional
   position, and that position is itself a landing. Neither model fixes S-A5's long line. One
   possibility, not a decision: a thumb could map to the top line's byte offset over the note's
   length, not to a pixel height. D1 would then need no estimate even with a scrollbar; the
   thumb would move unevenly across tall and short lines.

   S-A4 and S-A5 do not choose between the models on time. A screen of Arabic costs about 14 ms
   of CoreText shaping under either: the estimate model shapes the same screen, and today's
   layout shapes the whole note. A long line costs the same rebuild under either. Memory does
   choose: the screen holds 335 KB on dense 4 MB, where today's layout holds 300.9 MB (S-A4).
   The estimate model holds one height per line on top of the screen; its size is unmeasured.
2. **The second text system: `gpui_apple` as a direct dependency, `gpui_platform`'s
   `current_platform(true).text_system()`, or an upstream API?** `gpui_apple` needs a
   macOS-target entry at the pinned `rev`; `cargo deny` already allows the zed git source; CI
   runs on `macos-latest`. `current_platform` adds no dependency but builds a headless platform,
   cost unmeasured. An upstream preload API removes the second system. **Recommendation:**
   `current_platform`, measured in F4; `gpui_apple` if it costs more than a few ms.
3. **The gpui bump.** F2 to F4's timing gates need it. **Recommendation:** accept it.
4. **Drag autoscroll.** Today the `div` scrolls under a drag past the edge by the pointer's
   distance. Under D5 a point below the screen clamps to its last line, the overhang line below
   the viewport. Each mouse move then lands `Minimal` on it: the view jumps by that whole line,
   all its rows, plus the reveal margin. Example: drag-selecting from line 10 to line 300 by holding the pointer below the pane.
   **Recommendation:** accept, and add a timed autoscroll if the user reports it slow.
5. **A long prose line entering the screen (Known limit 3).** Example: a note holds a 4 MB
   minified JSON pasted as prose, between two paragraphs. Each time the reader scrolls back to
   it, the frame that shows it stalls about 150 ms. Two shapes:
   - Accept it. The cost falls only on a line of megabytes, outside a fence.
   - Keep a prose line's rows beside its anchor, as `BlockScrolls` keeps a block's widths (D10),
     updated per edit. Its cost: a `Row` per row, about 40k rows at 4 MB and a 769 px column
     (estimated at 100 bytes a row). Not designed, not measured.

   **Recommendation:** accept for F3, and design the kept rows when such a note is in use.
6. **Does the open wait for the preload (D11)?** Example: the first Japanese note opened after
   launch. Two shapes:
   - Wait. The note appears up to 8.89 ms later (S-A3), off the main thread; its first frame
     costs about 5.35 ms (S-A6, font loaded). After a cold boot the wait is unmeasured.
   - Do not wait. The note appears at once; the preload races its first frame, and a lost race
     makes that frame load the font: 24.10 ms cold (S-A4), a dropped frame.

   **Recommendation:** wait. The wait is under one 60 Hz frame and nothing on screen moves
   during it; the hitch is a visible stall. F4's fresh-process run measures the wait after a
   cold boot; above 16 ms, revisit.

## Known limits

The owner accepts these, or a later spec removes them. Each figure is measured.

1. **A screen of joining text costs the platform shaper.** CoreText shapes one screen of Arabic
   in about 14 ms. The first frame took 17.14 ms warm and 31.04 ms cold; scroll p99 3.22 ms
   (S-A4).
   No fill removes it, and the estimate model and today's layout pay the same shaper.
2. **A fenced line's first measure is O(line).** The first build in a view that meets a block
   measures every line of it (D10): 17.6 ms for a 1 MB fenced line entering the band, 70.3 ms
   for a 4 MB line's `XIndex` (S-A5). `BlockScrolls` keeps the result, so it is paid once per
   view and block, and again only when the splice log no longer holds the block's edits. A
   reach from a monospace cell count made in the parse worker might remove the first measure;
   it is not designed or measured.
3. **A long prose line pays its walk and wrap from row 0 each time it enters.** Its rows are
   dropped with it when it leaves the screen lines (D4 step 6). The whole-line walk and wrap
   cost 12.28 ms at 200 KB and about 150 ms at 4 MB (S-A5, 150.8 ms). The carry keeps it
   while it is a screen line or the overhang (D3 step 1). Open question 5.
4. **A script first met after the open loads its font in a frame.** D11 preloads on open only.
   A paste of Han text, IME input or a reload that adds a script pays the load in the frame that
   shows it: S-A4's cold CJK screen cost 24.10 ms, against 5.35 ms with the font loaded (S-A6).
5. **The batch is checked against a character shaped alone.** S-A6's reference is
   `layout_width`, one character with no neighbour. A character whose width changes in its
   line's context passes the batch check and still misplaces a row; the fit oracle (Tests)
   bounds the row, not the character.
6. **Only macOS default fallback fonts were tested.** A user font with other fallbacks for the
   batch blocks is unmeasured.
7. **Code points outside S-A6's corpora are untested.** The holes in the batch blocks come from
   Unicode data, not from a measure.

## What a run must still settle

The runs S-A4 and S-A5 settled the Latin build, and S-A6 the batch's blocks (above). Still
unmeasured, each settled by a case of the gate harness:

- The CJK-block batch, holes cut, against widths alone: `screen s-batch`, F3's correctness gate.
- Step 3 of D4's rebuild, the style walk restarted at the restart row: `screen s-long`
  `prose-200K`, ≤ 4 ms max per key (S-A5 measured 4.53 ms with the whole-line style walk,
  2.81 ms of it the walk).
- Step 4's realignment across lines and a flip's restart: `join-4M`, `split-200K`, `flip-200K`.
- The no-edit carry without the conceal scan (D7): `screen s-mem` on dense 4 MB, against
  0.68 ms.
- The `f64` `XIndex` (D4): `screen s-long` `json-4M-fenced`, ≤ 8 ms.
- D8's uncapped batch loop: `screen s-run` on CJK 500 KB cold, ≤ 8 ms with the font loaded,
  at most 3 passes.
- D11's preload in front of the first Han screen, and the open's wait: `cjk-preloaded`.

## Deferred

- A vertical scrollbar, and S-A2's estimate with it (open question 1).
- Page Up and Page Down bindings.
- Shaping or walking off the main thread.
- Rows from a background `WrapMap`.
- A code block's reach from a monospace cell count in the parse worker (Known limit 2).
- A prose line's rows kept beside its anchor (Known limit 3, open question 5).

## As built

### F1. The live top owns the scroll (2026-12-06)

Built on pinned gpui and the whole-note layout, as the slice says. `Buffer::move_anchor`
re-points a live slot; `Buffer::anchor_slots`, behind `test-support`, counts every slot taken,
for the slot tests.
`Viewport` holds `AnchoredTop` and the waiting `ScrollTo`. `TextElement` is as tall as the
`div`'s content box and resolves the wheel's delta and the request in prepaint, against this
frame's layout and height. The text paints at the element's top less the live top's `y`, pixel
snapped. The `div` keeps its horizontal padding (`theme::EDITOR_PADDING`); its vertical padding
is the clamp's room: `y` lies in `[-padding, height + padding - viewport]`, or `-padding` when
the note fits. After the clamp, the anchor stays while `y` falls in its row, so a resize keeps
the same text on top; otherwise it moves to the start of the row `y` falls in.

Criteria: `a_narrowed_window_keeps_the_top_row_s_text_on_top` and
`typing_above_the_other_split_keeps_its_top_line` fail on the base and pass;
`a_thousand_scrolls_take_no_anchor_slot` fails when a scroll takes a new anchor (1002 slots
against 1). Evidence: the main checkout's `target/audit/2026-12-05/f1/`.

Gates: `./scripts/verify` green. Shots: 204 byte-identical, none changed. `layout/frame` and
`layout/bind`: instructions per iteration move −0.04 % to −0.31 % over six alternated runs;
wall clock swung about 33 % between runs on both sides alike, on a shared machine. Mutants on
the diff: text 6 caught, 1 unviable; app 46 caught, 26 unviable, none missed, after three tests
written for the first run's three misses (a no-op `forget`, the padding's sign in `reveal`, a
notify on a zero page delta).

Deviations:

1. **`reloaded` stays, reduced to mapping a waiting `Top` through the diff.** The anchor follows
   the text by itself; a request made before the reload still holds an offset in the old text.
   `follow` and the fresh top line are gone.
2. **Parking goes through `capture`, not the live anchor as is.** A park must honour a waiting
   request, which the live anchor does not hold yet. The live anchor is forgotten on the swap.
3. **`overflow_y_hidden`, not `overflow_hidden`.** The same mask; it keeps today's x semantics of
   `overflow_y_scroll` in taffy, so no width moves.
4. **The text's bounds stay as tall as the text** (`layout.height()`), not the viewport: hit
   tests, the IME's `element_bounds` and `last_bounds` keep their meaning.
5. **An unscrolled capture is `TopLine::START`, `{ 0, -padding }`**, where the old one was
   `TopLine::default()`, which restored a tall note 16 px scrolled. A session written before
   holds `below: 0` for an unscrolled tab. That tab now restores 16 px down and stays there until
   the user scrolls it: each capture keeps the drawn top, `{ 0, 0 }`.
6. **The wheel clamps in prepaint**, as D5 says; Zed clamps at the event. The page's hitbox is
   the `div`'s mask, Zed's the editor's hitbox: the same area here.
7. **`a_reveal_with_no_viewport_height_waits_for_a_frame_with_one` is deleted**: `resolve` runs
   only in prepaint, with the element's height, so its state cannot arise.
8. **`is_shaped_from` stays.** D3 removes it with the screen build (F2); F1 keeps the whole-note
   reuse.
9. **`Entity::update` on the buffer in prepaint** (Unverified, below) runs in every frame of the
   suite with no re-entry.
10. **A wheel's delta waits in the request slot, beside a reveal** (D5 says it adds to the live
    top's `below`). `AnchoredTop` holds only a settled top, so a capture before the next frame
    never reads a `below` outside D2's range. The slot is `Pending`: `Top(TopLine)`, or
    `Scroll { by, reveal: Option<Reveal> }`. A top line is absolute, so it holds no delta; a delta
    and a reveal compose. Chosen over one enum of three requests, which made a wheel and a reveal
    exclude each other and lost the wheel. `request`'s rule: a reveal replaces a waiting reveal or
    top line and keeps a waiting delta; a top line replaces a waiting delta, never a waiting reveal
    or top line; a delta adds to a waiting delta, beside any reveal, and is lost only behind a
    waiting top line. `resolve` scrolls by the delta and reveals from the scrolled top; the
    frame's clamp follows. No clamp comes first: a caret in view at the clamped top has its
    margin target past that top, so a reveal from beyond it clamps back to the same place. A caret
    out of view at the clamped top is out of view on the same side beyond it, so both reveals move
    to the same target. A capture lands a waiting delta or reveal through the same path, at the
    last frame's height (`Viewport::height`); with no layout drawn, a reveal puts the caret on top.
    A wheel then a key never share a frame: gpui draws a dirty window before it dispatches a key
    (`Window::dispatch_key_event`). Tests, the first five failing on the slot that excluded them
    (3360 px drawn against 3640 or 3416; 3500 restored against 3360 drawn):
    `a_wheel_then_a_drag_move_in_one_frame_scrolls`, `a_drag_move_then_a_wheel_in_one_frame_scrolls`,
    `a_key_then_a_wheel_in_one_frame_scroll_the_page`,
    `a_key_then_a_wheel_in_one_frame_reveal_from_the_scrolled_top`,
    `a_wheel_and_a_reveal_captured_before_their_frame_restore_where_it_draws`; and
    `a_wheel_captured_before_its_frame_restores_where_it_scrolled` (3388 px against 3640 when the
    delta sat in `below`), `a_wheel_behind_a_waiting_top_line_is_dropped`.
11. **A restore resets the live top in place** (`Viewport::reset`), as D2 now says: the old path
    forgot the slot and took a new one on every back step or tab switch on one note.
    `a_thousand_restores_onto_one_note_take_no_anchor_slot` fails on the old path (1001 against 1).
12. **`Viewport::forget` takes `&self`**, as the block scrolls' `forget_anchors` does: gpui's
    `on_release` gives `&mut EditorView`, so the release cannot move the viewport out.
    `open_buffer` moves the old viewport out with `mem::replace` and forgets it.
13. **A bind onto another buffer takes one slot, and a parked view takes its own.** Back and
    forward cross notes through `open_buffer`, and `⌃Tab` parks the view it leaves. The lane's
    proof is the editor-level restore test (deviation 11). Slots are tombstoned and never reused
    (`text/src/buffer/anchors.rs`), an older design this lane does not change.

## Unverified

- Bidi and joining scripts across a row cut beyond Arabic; Thai and other dictionary-break
  scripts follow `LineSegmenter::new_for_non_complex_scripts`, as gpui does.
- A whole frame (gpui layout, prepaint, paint, glyph raster, other panes) under D1. S-A4 and
  S-A5 timed the build only, with no highlighting, decorations, caret, IME or undo.
- The memory of the tables and a second text system. The screen's is measured (S-A4).
- A cold system font cache (first launch after boot). S-A4 ran with fonts warm system-wide, at a
  load average of 4.2–5.8.
- Whether `Entity::update` on the buffer is free of re-entry in prepaint, for the anchor.
- The cost of `current_platform(true)` on macOS.
- Only ASCII was typed into the long lines (S-A5); D9's seed ran on the specs only (S-A4).
- That every test reading `row_count` on a tall note can move to a taller window.
- The items under "What a run must still settle".
