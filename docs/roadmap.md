# Roadmap — deferred work, and what brings it back

Nothing here is scheduled. Each item was taken out of a shipped plan on
purpose, and each carries the **trigger** that makes it worth doing. An item
with no trigger fired is code without a reason.

Sizes are estimates for one person at this repo's verification bar: proptest
over edit sequences in `text`, one `simulate_keystrokes` test per binding,
`check.sh` green, and a manual render pass because `check.sh` renders nothing.
They are estimates, not commitments — multi-cursor carries most of the
uncertainty, for reasons given below.

## Editor

| Item | Trigger | Estimate | Blocked by |
|---|---|---|---|
| ~~Horizontal scroll and reveal~~ | **Closed 2026-09-23, by removal.** Soft wrap leaves no right edge to lose the caret past. | — | — |
| ~~Soft wrap~~ | **Shipped 2026-09-23.** Its trigger was the one above: a pasted URL. | — | — |
| ~~One shape per keystroke~~ | **Shipped 2026-09-28.** A frame reuses the layout its inputs already produced, a reload included; see Measurements below. | — | — |
| Virtualization | After incremental layout ships, a profile on a real note shows a full rebuild above 16 ms on a common gesture: open, tab switch, theme switch, resize below the column cap, a structure edit. A keystroke and a caret move rebuild only their dirty lines (`superpowers/specs/2026-11-15-incremental-draw-runs-design.md`, D11 and "Alternative considered"). **Met 2026-12-05 on real notes**: a bind, which an open and a tab switch make, shapes every line cold, 1.9–4.2 ms per KB on the repo's specs, 126 ms at 50 KB. The 28–157 ms quoted here before were gpui line-cache hits. Spike S-A, rows from per-char width tables with a width pass inside the opening frame, was killed. Spike S-A2, a first frame that shapes one screen with exact rows after, decides the shape (design audit 2026-12-05). | 6–9 d | spike S-A2 |
| gpui's pin moves past `0c0ff0988182` (upstream, 2026-12-02), which reuses one `CTFont` per font and size in the macOS layer | The owner decides, once a trial bump on its own branch shows what moved on screen. What the fix removes: `superpowers/specs/2026-11-15-incremental-draw-runs-design.md`, "Alternative considered", the bind | unsized | — |
| Incremental parse | After incremental layout, `parse` is the keystroke's floor: 1.4–5.1 ms at 500 KB by markup density, the whole note on every edit. A profile on a real note shows it costing a frame (`superpowers/specs/2026-11-15-incremental-draw-runs-design.md`, open question 4, 1.4–2 ms on its notes; `superpowers/specs/2026-11-19-list-editing-design.md`, History, `markdown_parse/500000` 5.13 ms). | unsized | — |
| Multi-cursor | No trigger identified yet. | 4–6 d | — |
| ~~Reveal in prepaint~~ | **Shipped 2026-09-29 (tabs S0)**: a waiting scroll resolves in `TextElement::prepaint`, the element shifts its own paint by the offset it wrote; the flash and the deferred notify are gone (`superpowers/specs/2026-09-29-tabs-design.md`, As built (S0)). | — | — |
| `TextElement` owns its vertical scroll: an anchor (`TopLine`, as Zed's `ScrollAnchor` in its `ScrollManager`) becomes the source of truth instead of the `div`'s pixel offset, which removes `text_top`, the prepaint shift and the only-child invariant (`superpowers/specs/2026-09-29-tabs-design.md`, As built (S0)) | A resize shifting the text under the viewport is reported, or virtualization needs the visible rows before layout | 1–2 d | — |
| Clipboard and undo in `NameField` (`cmd-c`, `cmd-x`, `cmd-v`, `cmd-z`, `cmd-shift-z`). Since `TextInput` (`superpowers/specs/2026-09-29-text-input-design.md`), a move of their bindings from `EditorView` to `TextInput` and of their handlers to `text_input/actions.rs` | Someone reaches for them in a name field | 0.5 d | — |

### Soft wrap and horizontal scroll

Soft wrap shipped on 2026-09-23 and closed the horizontal item without building
it: a line longer than the 70 `ch` column paints on several rows, so no line
reaches the right edge. The design, what red/blue review changed in it, and
the edges it accepts — End stopping one character short on a mid-word wrap, a
resize shifting the text under the viewport — are in
`superpowers/specs/2026-09-23-soft-wrap-design.md`, with a Deferred table of
its own.

### Measurements, 2026-09-24

Release build, Apple M5 Pro. `parse` comes from
`cargo bench -p inkra-markdown`. The keystroke figures come from a throwaway
off-screen scene: one character typed at the top of a synthetic note, each
phase timed around its call, then the timers removed. The note repeats one
markdown section: a heading, styled prose, links, a quote, a list and a fence.

| Note | `parse` | `reshape` | `measure`, twice | Keystroke, dispatch to paint |
|---|---:|---:|---:|---:|
| 5 KB, 218 lines | 37 µs | 0.4 ms | 0.2 ms each | 1.0 ms |
| 50 KB, 2,162 lines | 0.35 ms | 3.3 ms | 2.5 ms each | 10.5 ms |
| 500 KB, 21,602 lines | 3.5 ms | 32 ms | 27 ms each | 115 ms |

Every cost is linear in the note, and shaping dominates parsing about 20 to 1.
A keystroke shapes the whole note three times:

- `EditorView::reshape`, to reveal the caret.
- `request_layout`'s measure, in taffy's `MinContent` sizing pass. It shapes
  at the widest column, then reports a width of 0 and discards the layout.
- The same measure in the definite pass. It shapes at the width `reshape` just
  used, from the same buffer and selection.

The two redundant shapes went on 2026-09-28. `DocumentLayout` records what
it was shaped from, so the measure reuses `edit_buffer`'s layout when those
inputs still hold. Taffy's intrinsic-width queries now shape at the last
width, not the widest one. Measured again with 20 keystrokes through the
off-screen harness, which draws a frame before each keystroke:

| Note | Before | After |
|---|---:|---:|
| 5 KB | 0.69 ms | 0.34 ms |
| 50 KB | 6.68 ms | 2.51 ms |
| 500 KB | 81.4 ms | 27.9 ms |

The 16 ms frame budget now holds up to about 290 KB. Past that, only
windowed shaping helps.

After the 2026-11-02 perf batch (S4), a typed key costs 0.23, 0.82 and 11.4 ms
and an idle draw 0.050, 0.048 and 0.057 ms at 5, 50 and 500 KB; the idle draw no
longer grows with the note (`superpowers/specs/2026-11-02-perf-batch-design.md`).

### Virtualization

Soft wrap has shipped, so rows are no longer one `line_height` per line and
`uniform_list` is out. It is a custom windowed element that shapes visible rows
only — the same conclusion markdown live preview reaches independently, per the
modular architecture design doc. Since incremental layout, a keystroke or a
caret move shapes only its dirty lines. The whole-document work left is the
parse, the O(lines) placement pass, and the full rebuilds in the row above.

### Multi-cursor

`Selection` is one range by construction, so this is a change across all three
crates: a selection collection with overlap merging, every `EditorState`
operation applied per selection in descending offset order, and undo grouping
across N carets.

The genuine risk is the IME, not the editing. The macOS input protocol assumes
a single `marked_range`, and `EntityInputHandler` is written against that
assumption throughout `input.rs`. What composition should even mean with N
carets is an open question here, not a known design being typed in.

## Vault

`inkra-vault` ships open, list and save. Saving is atomic — a temp file renamed
over the destination — and a note writes itself on a timer, on a note switch,
and as the application quits, not only on `⌘S`. A write that finds the file
changed underneath it preserves those bytes beside the note before replacing
them, so no write destroys what it did not put there.

Create, rename and delete landed on 2026-09-22. The vault is no longer
read-only: a note or a folder can be made from the tree, renamed in place, and
a note moved to the platform Trash. Every filesystem operation on one note is
ordered on that note's chain, so a rename cannot be overtaken by a write
decided before it. Deleting a *folder* is the one part left out, with its own
trigger.

The file watcher and diff-based reload landed on 2026-09-28: the vault follows
the disk, a clean open note reloads, and a note deleted on disk stays open. See
`superpowers/specs/2026-09-27-file-watcher-design.md`.

What the vault still leaves out — serializing writes *across* notes, buffer
eviction, and reporting a failed open — is recorded
with a trigger each in the Deferred table of
`superpowers/specs/2026-09-20-inkra-vault-design.md`.

One item stays out of that table, because its trigger is another spec. A save
inside a folder whose `Fs::rename` runs fails with `NotFound` and keeps its
text (`superpowers/specs/2026-11-02-quit-and-failures-design.md`, Q7, edge
cases left). Closing it takes a rename exclusive with every own `Fs` call on a
vault path, with those calls shared among themselves: a read-write lock whose
read side every save takes. **Trigger:** building the tree organizer
(`superpowers/specs/2026-11-11-tree-organizer-design.md`), whose folder moves
make the window routine.

The unnamed launch buffer has left that table. It is closed, by removal rather
than by saving: a launch with no note builds no editor at all, and `AppShell`
renders an empty state, so there is no untracked buffer left to lose. See
`superpowers/plans/2026-09-21-empty-state.md`. Half of what that empty state
could not name is now real — `⌘N` makes a note from anywhere in the window —
and so is the other half: `⌘O` opens a folder as the vault.

What conflict detection did **not** close is the clean note. A buffer with no
unsaved edits never reaches a write, so it never reaches the check, and a note
changed on disk kept showing stale text until it was reopened. The watcher
closed that gap on 2026-09-28. See `superpowers/specs/2026-09-21-conflict-detection-design.md` for
what the check covers, and for the two gaps it leaves open inside its own
scope — the window between the stat and the rename, and two writes inside one
timestamp granule that happen to share a length.

Not repeated here, for the same reason as the section below: one table, one
place to change it. Read the trigger before building any of them; several look
independent and are not.

CRLF normalization has left this document. Its trigger was "file I/O or a paste
action, whichever lands first", and file I/O landed: `Fs::load` normalizes
before text can reach a `Buffer`. The CRLF *round-trip* — preserving a file's
original line endings on save — is a different item and is in that same
Deferred table.

## Markdown

Live preview shipped on 2026-09-23, in three slices: styled source,
concealment, then heading sizes. Slice 5, on 2026-09-24, hangs a revealed
heading's `#` in a margin left of the text, so revealing a heading moves no
text. Syntax hides except on the element the
caret or selection touches. The design, and each edge the implementation corrected, are in
`superpowers/specs/2026-09-23-markdown-live-preview-design.md`, with a
Deferred table of its own.

| Item | Trigger | Estimate |
|---|---|---|
| ~~Measure slice~~ | **Done 2026-09-24.** Figures under Editor, Measurements. | — |
| ~~Checkboxes, a bar for quotes, code-block background with hidden fences~~ | **Shipped 2026-11-21.** Specced in `superpowers/specs/2026-09-30-markdown-blocks-design.md`: a gutter, not only a quad per row. S1 (quote gutters and bars) merged (#56). Code blocks respecced and built 2026-11-07 in `superpowers/specs/2026-11-07-code-blocks-design.md` (C1–C3). Its S3, tasks, was respecced as task boxes and built 2026-11-16 to 2026-11-21 (T1–T6d, `5bf792f1` to `49d1f49d`) in `superpowers/specs/2026-11-16-task-boxes-design.md`. | — |
| ~~Clickable links~~ | **Shipped 2026-09-24**, with `inkra-index` and the backlinks panel. ⌘-click and ⌘↵ follow a link. See `superpowers/specs/2026-09-24-links-and-backlinks-design.md`, whose Deferred table holds what links left out. | — |
| Inline images | Images need an element beside text. | — |
| ~~Code blocks: horizontal scroll per block, a wrap setting~~ | **Shipped 2026-11-07** (`98b4acfd`): a long code line scrolls sideways, and the `code_block_wrap` setting wraps it instead. See `superpowers/specs/2026-11-07-code-block-scroll-design.md`. | — |
| ~~Code blocks: highlighting~~ | **Shipped 2026-11-16**, S1a to S4: our own lexers in `inkra-highlight`, neither tree-sitter nor syntect. See `superpowers/specs/2026-11-14-code-highlighting-design.md`, whose Deferred table holds what highlighting left out. | — |
| Highlighting: one literal dispatch shared by the TypeScript lexer and its generic-list walk | The owner lifts the TypeScript lexer's freeze (code highlighting spec, D15). It closes the three forms a walk without the lexer's state gets wrong: a regex (look-behind), a template nested in `${…}`, a pairing started inside `${…}`. Rust has it since HL-B2; code highlighting spec, S4 deviation 16. | — |
| Highlighting: segments of about 4 KiB inside a block, each with a stored end state; closers that recover; one state per language. The code highlighting spec's Deferred row "A partial relex from the edited line" is this item | Spike S-B passes: at least 95 % of replayed typed keystrokes on Rust and JavaScript converge within one segment, with recovering closers if needed, and an insertion at a segment's first byte reaches a chunk (design audit 2026-12-05, R-HL). **Met 2026-12-05**: 97.9 % on Rust and 96.1 % on JavaScript with recovering closers; a typed opener still relexes to the block end. **Specced, not built** (decision of 2026-12-05, the owner's to reverse): no felt keystroke gets faster. **G1 built 2026-12-05**: Rust closers recover (spec D7); the JavaScript row waits on D15's freeze. Reopens when a block over 64 KiB in a used vault shows a typed byte's uncoloured frame, or blocks over 256 KiB are wanted in colour. See `superpowers/specs/2026-12-05-highlight-segments-design.md` | 6–8 d, then 2 d for the per-language states |
| Highlighting: colour apart from glyph shape. A line's shape keys on its text, fonts and wrap; a recolour swaps colour runs onto the carried shape. The decoration layer spec's Deferred row "repaint without reshape" is this item | A measurement shows a publish's reshape costs a frame. **Met 2026-12-05**: the frame after a closing quote in a 64 KiB code block costs 33.6 ms (`superpowers/specs/2026-11-15-incremental-draw-runs-design.md`, As built) | 2–3 d |
| Code blocks: copy button on hover, editing comforts (Tab, closing fence, Enter keeps indent) | Asked 2026-11-07; the button needs a per-block hover state. | — |
| List editing: a split inside indented code keeps the code's indent on the new line | The owner asks for it, or the J2 judge of `⇥` lands. Today the written prefix's width decides the tail's kind (`superpowers/specs/2026-11-19-list-editing-design.md`, Known limits). | — |
| List editing: the parse tells fenced code from indented code, so the judge sees a fence a split opens before indented code | The owner asks for it, or the J2 judge of `⇥` lands. Same spec, Known limits. | — |

Known limits, accepted:

- Revealing an inline element shifts the text after it on the same row, as
  in Obsidian. A heading's `#` hangs instead, except inside a quote or a list
  item, or indented.
- A heading's closing ` ##` stays visible, dimmed.
- Selecting up to the middle of a `**` and typing leaves the other delimiter.
  Backspace after a revealed element deletes its last delimiter character.
- Images, quotes, task boxes, code fences, tables and frontmatter keep their
  syntax, dimmed.
- Debug builds overstate shaping cost about 30×; measure in release.

## Application

`inkra-vault`, `inkra-markdown` and `inkra-index` exist now. Where full-text
search, panes, tabs and the command palette land is recorded in the "Where
future work lands" table of
`superpowers/specs/2026-09-20-modular-architecture-design.md`. Not repeated
here, so the two cannot drift.

- A note activation that lands after a rename field opened (from the tree's
  `enter`, or the palette's `Rename` while a load is held) takes focus from the
  field; the field stays open and keys go to the note. Fix by data: record the
  focus at activation, and move it on landing only if it has not moved since,
  keeping quick open's dismiss-lands-on-the-note. **Trigger:** a load slower
  than a keystroke (a network or synced vault, or a note large enough that
  `open_note` takes over ~100 ms), or the first report of a name typed into a
  note.
- A click elsewhere during a rename leaves the name field open without focus:
  commit or cancel on blur. This predates tabs: gpui's `track_focus` on the
  tree takes the focus on any press inside it. **Trigger:** the first report
  of a name field left open.
- The session file's folder comes from a platform data directory, not the
  macOS path `$HOME/Library/Application Support` that `bootstrap::launch`
  joins today (`superpowers/specs/2026-09-30-restore-tabs-design.md`, R1).
  **Trigger:** a non-macOS build.
- A dock's view strip has no `⋯` overflow button listing the hidden views
  (`superpowers/specs/2026-11-05-splits-design.md`, D4). Two views and fixed
  dock widths never overflow a strip. **Trigger:** a third view, or resizing a
  dock.
- A backlinks row and a `⌘⇧F` hit draw their line's markdown raw:
  `[[International System of Units|SI]]`, with its brackets and target. On a
  note where most lines hold a link, both panels read as source, not text.
  Fix in `LitText::context` (`superpowers/specs/2026-09-29-row-text-design.md`):
  draw a link as its label, and move the lit ranges with the dropped bytes.
  **Trigger:** met 2026-11-08, on a vault converted from Wikipedia for the
  README demo.
- The backlinks panel draws every row and reads only the first 1,000 sources
  (`superpowers/specs/2026-11-08-backlink-context-on-demand-design.md`, B8):
  the rows past them show their name only. Fix with a virtual list that reads
  the sources of the rows it draws. **Trigger:** a note with more than 1,000
  backlinks.
- The launch runs every due feature activation in one foreground turn, so a
  present cannot slip in between two
  (`superpowers/specs/2026-11-12-feature-registry-design.md`, D6). The turn
  counts in the launch line's `longest turn`. Fix: one due activation per
  foreground turn. **Trigger:** the feature count grows.

### File kinds

Taken out of `superpowers/specs/2026-11-06-file-kinds-design.md`.

- Images drawn inside the note text: embeds rendered. **Trigger:** the first
  inline embed request.
- Assets in `⌘P` and in `recent`. **Trigger:** `⌘P` lists assets.
- Zoom and pan: `FileView { Note(ViewState), Image(zoom, pan) }` replaces
  `OnFile`'s `ViewState`, and its parked twin `ParkedView`. **Trigger:** the
  spec names none.
- Reload of a shown image changed on disk: key `Images` by `(EntryId, Mtime)`.
  **Trigger:** an external image editor workflow.
- Open with the system app, from a context menu, with an allowlist of
  extensions, behind a recorded seam. One click must never run a `.command`.
  **Trigger:** the first non-image kind users ask for.
- Galleries and a bounded image cache (LRU with a byte budget). **Trigger:**
  more than one image drawn per group.
- Bases: typed frontmatter, a property column in the index, a structured
  query beside `find_notes`, a table view. **Trigger:** the spec names none.
- A tab's icon from its `FileKind`; a tab draws its title and indicator only.
  **Trigger:** a second viewable kind lands, or users mix note and image tabs.

## Startup performance

Paused on 2026-09-26 by the user: slices 5–7 took the first frame from
489–514 ms to 125–138 ms and indexing from 5.5–10.2 s to about 0.95 s at
50,000 notes (figures in `superpowers/specs/2026-09-24-search-design.md`,
`2026-09-25-open-first-design.md` and `2026-09-25-smart-quick-open-design.md`).
Two levers were identified: one is refuted, the other is a product choice.

| Item | Trigger | Estimate |
|---|---|---|
| ~~Overlap loads with parsing~~ | **Refuted 2026-11-06 by measurement**: the loads are bound by macOS's `open`, not by slot latency. See Loads measured, below | Only reading fewer files helps: row 6 of the audit table, with the corpus loaded lazily |
| ~~The window start-up floor~~ | **Profiled 2026-09-28**: a bare AppKit window with one Metal frame is on screen 156–167 ms after spawn; Inkra is 1–11 ms above it. The time is macOS's, not gpui's or the vault's, and `first frame` read ~27 ms late (it marked the second frame). **Mark fixed 2026-09-29**: it marks the first draw's start. See `startup-floor.md` | Keeping the process resident is the only lever left, a product choice |

### Loads measured, 2026-11-06

Release build, the 50,000-note `startup_vault`, warm cache, Apple M5 Pro
(6 performance and 12 efficiency cores), 5 launches per setting. A throwaway
probe timed each phase; it is not in the tree. Other builds ran on the machine
during the runs, so spreads are wide.

The loads run from about 230 ms, the scan's end, to about 1.0 s. In that
window the foreground is busy 119 ms, a landed load waits 8 µs on average
before its apply, the parse costs about 1 s of CPU across cores, and the
words merge 5 ms. Reading takes the rest: about 220 µs a file at 18 loads
at once, against about 30 µs at 2. A stack sample of the window has 7,136
samples in `__open`, about 220 in `NoteWords::parse`, 165 in `stat` and 100
in `read`.

| Setting | `indexed` |
|---|---|
| `LOADS_PER_CORE` 1, 2, 3, 4 | medians 1.29, 1.21, 1.27, 1.46 s |
| 2, 4, 6, 8, 12, 18 slots in total | 1.6 s at 2; 0.99–1.19 s from 4 up |
| Loads at `Priority::Medium` instead of `Low` | 2–8 % faster, inside the spread |
| 3, 4 or 6 reads at once behind a semaphore, parse outside it, 18 or 36 slots | 0.98–1.26 s, as without it |

A standalone program that reads the same 50,000 files, outside the app, takes
846 ms on 1 thread, 515–786 ms on 4 and 600–640 ms on 18. One `open` and an
`fstat` in place of `metadata` and `read` changes nothing. Public reports
match: warm-cache `open` on macOS is lock-bound and peaks at about 4 threads
(edi-parse issue 20, oops PR 14, ripgrep issue 2925). `openat`, `mmap`,
`F_RDAHEAD`, `F_NOCACHE` and inode order are measured null or negative
elsewhere. Inkra's ~770 ms of loads sits at that floor: no slot count,
priority or reader limit moves it.

What does move it is reading fewer files. Obsidian, Zettlr, JetBrains and
Sublime persist their index and reread only files whose stamp changed; Zed
keeps no corpus and reads only a search's candidate files. That is row 6 of
the audit table below, which also needs the resident corpus to load lazily.

## Index and search: the 2026-09-27 audit

The next quest, chosen by the user on 2026-09-27. An independent audit (advisor,
Opus) compared `inkra-index` and the search specs with tantivy, Lucene,
Meilisearch, charabia, git and Obsidian. Verdict: the word index is sound, a
small tantivy tuned for sub-microsecond inserts, and nothing forces a rewrite.
The risk is in what surrounds it. The file watcher leads, by the user's
priority: a note changed while the app runs must show in the app.

| Order | Item | Why | Fix |
|---|---|---|---|
| 1 | ~~Fast path in `IndexSync::reconcile`~~ | **Done 2026-09-27**: one build in flight, none for an mtime-only rescan, forgotten notes retried. See `superpowers/specs/2026-09-27-coalesced-reconcile-design.md` | — |
| 2 | The file watcher | External edits stay invisible until a restart; a clean open note shows stale text (Vault, above) | **W1 done 2026-09-27**: the tree, quick open, search and backlinks follow the disk. **W2b done 2026-09-28**: a clean open note reloads silently. **W2c done 2026-09-28**: an open note deleted on disk stays open under a banner, typing recreates it under its id, and a restore brings it back. Done. See `superpowers/specs/2026-09-27-file-watcher-design.md` |
| 3 | ~~`⌘⇧F` semantics, before slice 10~~ | **Done 2026-09-28**: `⌘⇧F` matches word starts after `⌘P`'s fold, reads only the notes the word index lists, and has no case or whole-word toggle. See `superpowers/specs/2026-09-28-search-word-start-design.md`. **Vault search shipped 2026-09-28**: the `⌘⇧F` picker, hits grouped by note, and a hit opens selected and in view. See `superpowers/specs/2026-09-28-vault-search-integration-design.md` | — |
| 4 | ~~Ranking key 2 (`index/src/find/rank.rs`)~~ | **Done 2026-09-28**: a text match ranks by BM25, rarity times a saturated, length-normalized count; the segment stores a length per ordinal. See `superpowers/specs/2026-09-28-ranking-idf-design.md` | — |
| 5 | ~~CJK and Thai words~~ | **Recorded 2026-09-27** in the smart-quick-open spec's Evolution table (branch `docs/cjk-limit`), with its trigger and the bigram fix | — |
| 6 | ~~Persisted index~~ | **Done 2026-11-07**: a warm launch decodes the cache and reloads only the notes whose stamp changed; `indexed` median 306 ms at 50,000 notes (1.13 s before), RSS median 164,512 kB (344,176 kB before). See `superpowers/specs/2026-11-06-persisted-index-design.md`, `benchmarks.md` and Persisted index, deferred, below. Before it: only a spec. **Measured 2026-09-28**, release, 50,000-note nested vault (`startup_vault`), warm cache, runs 2–4 of `launch-figure.sh`: first frame 172–184 ms (the window floor above, not the vault), names ready 306–318 ms, indexed 1.18–1.26 s, longest turn 2.5 ms, RSS 349–352 MB (corpus 158 MB). Until `indexed`, quick open matches names only. A persisted words index would bring text matches to about the scan's end (~0.3–0.4 s) and cost a versioned format; the files are still read for the resident corpus. Not built: trigger is a user noticing text matches arrive late | Measure cold start first: the corpus stays resident, so a warm start still reads every file and saves only the parse, about 100 ms. If built: validate by `(mtime, size)` (the scan's `Entry` has no size yet), key by path plus stamp with inode for rename pairing only, embed a format version and a fold fingerprint so a Unicode table bump cannot silently miss notes, write the cache outside the vault |
| 7 | ~~`Sidebar::rebuild` walks every entry on each vault change~~ | Measured 2026-09-28 (watcher branch review): 1.1–2.2 ms of foreground work per real vault change at 50,000 notes, even with folders collapsed, against the 0.1 ms target. An echo that changes nothing no longer reaches it | **Done 2026-09-28**: a collapsed folder is skipped by binary search, a level's notes are copied as one run, and rows are built only when drawn. 0.005–0.051 ms. See `superpowers/specs/2026-09-28-sidebar-rebuild-design.md` |
| 8 | `⌘⇧F` walk over a huge note | The word-start spec's 10 MB walk case takes 48.7 ms against 16: `word_spans` alone costs about 27 ms. Trigger: a user-visible slow `⌘⇧F` on a huge note | Scan for the chars whose fold can start a term before splitting words. See `superpowers/specs/2026-09-28-search-word-start-design.md`, Evolution |
| 9 | `⌘⇧F` lists notes unranked, and lights lines with one term | Seen 2026-11-08 on a 50,000-note Simple English Wikipedia vault: `speed of light` put `1,000,000` first and `black hole` put `1972` first. `Searched` lists notes in vault order (`superpowers/specs/2026-09-28-vault-search-integration-design.md`), so the `0-9` folder of year notes comes first. A note needs every term, but a line is a hit for any one term, so `1,000,000` showed lines that hold only `of`. **Trigger:** met; the README demo uses `enigma turing`, whose first note in vault order is `Alan Turing` | List groups by the BM25 score `⌘P` already computes (`superpowers/specs/2026-09-28-ranking-idf-design.md`). Then, probably: list first the lines that hold the most terms, and light a common term only in a line that holds a rarer one. Proximity re-ranking (below) is the general form |

Additive later, no rewrite: typo tolerance (FST or bounded edit distance at
merge), NFKC folding, camelCase splitting, proximity re-ranking of the top K
from the corpus. Semantic search is additive as a second index, but fuse its
ranks with the lexical ones: a group below `Text` never shows under the
100-row cap.

### Persisted index, deferred

Taken out of `superpowers/specs/2026-11-06-persisted-index-design.md`, which
shipped on 2026-11-07.

| Item | Trigger | Estimate |
|---|---|---|
| Detect dataless placeholders (`SF_DATALESS`) before reading | A vault in iCloud Drive with evicted files: a read of a dataless placeholder blocks while it downloads, and holds one of `⌘⇧F`'s 4 readers | Check the flag from the scan's `stat` and skip or defer the read |
| Collect orphan cache files | The cache folder exceeds N files. A moved or renamed vault gets a new key and leaves its old file behind, about 7 MB at 50,000 notes | Sweep the files no known vault keys, oldest first |
| Cold-cache figures | Each spec gate that names a warm page cache. `launch-figure.sh --cold` needs root for `purge`, so the user takes them. After a reboot the first `⌘⇧F` reads from a cold page cache; measure it there before calling the gate met | The user runs `--cold`, 5 runs at 50,000 notes, and adds the lines to `benchmarks.md` |
| Stream `⌘⇧F` answers | The slice-0 gate fails: `⌘⇧F` over its reads more than 50 ms past the resident figure. Slice 2d measured 14.31 ms against 57.72 ms, warm | Land hits as reads finish; needs both picker specs amended |

## Dropped by the design audit of 2026-12-05

Each item gives the reason that killed it. Do not propose one again unchanged.

- An own block parser that takes its inlines from `pulldown-cmark`: the
  library has no inline-only entry, so a leaf parsed alone is block-parsed
  again, and `## 1. Intro` opens a list.
- An editing dialect (no lazy lines, no setext, no indented code) with a line
  parser and no judge: the app's own paste writes lazy lines, and
  `1. a\nwrapped\n2. b` collapses the list.
- Lezer-style block reuse by the list judge's window rule: the window compares
  the judge's fields between two full parses, and a definition changes uses
  above the edit.
- Reparsing a block range and splicing it in; a background parse behind a
  stale display: `pulldown-cmark` cannot resume inside a container, and `↩`,
  `⇥` and `⇧⇥` drop the key on a stale parse.
- A refusal-count snapshot in place of P0b's predicates: equal counts accept
  one refusal traded for another. One beside them is still a candidate.
- Prefix geometry that ignores the selection: a revealed marker wider than its
  slot is clipped at the pane edge, and a raw `- [ ] ` in a quote paints over
  the bar.
- Inline reveal as paint only: no gesture reaches a link target, and a search
  hit inside a hidden target collapses to a caret.
- Tokens first, then a second stage per line, in the lexers: Bash and
  JavaScript cannot tokenise without the second stage's mode.
- A byte-budget layout cache across tab switches: it never fits a 4 MB note,
  and visible-only shaping makes it redundant.
- A gpui-free display crate now: the model depends on the wrap width and the
  view, so it stays a module until a canvas view needs it.

## Ordering

Two constraints hold, from the design audit of 2026-12-05. Spike S-A2 gates
virtualization (Editor). Spike S-B gates highlighting segments, and segments
come before per-language states (Markdown). Soft wrap before virtualization
was an earlier one, and soft wrap shipped.

Everything else is free. Spending three weeks on this list before the vault,
links and search exist is a choice about what the application is, not a
sequencing requirement.
