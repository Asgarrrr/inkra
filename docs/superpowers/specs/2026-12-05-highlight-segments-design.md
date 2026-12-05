# Highlight segments: relex a block from a stored line state

Status: **Not built. Decision of 2026-12-05, the owner's to reverse.** The lead took this spec's
recommendation as the default while the owner was away. The spec stays as the record. Slice G1,
recovering closers in Rust, is built (Slices, As built); segments are not.

Why: no keystroke a user feels gets faster. A plain key in a code block costs under one frame of
highlight work today, at every measured size. A typed opener relexes and recolours to the block's
end with or without segments; colour painted apart from glyph shape removes that cost instead.
Segments change only two things a user sees, both in blocks over 64 KiB: the typed byte's
colour arrives one frame earlier, and blocks over 256 KiB get colours (What this buys).

Trigger to reopen: one of these.

- A note in a vault the owner uses holds a code block over 64 KiB, and the uncoloured frame of a
  typed byte is seen there.
- The owner wants a block over 256 KiB in colour.

Builds on code highlighting (`2026-11-14-code-highlighting-design.md`, D2, D6 to D10, deviations 6
and 7) and the decoration layer (`2026-11-13-decoration-layer-design.md`, D3 and D6). Read them
first.

## Why

Today one code block is one chunk of the `syntax` layer. A keystroke in a block relexes the whole
block and publishes it whole. `MAIN_THREAD_BUDGET` (64 KiB) sends a larger block to a background
task. `BLOCK_LIMIT` (256 KiB) leaves a larger block uncoloured.

The design audit of 2026-12-05 proposed segments: chunks of about 4 KiB at line starts, each with
its stored line states. An edit relexes from the last segment kept before it, and stops where a
lexed state equals a stored one. Closers recover, so a typed `(` converges. Spike S-B gated it.

S-B passed its gate. 97.9 % of Rust and 96.1 % of JavaScript retyped-line keystrokes relex within
one segment, with recovering closers. It also showed that a typed opener still relexes to the
block end, twice: on the opener and on its closer. That is the language's meaning, not a defect
of segments. So this spec states the gain first, from measured figures only.

## What this buys

### Sources

Every figure below comes from one of these. None was measured for this spec.

- **[L]** `cargo bench -p inkra-highlight --bench listener`, group `listener_one_block`: lex and
  publish of one block into a fresh layer, on the main thread. Medians of 2026-11-15, before the
  publish fast path (code highlighting D10).
- **[P]** `cargo bench -p inkra-highlight --bench landing -- pending_block`: a keystroke in one
  real Rust block over the budget. Medians of three or five runs, 2026-12-05 (code highlighting,
  Cost table). `shift` is the keystroke's `Layer::catch_up`; `copy` the backlog; `land` the
  landing, after the publish fast path.
- **[S]** Spike S-B (`target/audit/2026-12-05/verdicts/S-B.md`, branch `spike-da-converge`). Bytes
  lexed per keystroke on a 173 KB Rust fixture, as replayed typing. Times are bytes × the rate
  `lex/5000` measured in the same session, 7.4–7.5 ns/B. No publish and no shift.
- **[Q]** `cargo bench -p inkra-app --features bench --bench layout`, group `layout/quote`: the
  frame after a typed `"`, then `x`, then `"` in a code block, cold. The quote case exists at
  8 KiB and 64 KiB only. Run 1 of the colour-apart lane, before and after its change
  (`target/audit/2026-12-05/colour-apart/bench/ab-summary.txt`; branch `da-colour-apart`,
  `eca1b2b9`, not merged at `1b86cfde`).

[L] and [S] disagree on the lex rate: about 3.7 ns/B against 7.4 ns/B on the same fixture. They
ran in different sessions on a machine shared with other agents. Compare figures within one
source only.

### The table

"Plain key" is a letter typed inside a code line. "Opener" is a typed `"`, `/*`, `{`, a raw
string's `#` or a backtick. "Main" and "background" say where the work runs.

| Block | Today, plain key | Segments, plain key | Today, opener | Segments, opener |
|---|---|---|---|---|
| 4 KiB | lex and publish 15.0 µs, main [L]; shift unmeasured | the same: the block is one segment | highlight as a plain key; the frame is unmeasured at 4 KiB, 2.37 ms (open) and 8.01 ms (close) at 8 KiB [Q] | the same as today |
| 32 KiB | lex and publish 154.7 µs, main [L]; shift unmeasured | lex median 4,098 B, 31 µs, main [S]; publish and shift of one segment unmeasured | highlight as a plain key; the frame is unmeasured at 32 KiB, 12.09 ms (open) and 51.63 ms (close) at 64 KiB [Q] | lex from the edited segment to the block end, main; the same frame as today |
| 100 KiB | main: shift 187 µs, copy 41–45 µs, land 163 µs, about 0.39 ms over two turns; background: lex 502–509 µs [P]. The typed byte keeps `md_code_block` until the landing | main: as at 32 KiB in 97.9 % of keys; the worst key lexes 173 KB, 1.30 ms [S], in the background | highlight as a plain key; every line to the block end recolours at the landing; that frame is unmeasured | relex to the block end: past the budget, so background, as today; the same frame |
| 250 KiB | main: shift 452 µs, copy 119–123 µs, land 353 µs, about 0.93 ms; background: lex 1.27–1.29 ms [P]. The typed byte waits for the landing | as at 100 KiB | as at 100 KiB | as at 100 KiB |
| one 256 KiB line | the block is over `BLOCK_LIMIT`: no lex, no colour | the line is one segment: 265,591 B, 2.07 ms, background [S]; its landing unmeasured | no colour | as the plain key |

Notes on the table:

- **Shift.** Today a keystroke rebuilds the reached chunk's marks: the whole block. Segments
  rebuild one segment's. At 4 KiB the shift is probably near 8 µs, if it is linear in the chunk
  as [P] suggests. Unmeasured: extend `pending_block`'s `shift` case to 4, 32 and 64 KiB, and add
  a segmented layer.
- **The frame.** The layout frame of a plain key in the block costs 431–440 µs at 100 KiB and
  637–683 µs at 250 KiB (`layout/frame/case/one-block-<n>k-code/colours`, colour-apart lane,
  before). Segments do not change it.
- **The opener at 100 and 250 KiB.** Unmeasured: extend `layout/quote` to 100 and 250 KiB blocks.
- **Where the opener cost lies.** At 8 KiB the lex is 36.0 µs [L]; the frame is 2.37–8.01 ms
  [Q]. The cost a user feels on an opener is the reshape of recoloured lines, not the lex. With
  colour painted apart from glyph shape, the same frames cost 178 µs, 305 µs, 1.28 ms and
  2.38 ms [Q, after].
- **One frame.** At 120 Hz a frame lasts 8.3 ms. Every plain-key figure above,
  today or with segments, fits in it with room.

### Conclusion

No keystroke a user feels gets faster. A plain key costs 0.16 ms (32 KiB) to 0.93 ms (250 KiB)
of main-thread highlight work today. Segments bring it near 0.05 ms, but both stay far under one
frame. A typed opener relexes and recolours to the block end with or without segments. Colour
painted apart from glyph shape removes 92–96 % of that frame [Q], and segments remove none of it.
Two changes are visible, both in blocks over 64 KiB. First, the typed byte is coloured in its own
frame, where today it keeps `md_code_block` for one frame until the landing; this was not checked
on screen. Second, a block over 256 KiB gets colours, where today it stays grey. Concepts added: six.
They are the typed tag, the seam, the tiling and its dirty rule, the stop rule, re-tiling and
recovering closers. Two are replaced: `BLOCK_LIMIT` by `LINE_LIMIT`, and one chunk per block by
a tiling. One is removed: the open's skip of blocks over the budget. The design follows, because
two cases a user can meet do change. Open question 1 asks whether they are worth it.

## Terms

- **segment**: a chunk of the `syntax` layer over part of one code block. It starts at the
  block's start or at a line start inside it, and holds whole lines.
- **seam**: a segment's tag. It holds the block's shape, the line state at the segment's start,
  and the line state at its end.
- **tiling**: a block's segments, in order, from the block's start to its end, with no gap.
- **clean segment**: a segment that the dirty rule (D3) does not flag. A **dirty** one is
  relexed.
- **convergence**: the relex reaches a clean segment's start with a line state equal to the
  start state that segment stores.

Chunk, publish, splice, tag and edit mark are the decoration layer's terms. Line state, content
line and shape are code highlighting's.

## Design

### D1. A segment holds whole lines, about 4 KiB

`SEGMENT_TARGET` is 4,096 bytes. A tiling cuts a block greedily: a segment ends at the first line
start at least `SEGMENT_TARGET` bytes past its own start, or at the block's end. A segment is
never empty, and it holds at least one whole line.

A line longer than the target makes its segment longer (D9). A block of 4 KiB or less is one
segment, so a small block behaves as today.

### D2. The layer's tag becomes a type parameter

Today a chunk's tag is an opaque `Option<u64>` (code highlighting, deviation 7). A segment must
store two line states, and a relex starts from one of them. A hash would not restart a lex. So
the layer takes the tag's type as a parameter:

```rust
pub struct Layer<S, T> { /* chunks: Vec<Chunk<S, T>> */ }
// Chunk.tag: Option<T>, T: Clone + Eq
```

The `syntax` layer's tag is:

```rust
pub struct Seam {
    pub shape: u64,
    pub start: LineState,
    pub end: LineState,
}
```

The layer still drops a tag when a splice reaches its chunk (`map_chunk`). It never reads the
tag. `Layer::chunks()` yields `(Range<ByteOffset>, Option<&T>)`, a borrow, so a listener call
copies no state.

The seam stores states, not a hash of them. R-HL named a hash collision as the one wrong early
stop. Equality of stored states has none. A `LineState` holds about 56 bytes, estimated from its
fields. Two per segment add about 7 KB to a 256 KiB block, whose marks hold about 870 KB.

`LineState` becomes `pub` with no public field, so `Seam` can name it outside the crate.

### D3. The tiling invariant and the dirty rule

After every listener call, and once its background task lands, each current code block with a
known language holds a tiling of clean segments. A segment is **dirty** when any of these holds:

1. it has no tag: a splice reached it, or a publish cut it;
2. a gap lies before it: no segment covers the bytes between the previous segment's end, or the
   block's start, and its own start;
3. its start is neither the block's start nor a line start;
4. its seam's start state differs from the previous clean segment's end state; for the first
   segment, from `LineState::default()`.

A seam whose shape differs from the block's shape makes the whole block dirty, as today's tag
does (code highlighting D7). A held chunk that lies on no block is cleared, as today
(deviation 6).

Rule 3 reads one byte of text per segment: the byte before its start. So `plan` reads text,
which it did not before. The cost is one byte per segment, not a scan.

S-B ran three seam cases against the real `Layer`. Each is caught by one rule:

| Case | What the layer does | Rule |
|---|---|---|
| A byte typed at a segment's first byte | both segments keep their tags; the typed byte lies in no chunk (`map.rs`, `map_mark`, `reaches`) | 2, and 3 unless the byte is `\n` |
| `⌫` at a segment's first byte | it deletes the previous segment's last `\n`; that segment loses its tag; the next keeps its tag and now starts mid-line | 1 for the previous, 3 for the next |
| Deleting exactly one segment | no tag is lost and no gap appears | 4: the next segment's stored start state need not equal the previous one's end state |

Rule 4 is the reason a seam stores both states. Without the end state, the third case passes as
clean.

### D4. A relex starts at a clean segment's end and stops at convergence

For one block, the relex:

1. **starts** at the end of the last clean segment before the first dirty part, with that
   segment's end state. With no clean segment before it, it starts at the block's start with the
   default state.
2. lexes content lines in order from there (D3 of code highlighting: the first content line whose
   offset is at or past the start);
3. **stops** at the first segment past the dirty part that passes rules 1 to 3 of D3 and whose
   stored start state equals the lexed state. Its tag must hold the block's shape. The segments
   from there on are kept as they are;
4. without such a segment, runs to the block's end.

A relex never starts from a stored start state. A deletion can map a later segment's start onto
the edit's offset. That segment then stores the state after the deleted bytes, which is wrong for
the text now before it. S-B's full-relex check caught exactly this (`ffc9460e`). Starting from a
clean segment's end state removes the case by construction.

Every clean segment before the first dirty part is correct, by induction from the block's start:
rule 4 chains each one's start to the previous one's end. Two equal states lex equal text alike,
because a lexer is a pure function of its state and its line (R-HL, HL-PIPE-1). So the stop is
never early.

### D5. The main thread relexes within its budget; the background task goes on

`batch` splits the work as D10 of code highlighting does, with segments in place of blocks:

- the main thread relexes the dirty parts the splices meet, in document order, while the bytes it
  lexed stay within `MAIN_THREAD_BUDGET`. It stops at a line end. It publishes the segments it
  finished, each with its seam;
- what remains dirty stays dirty: a gap, or segments without a tag. The next plan finds it again;
- a pending part goes to the buffer's one background task, as today.

For each pending part, `Backlog` holds the restart offset, the start state and the content lines
from there to the block's end. It also holds the stored start states of the held segments after
the part. So the task stops at convergence too. `TASK_BYTES` bounds the bytes one task lexes, at a line end.

The landing is today's (code highlighting D10, steps 1 to 5). A segment a splice reached since
lands nothing (S2b deviation 1). Step 5's plan finds it dirty and sends it on.

### D6. Re-tiling after a relex

A relex re-tiles exactly the run it lexed, from its start to its stop:

- **Split.** The run is cut by D1's greedy rule, from its start. So a segment that grew past
  `2 × SEGMENT_TARGET` by typing splits at its next relex.
- **Merge.** When the run's last segment would be under `SEGMENT_TARGET / 2` and a next segment
  exists in the block, the relex goes on through that segment. Its tokens do not change, and it
  costs at most `2 × SEGMENT_TARGET` more bytes. The two become one segment, cut again by the
  split rule.

The stop of D4 then moves to the segment after the merged one. Without the merge, each relex could
leave one short segment at its stop, and their number would grow with editing.

### D7. Closers recover

Today Rust and JavaScript pop a nesting entry only when the closer matches the top
(`rust/nesting.rs`, `javascript/symbols.rs`). A typed `foo(` leaves a `Paren`. A later `}` pops
nothing, so every later state differs, to the block's end.

The rule: **a closer pops down to and through the innermost entry it matches. It never pops past
a text context. With no such entry, it pops nothing.** A text context is an entry whose inside is
text: `Template`, `JsxTag`, `JsxClosingTag`, `JsxText`, `Script`, `Style`.

| Lexer | `)` matches | `]` matches | `}` matches |
|---|---|---|---|
| Rust | `Paren` | `Bracket`, `Attribute` | `Brace` |
| JavaScript, TypeScript, TSX | `Paren`, `Condition`, `Params` | `Bracket` | `Brace`, `TypeBody` |

What does not change:

- `>`: generic lists keep their three disciplines (SYNTHESIS.md section E; S4 deviations 16
  to 20);
- a nesting past depth 16: an opener there stores no entry, and a closer pops one unknown entry,
  matching nothing (code highlighting D2);
- Python, JSON, Bash, CSS and HTML: their closers are unchanged. Their convergence is unmeasured.

What changes, on malformed code only. In Rust, an attribute whose `(` is not closed:

```rust
#[derive(Debug]
fn f() {}
```

Today `]` meets a `Paren` on top and pops nothing. The attribute stays open, and every identifier
to the block's end is `Attribute`, `fn` included. With recovery, `]` pops the `Paren` and the
`Attribute`. `fn` is a `Keyword` again on the next line.

In JavaScript, a call left open inside a function:

```js
function f() {
  g(a, b
}
```

Today `}` meets a `Paren` on top and pops nothing. The `Brace` and the `Paren` stay open to the
block's end, so every later line state differs from the well-formed one. With recovery, `}` pops
both. Which later tokens change depends on the entries a JavaScript class reads: a `Condition`, a
template, a JSX element. The test pins the state, not a colour.

On well-formed code nothing changes. S-B found 0 token differences on both unedited fixtures (Rust
0 of 30,064, JavaScript 0 of 36,569), and the crate's 292 tests passed with recovery on.

**Does it stand alone?** It needs no segment, and it changes no speed. Alone, in Rust, a user
sees one change, on malformed code only: an attribute whose bracket is closed while a `(` inside
it is open. The example above is that case. Today `fn` and every identifier below it, keywords
included, take the `Attribute` colour to the block's end (`rust/nesting.rs`, `close`;
`rust.rs`, `identifier`, which tests the open attribute before the keyword list). With G1 the
next line colours as usual. A plain unclosed `foo(` followed by `}` changes the line state but,
by reading the Rust lexer, no colour: Rust reads the stack's top only for generic lists and
attributes. This reading comes from the code. G1 checked it on one sample only (Slices, G1, As
built); no test pins it. As built, a second shape recovers too: a closer that pops past an open
attribute ends it. In `{ #[a( }` the `}` ends the attribute, and so does the `}` after a
multi-line `#[cfg_attr(` with a typo inside it; `fn` on the next line is a `Keyword` again. So G1
alone buys two visible fixes, both for an attribute left open. The segments decision does not
cover it: it opens as its own small lane only on the lead's or the owner's word.

**The TypeScript freeze.** TypeScript and TSX run JavaScript's lexer (code highlighting D15).
The JavaScript rule therefore changes TypeScript's output on malformed code. D15 forbids that
until the owner lifts the freeze. A rule for JavaScript alone would need a dialect check beside
the rule: a patch by the contract's bar. So the JavaScript row waits for the owner (open question
2). Without it, JavaScript converges within one segment for 92.6 % of keys, under S-B's 95 % gate.

### D8. One state type per language: not in this design

The audit proposed one `Clone + Eq + Hash` state per language, with a growable stack under a large
cap (R-HL, "If nothing decided were binding", point 2; HL-LEX R3). This design keeps `LineState`
as it is: `Copy + Eq`, fixed size, a stack of 16.

- Segments need a state that is cheap to store and to compare. `LineState` is both, and S-B
  passed with it.
- `Hash` is not needed: seams compare states, they do not hash them (D2).
- Depth past 16 is lossy but deterministic, so convergence holds (R-HL, HL-PIPE-1).
- A growable stack moves the cliff, it does not remove it: 256 KiB of `(` would store about
  8.5 MB of states (R-HL, HL-LEX R3). A cap stays either way.
- Nine state types touch every lexer, the frozen TypeScript one included (D15).

If a later lane builds it: an enum `State` with one variant per language, each `Clone + Eq`, the
stack a `Vec` capped at 256 entries, and `Seam` holding `State`. The roadmap keeps its row.

### D9. One long line: one segment, `LINE_LIMIT`, and no `BLOCK_LIMIT`

A line cannot be cut: a lexer restarts only at a line start. So a long line is one segment,
together with the lines before it in that segment.

- **`LINE_LIMIT`** is 262,144 bytes, today's `BLOCK_LIMIT` value, set by the same rule: one
  segment's landing within 4 ms (code highlighting D10). It lands at 256 KiB in 2.59–2.61 ms and
  fails at 512 KiB in 5.78–5.90 ms, dense, after the publish fast path.
- **A segment over `LINE_LIMIT`** is lexed for its end state and lands with no marks. Its lines
  keep `md_code_block`. The lines after it colour.
- **Its lex** exceeds `MAIN_THREAD_BUDGET`, so it runs in the background task: 2.07 ms for a
  256 KiB minified line [S]. A keystroke on another line of the block lexes 2,901 B [S].
- **`BLOCK_LIMIT` goes.** A block of any size is tiled. Its landings are bounded by `TASK_BYTES`
  per task, so a 1 MB block lands in about 32 tasks of at most 0.5 ms each.
- **The open's skip goes.** Today the open function gives no chunk to a block over
  `MAIN_THREAD_BUDGET`, so one block cannot spend the deadline (code highlighting D8). With
  segments the open checks the deadline at each segment's end. A block cut by the deadline lands
  its first segments; the rest is a gap that the background task fills.

### D10. Colour apart from glyph shape removes the opener's cost

The lane "colour apart from glyph shape" (incremental draw spec D13 on branch `da-colour-apart`)
keys a line's shape on its text, fonts, size and wrap. A recolour then costs paint runs, not
shaping. It removes the cost a user feels on a typed opener: 12.09 → 1.28 ms on opening and
51.63 → 2.38 ms on closing in a 64 KiB block [Q].

Segments do not remove it. An opener changes the state at every later boundary, so the relex and
the recolour run to the block's end. After colour-apart, the lex left in that frame is at most
313.7 µs at 64 KiB [L]. Segments would save the bytes before the edited segment: on average about
half of it. The two lanes are independent. Colour-apart comes first.

### D11. The model test checks the tiling and every stored state

Code highlighting D12's model test stays: after each step, the layer's marks equal a fresh
colouring. It gains two checks, from S-B's `Segmented::check`:

- every block with a known language is tiled by clean segments (D3);
- every seam's start and end states equal a full lex's states at those offsets.

Its edit generator gains the three seam cases of D3, typed openers and their closers, and blocks
over `2 × SEGMENT_TARGET` and over `TASK_BYTES`.

## Zed as the reference

Read for data only, `vendor/zed-reference` at `a1f2e21`.

- **Parse.** Zed reparses with tree-sitter, incrementally. It blocks the main thread up to
  `sync_parse_timeout`, 1 ms, then parses in the background, one task per buffer
  (`crates/language/src/buffer.rs:1177-1181`, `1943-2019`). The tree carries what a line state
  carries here.
- **Highlights are pulled per row chunk, for the drawn range.** `cached_highlight_runs`
  (`buffer.rs:4205`) walks the row chunks that meet the range: 50 rows each
  (`MAX_ROWS_IN_A_CHUNK`, `buffer.rs:159`). It computes a chunk's runs on first use and caches
  them by chunk id.
- **The cache drops at every version.** `reparse` calls `invalidate_tree_sitter_data` when the
  version moved (`buffer.rs:1944-1946`, `1906-1917`). So each keystroke recomputes the visible
  chunks' runs.
- **A chunk over 64 KiB is not cached.** `MAX_BYTES_TO_HIGHLIGHT_IN_A_CHUNK` is
  `4 * MAX_BYTES_TO_QUERY` (`buffer.rs:160`; `syntax_map.rs:30`, 16 KiB). Past it,
  `cached_highlight_runs` answers `None`.
- **Markdown code blocks.** Zed's markdown view highlights each block whole
  (`crates/markdown/src/markdown.rs:1752-1768`). A block over 512 KiB skips the text highlight
  cache and is computed every time (`crates/language/src/language.rs:1162`;
  `crates/language_core/src/highlight_cache.rs:14-16`).

So Zed bounds highlight work per keystroke by the screen, not by the block.

Deviations, each with its reason:

1. **Push, not pull.** Inkra computes marks when the text changes and publishes them. Pulling per
   drawn range reverses decoration layer D4. R-HL rejected it as (c): it needs tree-sitter's tree
   or a lexer state cache inside the layout.
2. **Stored line states, not a tree.** A line lexer has no tree. Its state at a line start is all
   it needs to restart, so a seam stores it (D2).
3. **Segments in bytes, not in rows.** The cost a segment bounds is its landing's marks, which
   grow with bytes (D9). A row count would leave a 256 KiB line in one 50-row chunk anyway.
4. **Clean segments survive an edit.** Zed drops every cached chunk per version and recomputes
   the visible ones. Inkra keeps every segment the relex did not reach, because it pushes the
   whole note's marks, not the screen's.

## Decisions overturned

Building this overturns, in the code highlighting spec:

- D6's invariant "for each current code block, one chunk of exactly its range", and deviation 6's
  "the layer holds only block chunks": a block holds a tiling (D3).
- Deviation 7, the opaque `u64` tag: the tag is a type parameter (D2). It also changes the
  decoration layer's `Layer<S>` to `Layer<S, T>`.
- D7's "the plan reads no text": rule 3 reads one byte per segment.
- D8's skip of a block over `MAIN_THREAD_BUDGET` at open (D9).
- D10's `BLOCK_LIMIT` as a bound on a block; the bound moves to a segment as `LINE_LIMIT` (D9).
- D4's "Malformed code": a mismatched closer recovers (D7).
- "Deviations from Zed", third point, "the whole block relexed per keystroke".
- The Deferred row "A partial relex from the edited line": this spec is that item.

## Slices

Each slice is vertical and ends green on `./scripts/check.sh`. Mutants run on each slice's diff,
by the commands of `CLAUDE.md` for `inkra-highlight` and `inkra-editor`. No slice starts before
the owner answers open question 1. G1 can be built alone (D7, "Does it stand alone?").

1. **G1, recovering closers, Rust.** D7's rule in `rust/nesting.rs`, and `LineState::pop_to`.
   - Red first: `#[derive(Debug]` then `fn f() {}` on the next line: `fn` is a `Keyword`. It fails
     at the base: `fn` is `Attribute`.
   - Gate: 0 token differences on the unedited Rust fixtures, by a test that lexes
     `rust-5000.txt` with and without the rule.
   - The JavaScript row joins this slice only if the owner lifts D15 for it (open question 2).
     Its red test: after D7's JavaScript example, the line state equals the state after
     `function f() {}`. It fails at the base, where the `Brace` and the `Paren` stay.
   - **As built, 2026-12-05, Rust only** (branch `da-hl-closers`). The red test failed at the
     base as stated: `fn` at 16..18 was `Attribute`. `LineState::pop_to` pops down to and
     through the innermost stored entry a predicate accepts; `close` in `rust/nesting.rs`
     drops the generic lists first, as before, and `>` keeps its own path.
   - Amendment: the rule pops past an `Attribute`, which is no text context. So in
     `{ #[a( }` the `}` pops the `Paren`, the `Attribute` and the `Brace`, and the attribute
     ends. The `}` is `Punctuation`: a closer is `Attribute` only when the entry it matched is
     the attribute's. Rust pushes no text context, so the text-context bar is not built; the
     JavaScript row adds it.
   - Unchanged: past depth 16 a closer still pops the unknown top, one entry.
   - The gate: `recovery_changes_no_state_on_the_unedited_fixture` lexes `rust-5000.txt` step
     by step and compares each closer's state with the state the old rule leaves, written in
     the test. Equal states at every closer give equal tokens. No product switch holds the old
     rule. Once, by hand, the tokens of both builds were diffed: 0 of 30,064 differ. A sample
     with `foo(a, b` then `}` showed no token change either.
   - Mismatched closers are generated by a new proptest: any openers, a closer's opener,
     openers it does not match, then the closer leave the state of the first openers. The
     model test's generator holds no bracket; it was left so, since it compares the lexer with
     itself.
2. **G2, segments on the main thread.** D1 to D4, D6 and D11: `Layer<S, T>`, `Seam`, the tiling
   in `batch`, the relex and its stop, re-tiling. Blocks over the budget still go whole to the
   background task as today, and `BLOCK_LIMIT` still holds.
   - Red first, against the real `Layer`, one test per seam case of D3. Each fails on a plan that
     checks rules 1 and 2 only: the typed byte stays uncoloured, the mid-line start keeps stale
     marks, the deleted segment leaves a wrong state.
   - The model test with D11's two checks, seen red with rule 4 removed.
   - An `app` test: a keystroke in a 32 KiB block publishes one segment, and the next frame shows
     the typed byte's colour.
   - Bench, new: `pending_block`'s `shift` at 4, 32, 64, 100 and 250 KiB, today's layer against a
     segmented one; a `segment_keystroke` group, the main thread's catch-up, relex and publish of
     one key at 32, 100 and 250 KiB. Gate: median at most 100 µs at 250 KiB, three runs under
     the lock. Kill: over 200 µs, the slice stops and reports.
3. **G3, background segments and no `BLOCK_LIMIT`.** D5 and D9: the backlog from a restart state,
   convergence in the task, the open without its skip, `LINE_LIMIT`.
   - Red first: a 1 MB Rust block colours after `run_until_parked` (today it stays grey). A
     segment over `LINE_LIMIT` lands no marks, and the line after it colours. The open lands the
     first segments of a block over the budget before the deadline.
   - Bench: the landing bench's `landing_block_limit` becomes a one-segment case and re-derives
     `LINE_LIMIT` by the 4 ms rule; `landing` keeps at most 0.5 ms at `TASK_BYTES`.
   - `layout/quote` gains 100 and 250 KiB blocks, to fill the table's unmeasured cells.

## Open questions

1. **Build segments at all?** Example: a note holds a 300 KiB pretty-printed JSON block. Today it
   is grey; with G3 it colours. A keystroke in a 100 KiB Rust block costs 0.39 ms of main-thread
   highlight work today, against about 0.05 ms with G2: no user feels either. Recommendation:
   not now. Merge colour-apart first, which removes the felt cost. Build G2 and G3 when a note in
   a vault the owner uses holds a block over 64 KiB, or when he wants colour past 256 KiB.
2. **Lift the TypeScript freeze for the closer rule alone?** Example: in a `ts` block,
   `foo(a, b` then `}` on the next line. Today every later state differs to the block's end; with
   recovery the `}` closes both. Recommendation: lift it for D7's rule only. It changes no token
   on well-formed code (S-B), and JavaScript misses the 95 % gate without it.
3. **A segment over `LINE_LIMIT`: lex it for its state, or stop colouring there?** Example: a
   block holds a 400 KiB minified line, then 50 lines of readable code. D9 lexes the line in the
   background whenever a relex reaches it, about 3 ms by [S]'s rate, so the 50 lines colour.
   Stopping there costs nothing but leaves the 50 lines grey. Recommendation: lex it, as D9 says.

## Unverified

- No bench ran for this spec. The machine-wide lock was held by another lane (`da-w1`) at 21:37,
  and no conclusion rests on a figure still missing.
- The publish and the shift of one segment are unmeasured. The 0.05 ms per plain key is an
  estimate: 31 µs of lex [S] plus a shift near 8 µs, linear from [P].
- [S] times are bytes × a rate, with no publish, map or shaping. [L] and [S] measured the same
  fixture at rates twice apart.
- S-B's JavaScript fixture is the bench's 22-line sample cycled to 5,000 lines; only its odd
  lines were replayed. The repo holds no real JavaScript file.
- Convergence in Python, JSON, Bash, CSS and HTML is unmeasured.
- No real malformed code exercised recovering closers: neither fixture holds a mismatched closer.
  Since G1, generated Rust lines with mismatched closers do (Slices, G1).
- The typed byte's uncoloured frame in blocks over 64 KiB is inferred from code highlighting D10
  ("typed bytes show `md_code_block`"), not seen in a shot.
- The colour-apart figures come from an unmerged branch, measured on a shared machine.
- D6's merge rule never ran. S-B's spike split segments but never merged them.
- `LineState`'s 56 bytes are estimated from its fields, not measured with `size_of`.

## Rejected alternatives

- **A hash of the start state in the `u64` tag** (R-HL, point 3). A hash cannot restart a lex, and
  its collision is the one wrong early stop. Storing the state costs about 7 KB per 256 KiB.
- **Line-start chunks without stored states.** They bound the landing and the shift, and would
  lift `BLOCK_LIMIT`. But every keystroke would relex the whole block in the background and land
  it whole: at 1 MB, about four times the 250 KiB landing, near 1.4 ms of main thread, estimated.
- **Pulling marks for the drawn range, as Zed does.** Rejected as R-HL's (c): it reverses
  decoration layer D4.
- **One state type per language, now.** D8.
- **Recovering closers on `>`.** Generic lists keep their disciplines; SYNTHESIS.md section E
  found that one predicate would break pairing.
