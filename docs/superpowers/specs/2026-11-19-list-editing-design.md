# List editing: `↩`, `⇥`, `⇧⇥` and `⌫` in lists and quotes

Date: 2026-11-19. Status: **approved**, revised after a red-team review (History), on 2026-11-27
by D10, checked list edits, and realigned on the code as built on 2026-12-04. L1 (`↩`), L2 (`⇥`
and `⇧⇥`, #86), J1 (the judge and `↩`, #87) and the narrowing (#88) are on `main`. The
simplification (2026-11-29), the quote part's end (2026-12-04), J2, which judges `⇥` and `⇧⇥`
(2026-12-05), and L3', `⌫` on the judge (2026-12-06), are built, not yet on `main` (History). Not
built: L4, renumbering (Slices).
The owner approved the scope ("chantier A") on 2026-11-19, and decided every Open question the same
day.

**Citations.** A decision cited without a date is one of the Decisions taken below, of 2026-11-19;
any other decision carries its date. An amendment carries its slice: L2 amendment 1, L3 amendment 1
and J1 amendment 1 are three amendments (History).

## Why

Typing a list is poor, because the editor has no list-aware command. Checked against `main` at
`f2e7366f`:

- `↩` inserts a bare `\n` (`newline`, `crates/app/src/editor/actions.rs:138-141`). The user types
  every marker by hand.
- `tab` and `shift-tab` have no binding (`crates/app/src/keymap.rs:39-71`). Both reach the platform
  input and insert `\t`, the audit found. A `⇧⇥` that writes a byte is a data bug.
- `⌫` at an item's text start deletes one byte. `- abc` becomes `-abc`, and `- [ ] abc` becomes
  `- [ ]abc`: the markup turns to text.
- Typed by hand, a nested marker passes through `CommonMark` states that look broken (D8).

## Decisions taken

By the owner, on 2026-11-19.

1. **Chantier A is built.** `↩` continues the list: the next number, a task as an unchecked task.
   `↩` in the middle of an item splits it. `↩` on an empty item leaves the list, or outdents it one
   level when it is nested. `⇥` and `⇧⇥` indent and outdent the whole item. `⌫` at the text start
   removes the markup. `↩` inside `> ` continues the quote.
2. **Chantier B is out of scope.** Changes to the reveal rule are in Deferred.
3. **The parse stays `CommonMark`** (Open question 1). The commands still read a marker on a line
   where no item opens, through the one-line fallback `⌘L` uses (D8).
4. **A marker that changes width shifts its item's other lines** in the same batch, so the
   structure holds (Open question 9, D7).
5. **Renumbering follows CodeMirror**: only while the old numbers ran in sequence (Open question 2,
   D6).
6. **`↩` at the end of an item with children** writes a new sibling right after the marker line's
   text; the children become its children, as in Obsidian (Open question 3).
7. Open questions 4–7 are decided as recommended: `⌫` on an empty item deletes its line; `⇧⇥` works
   in place; `⌫` at a bullet's text start deletes the marker; `⇥` on a first item does nothing.

## Terms

This spec reuses the task boxes spec's terms (`2026-11-16-task-boxes-design.md`, Terms): **gutter
item**, **marker line**, **item part**, **text start**, **content start**, **opener**, **leaf text
start**, **atom**, **fallback**. It adds:

- **list command**: `↩`, `⇥`, `⇧⇥` or `⌫` as this spec defines them, as opposed to the **plain
  key**, the behaviour on `main`.
- **held line**: a line that a gutter item holds and on which no item opens. Its item part has no
  mark.
- **list**: the run of items one `Start(List)` event opens. pulldown-cmark opens a new list when the
  marker kind changes, and when a block outside the list ends it.
- **sibling**: an item of the same list. The **previous sibling** is the nearest one above.
- **holder**: the innermost gutter item that holds a line: the last item whose marker lies before
  the line, walked up through its parents until one ends past the line's start (D1).
- **caret item**: the item that opens on the caret's line, the innermost when several do, else the
  line's holder.
- **fallback item**: an empty marker that the fallback reads on a line where no item opens (D8).
- **empty item**: a gutter item, or a fallback item, whose marker line has only blanks past its text
  start, and that holds no other line. `- `, `1. ` and `- [ ] ` are empty items.
- **quote part**: the gutter's bytes from the line's start through its last `>` and the blank it
  takes (`Gutter::quote_end`, a byte). Where its scan stops, in columns, is `QuoteStop`: the
  columns the scan took plus one per `>`, which can stop inside a tab that splits between the
  quote and the item.
- **indent**: a column counted past its line's quote part (`Indent`). pulldown-cmark counts a
  gutter item's indent from there, so two lines compare by indents, never by columns from the
  line's start. A line the command writes has its own quote part, scanned as written (`Written`).
- **empty marker line**: a marker line with only blanks past its text start. Its item is an empty
  item when it holds no other line.
- **container prefix**: what follows every `\n` a command inserts: the quote part and the item part
  of the containers that hold the new line (D2).
- **block**: an item's marker line and every line it holds, its children included: from the line
  start of its marker to its range's end.
- **marker kind**: a bullet's byte (`-`, `*`, `+`), or an ordered marker's delimiter (`.`, `)`).
- **renumber**: rewrite the digits of the ordered siblings after an edited item (D6).
- **width shift**: the blanks a batch adds to, or removes from, an item's other lines when its
  content column moves (D7).
- **candidate**: an edit a command proposes, with its **plan**: the items, quotes and holders the
  command means the result to have (D10).
- **judge**: the check that parses a candidate's result and compares it with the plan. A candidate
  **holds** when the judge accepts it (D10).
- **refusal**: what a key does when no candidate holds (decision 2 of 2026-11-27): `↩` and `⌫` take
  the plain key, `⇥` and `⇧⇥` write nothing. That decision calls it the fallback; this spec keeps
  **fallback** for D8's one-line pass.
- **leaf kind**: the kind of leaf block that holds a line's text start: paragraph, heading, code,
  HTML, table, thematic break, link reference definition or front matter (D10).

## Context

- `toggle_task` is the precedent (`actions.rs:172-184`). It reads the cached parse, passes it with
  the text and the selection to `cycle_tasks` (`crates/markdown/src/cycle.rs:38-81`), and applies
  the returned edit's hunks as one `Diff` through `EditorState::apply_diff`. `inkra-markdown` computes the
  edit from the parse, the app binds the key, and `inkra-editor` reads no markdown (task boxes
  spec, D6).
- `Buffer::apply_diff` (`crates/text/src/diff.rs:179-190`) is one undo step that merges with no
  typing on either side. It edits nothing when the buffer's version is not the diff's base.
  `EditorState::apply_diff` maps the selection through it (`crates/editor/src/state.rs:296-319`): a
  caret lands after an insertion at its offset, and at the start of a deleted range that holds it.
- `Structure::items` holds each item's marker only (`crates/markdown/src/structure.rs:14-24`). It
  has no end, no parent and no list.
- The shared keys bind once, in the `TextInput` context: `backspace` among them (`keymap.rs:41`,
  handler at `crates/app/src/text_input/actions.rs:29-35`). A host binds only its own keys, and
  `keymap/tests.rs` fails on a key bound in both (`.claude/rules/editor.md`).
- `enter` binds `Newline` in the editor context and `Confirm` in the field context
  (`keymap.rs:60`, `:87`). `Newline` is on the palette's hide list
  (`crates/app/src/command_palette/commands.rs:28`).

### Is the parse fresh at keystroke time?

Yes, in every path a user reaches.

- `edit_buffer` calls `after_edit`, and the editor's reshapes (`.claude/rules/editor.md`).
  `reshape` calls `refresh` first (`crates/app/src/editor/mod.rs:169-180`). `refresh` parses when
  the buffer's version moved, and records it in `parsed_at` (`mod.rs:135-161`).
- A write that bypasses `edit_buffer`, such as a reload, reaches `refresh` through
  `on_buffer_changed` (`mod.rs:164-167`).

So a list command builds its candidates from `EditorView::markdown`, the parse the previous edit
already paid for. The judge then parses the result once, and the app hands that parse to `refresh`,
which parses no more (D10). The command stamps its `Diff` with `parsed_at`, not with the buffer's
version (D9). A parse that lags the text makes the command edit nothing: the handler checks `parsed_at`
before it calls `continue_list`.

A test presses `enter enter` and `enter b enter` with no frame between the keys
(`editor/tests/list_enter.rs`). It fails when `reshape` skips `refresh`, so a parse that lags one
frame would show as a dropped second key.

## What the references do

### Zed

Zed reads lists by line prefix, from the language config, not from a parse.

Zed continues a list by matching prefixes past leading whitespace (`editor/src/input.rs:2678`) and
reads no container. Inkra keeps pulldown-cmark's containers, because D10 checks each edit against
the parse.

- The markdown config lists the prefixes: `unordered_list = ["- ", "* ", "+ "]`, `ordered_list`
  with the pattern `(\d+)\. ` and the format `{1}. `, and `task_list` with the prefixes `- [ ] `,
  `- [x] `, `- [X] ` and the continuation `- [ ] `
  (`vendor/zed-reference/crates/grammars/src/markdown/config.toml:25-27`). The config types are in
  `crates/language_core/src/language_config.rs:213-229`.
- `newline` adds a list delimiter only for an empty selection with `extend_list_on_newline` set
  (`crates/editor/src/input.rs:631-648`).
- `list_delimiter_for_newline` (`input.rs:2678-2796`) skips the line's leading whitespace and
  matches the longest prefix. With content after the marker and the caret past the prefix, it
  continues: the same bullet, `- [ ] ` for any task, the number plus one (2731-2733, 2772-2777).
  With the caret right after the prefix of an empty item, it clears the line at the top level
  (`ClearCurrentLine`), or outdents it by one tab stop and keeps the marker, `1.` for a number
  (`UnindentCurrentLine`, 2735-2744, 2780-2789). A caret before or inside the prefix inserts a plain
  newline.
- The newline edit itself is built at `input.rs:662-741`.
- Its tests pin this: `test_newline_unordered_list_continuation`
  (`crates/editor/src/editor_tests.rs:46476-46642`), task and ordered cases at 46341 and 46645. Case
  3 splits `- it|em` into `- it` and `- em`; cases 6 and 7 outdent, then clear, an empty nested item.
- `tab` indents the line by one indent unit when `indent_list_on_tab` is set and the line has a
  list prefix, wherever the caret is (`crates/editor/src/editor.rs:5436-5454`,
  `is_list_prefix_row` at `input.rs:2300-2364`). `indent_selection` shifts every selected row by
  `tab_size` (`editor.rs:5575-5605`). Markdown's `tab_size` is 2 (`config.toml:31`).
- `backtab` calls `outdent` (`editor.rs:5354-5364`). It writes nothing.
- Zed has no list-aware `⌫`, and it does not renumber.

### CodeMirror, `@codemirror/lang-markdown`

Read from `src/commands.ts` on GitHub, 2026-11-19.

- `insertNewlineContinueMarkup` works from the syntax tree. It acts on an empty selection only,
  and stops at a `FencedCode` node, so a code block never continues a list.
- It trims the blanks before the caret and inserts a line break and the markup. A number takes the
  next value, and `renumberList` rewrites the following siblings while each was the previous plus
  one. A task's new box is unchecked.
- On a line that is not the item's first, it writes aligned blanks and no marker.
- On an empty item it removes the markup at the top level. Nested, it replaces the marker with the
  parent's marker, the number incremented. With `nonTightLists` (default `true`), an empty second
  item of a tight list gets a blank line instead.
- On an empty `>` line after another, it clears both and leaves the quote.
- `deleteMarkupBackward` deletes the extra blanks after a marker first. Right after the marker of an
  item that is not the list's first, it replaces the marker with spaces, so the text keeps its
  column. A second `⌫` deletes one level of markup or indent, a `>` included.

### Obsidian

From knowledge; Obsidian is closed source.

- `↩` continues a bullet, a number plus one, and a task as `- [ ] `. Sure.
- `↩` on an empty item removes the marker, and outdents it first when nested. Likely; unsure of
  the nested case.
- `↩` at the end of an item with children writes a new item that takes the old item's children.
  The owner states it (decision 6).
- `⇥` and `⇧⇥` indent and outdent an item with its children. By default it indents with a tab
  character ("Indent using tabs"). Sure of the move, unsure of the default today.
- It renumbers an ordered list after an insertion. Unsure.

## D1. The data

`Structure::items` becomes a vector of `Item`. The collector fills it in the parse's one pass
(`structure.rs:33-51`), so the parse gains no pass.

```rust
pub(crate) struct Item {
    /// Its marker, the bullet or the first digit.
    pub(crate) marker: ByteOffset,
    /// Its range's end, without the last line ending pulldown-cmark gives it: its block holds the
    /// lines that start before it.
    pub(crate) end: ByteOffset,
    /// Its parent item's index in `Structure::items`; `None` for a top-level item. Read through
    /// `Item::parent`.
    parent: Option<u32>,
    /// Its list: the index of its `Start(List)` among the note's lists, in document order. Read
    /// through `Item::list`.
    list: u32,
}
```

- `Item`, `Structure`, `Leaf`, `LeafKind` and `Markdown::structure` are `pub(crate)`: only `⌘L`
  and the list commands, both inside `inkra-markdown`, read them.
- A `Start` event carries its element's whole range, so `end` costs nothing. `end` drops the range's
  last line ending, so `parse(t)` equals `parse(t + "\n")` and no offset lies past the text.
- The collector keeps two stacks, of open items and of open lists, each entry with its range's end.
  At each `Start(Item)` or `Start(List)` it pops the entries that end at or before the new marker,
  not the new range's start, since an item's range can start a line early;
  the tops are the parent and the list. That needs no `End` event, and `Collector::start` already
  sees every `Start` (`structure.rs:33-51`).
- Siblings share `list`, not merely `parent`. `1. a\n\npara\n\n2. x` is two lists, and in
  `> - a\n\n- b` the second item is the first of its own list.
- The previous sibling of item `i` is the nearest item above with `i`'s `list`, found by walking
  `j = i - 1` and then up its parents. Reaching `i`'s parent means there is none. That costs the
  depth.
- The next siblings of item `i` are the items after `i`'s `end` with `i`'s `list`, until the list's
  last item. Only renumbering and the width shift walk them.
- The holder of a line starting at `s`: the last item whose marker lies before `s`, then up its
  `parent` chain until an item's `end` lies past `s`. In `- a\n  - b\n\n  c`, `c`'s holder is `a`,
  not `b`. The caret line's gutter is found by one binary search over `gutters`, as
  `Markdown::task_at` does (`gutters.rs:109-120`), and the item by one more over `items`.

The readers of `Structure::items` change with it:

- `cycle.rs:120-123` reads `.marker`.
- `cycle.rs:214-215` maps the markers through the splices and binary-searches the copy's items by
  `.marker` (`binary_search_by_key`).
- `parse.rs:152` passes `structure.items()` to `Items::gutters`, which indexes it by marker. It takes
  `&[Item]` and reads `.marker`, so no projected `Vec<ByteOffset>` is built.
- `items.rs:18` and `items.rs:41` name `structure.items` in doc comments; they keep their meaning.
- `innermost_item` reads the last item's `.marker` (`structure.rs:82-90`).

`Structure` also gains `leaves`, each leaf block and its kind, which the judge reads (D10).

## D2. `↩`

`continue_list(text, markdown, caret) -> Option<ListEdit>`. `None` means the plain `\n`: no list
rule applies, or no candidate holds (D10). Every list command returns a `ListEdit` (D9): its hunks,
its caret, and the parse of its result.

Each rule below builds its candidates, and the judge commits the first that holds (D10). A rule
that lists one edit builds one candidate. Rules 1, 4, 9 and 10 build none: they take the plain key
by rule.

### The container prefix

**The invariant.** Every `\n` a command inserts is followed by the **container prefix** of the
line it starts: the bytes that keep that line inside every container that holds it. Rules 2, 3, 6,
7 and 8, the lazy-line indent and D5's moved lines all take their inserted text from one function,
`Line::container_prefix(indent)`. No rule writes a quote marker or an indent of its
own.

**The writing rule.** Each `>` that holds the new line is written at the columns it has in its
source line, counted from its container's origin, with the one blank it takes. The source is the
nearest line at or above that shows all of the `>`s: the caret's line, or its holder's marker line.
A lazy line shows fewer, so it is never the source. The rule has two encodings, one per origin:

- **The quote part**, the leading quotes' `>`s, whose origin is the line's start: the source line's
  bytes from its start through the `>` of the innermost leading quote that holds the new line, then
  a space when that `>` took no blank there. Both lines start at the same origin, so the bytes keep
  every column, a split tab's included: `>>a|` gives `>>a\n>> |`. Spaces could not: `\t>`
  continues a quote, and `    >` does not. The written line's quote stop comes from the scan the
  parse makes, run on what is written.
- **The item part.** Spaces past the written quote part to the holder's content indent (task
  boxes spec, D11: one blank slot per holding item). With no holder, none. The holder's marker
  line may show a wider quote part than the one written: its indent is copied, not its column.
- **The inner quote part**, the `>`s of the quotes that open inside the holder, past its content
  indent, which is their origin; no gutter counts them. They follow the item part, each in spaces
  at the columns past the content it stood at, with one space after it. The written item part may
  end at another tab phase than the source's, so the source's bytes could read otherwise; spaces
  read the same at any tab stop. A code line's item part may already reach past the content,
  toward its first `>`. `- a\n\n  > q\n  > r|` gives `- a\n\n  > q\n  > r\n  > |`.

  A line's inner `>`s are read as pulldown-cmark's container walk reads them, from the line's
  start: its leading quotes, its holder's content indent, a split tab's rest included, then each
  `>` within three columns, as a leading one. A `>` that opens a quote needs fewer than four
  columns before it; one that continues an open quote may follow a tab's rest. So
  `- a\n\n \t> q\n \t  > r` holds `> r` as text of `q`'s paragraph. A line that shows fewer is
  lazy, as a leading quote's lazy line is. With no holder, no quote holds the new line past the
  item part: the quotes inside an item that opens on the line hold no line under it. Such a
  line's text start lies past its inner `>`s, so rule 9 takes the plain key before them. The line
  an inner quote opens on still takes rule 10.
- **A blank line** takes the quote part alone, with its trailing space trimmed: `>`. A `>` line
  keeps the quote open, and a blank line needs no indent to stay in an item.

So the three failures of `e30bd84a` cannot occur: `> para\n> - |abc` gives `> para\n>\n> - abc`,
`> - a\n>   |b` gives `> - a\n>\n>   |b`, and `> - a|\nb` gives `> - a\n> - |\n>   b`.

### The rules

First match wins.

1. **A selection, or marked text, takes the plain key.** Zed and CodeMirror do the same. The
   selection is replaced by `\n`, as on `main`.
2. **A caret on a held line, or on any line inside a code block that a quote or an item holds.**
   The edit replaces the blanks just before the caret, back to the text start, with `\n` and the
   container prefix of the caret line's holder. No marker is written.
   - `- a\n  b|` gives `- a\n  b\n  |`, a new line of the same paragraph.
   - A code line also copies its own blanks between the holder's content column and its leaf text
     start (task boxes spec, D11), so the code goes on. A task's fenced code,
     `- [ ] a\n  ```\n  x|`, gives a new code line at column 2, the task's content column, not at
     its hang column 6. An indented code block in an item, `- a\n\n      x|`, keeps its six blanks.
   - Quoted code, `> ```\n> x\n> |`, gives `> ```\n> x\n>\n> |`: a line in a code block never leaves
     its quote (rule 8 does not apply).
   - With the caret at the text start, only the container prefix precedes it. The line the caret
     leaves becomes a blank line, so it keeps the trimmed quote part alone: `> - a\n>   |b` gives
     `> - a\n>\n>   |b`.
   - A lazy line's holder is the item it continues, so `> - a\nb|` gives `> - a\nb\n>   |`.
   - A lazy line shows no `>`, so the line it leaves at its text start takes the container prefix's
     quote part, trimmed: `> - a\n|b` gives `> - a\n>\n>   |b`, and `> a\n|b` gives `> a\n>\n> |b`.
   - When the new line is blank, a lazy line right below the caret's would follow a blank line and
     leave the item, so it takes the container prefix in place of its leading blanks, as in rule 6:
     `- a\n  b|\nz` gives `- a\n  b\n  |\n  z`.
3. **A caret on a marker line whose text opens a fence.** The new line takes the container prefix
   of the caret item itself. `- ```rust|` gives `- ```rust\n  |`. `CodeBlock` does not tell a fence
   from indented code, so an indented code block on a marker line takes the rule too:
   `-     code|` gives `-     code\n  |` (Known limits).
4. **A code block outside every item and quote** takes the plain key.
5. **A caret on an empty item's line, at or past its text start** (D3). An empty item holds no
   other line; a fallback item counts (D8).
6. **A caret on a marker line past its text start, or at the text start of a marker line with no
   text.** The second case is an empty marker line that holds lines, which decision 6 creates
   (`- a\n- |\n  - c`). The edit replaces the blanks just before the caret, back to the text start,
   with `\n` and the **continuation**. The blanks just after the caret go too, so the text that
   moves starts at the new text start: `- a|    b` gives `- a\n- |b`, not indented code, and
   `- b| c\n  - a` gives `- b\n- |c\n  - a`, with no width shift. The continuation is:
   - the container prefix of the caret item's parent, its holder;
   - spaces from there to the caret item's marker column, so `- - a` continues as `  - `;
   - the marker: the same bullet byte, or the number plus one with the same delimiter, its digits
     zero-padded to the old count (`01.` gives `02.`);
   - the blanks between the marker and the content start, copied, or one space when the marker
     line has five columns or more (`CommonMark` 5.2, as `checkbox_at` counts them,
     `cycle.rs:148-162`);
   - for a task, `[ ] ` and nothing else: a checked task continues unchecked.

   The text after the caret moves to the new item: that is the split. `- it|em` gives
   `- it\n- |em`. Every line the old item held after the caret moves with it, and stays held:
   - its children become the new item's children (decision 6): `- a|\n  - c` gives
     `- a\n- |\n  - c`;
   - a held line stays held, now by the new item;
   - a lazy line is part of the item's text, so it moves too. When the new marker line is empty, a
     lazy line would leave the list, so the batch writes the new item's container prefix at its
     start: `- a|\nb` gives `- a\n- |\n  b`, and `> - a|\nb` gives `> - a\n> - |\n>   b`;
   - blank lines between the caret's line and the moved lines stay above the new marker line, since
     an item may begin with at most one blank line (`CommonMark` 5.2). With the caret at the end of
     its line's text and only blank lines before the next held line, the continuation goes after
     those blank lines: `- a|\n\n  b` gives `- a\n\n- |\n  b`, and `b` stays in the list. The blanks
     before the caret still go, as a second hunk: `- a |\n\n  b` gives `- a\n\n- |\n  b`;
   - when the new marker's content column differs from the old (`9.` to `10.`), the moved lines take
     the width shift (D7). `9. a|\n   - c` gives `9. a\n10. |\n    - c`;
   - a fallback item right below the caret's line continues the caret item's paragraph (D8). Under
     an empty new item no paragraph is left for it, so it opens under the new item, which the
     judge allows unnamed (D10, R2): `- a|\n  - ` gives `- a\n- |\n  - `.

   The caret lands at the new item's text start.
7. **A caret at a marker line's text start, with text after it.** Two candidates, in order. Each
   writes at the marker line's start, so the old line keeps its own prefix after the inserted `\n`:
   1. an empty sibling above: the continuation and a `\n`. The new item takes the caret item's
      number, and from L4 the caret item and those below renumber (D6). `- a\n- |b` gives
      `- a\n- \n- |b`.
      Its plan adds the sibling before the caret item.
   2. a blank line above: the trimmed container prefix of the marker line's quote part and a `\n`.
      Its plan changes no item. `para\n- |abc` gives `para\n\n- |abc`, `- p\n  - |abc` gives
      `- p\n\n  - |abc`, and `> para\n> - |abc` gives `> para\n>\n> - |abc`.

   An empty item cannot interrupt a paragraph (D8). Above those three first items, the first
   candidate would read `para` or `p` as a setext heading, or the marker as paragraph text, so the
   judge refuses it. The rule no longer asks whether the caret item is its list's first. The caret
   stays on the text.
8. **A caret on a quote line with no item part, outside every code block.** The new line takes the
   container prefix: `> a|` gives `> a\n> |`. An empty quote line, blanks only past its quote part,
   loses its innermost `>` and the blank after it instead: `> > |` gives `> |`, and `> |` gives an
   empty line, so the quote ends. The caret lands at the line's new end.
   - On a lazy quote line, which shows fewer `>` than its `Gutter::depth`, the new line takes
     `Gutter::depth` quotes, their `>`s copied from the nearest line above that shows them all, as
     the container prefix takes them: `> a\nb|` gives `> a\nb\n> |`. A lazy line is never empty,
     so the exit does not apply to it.
   - When the new line is blank, a lazy line right below takes the container prefix, as in rule 2:
     `> a|\nz` gives `> a\n> |\n> z`.
9. **A caret before the text start** of a marker line, in a revealed item part, takes the plain key.
   `|- a` moves the item down a line, as in Zed (case 8).
10. **A line holding an opener past its text start** takes the plain key. In `- > - a` the inner
    item is no gutter item; continuing the outer item there would be a guess.

Quote and list combine through the container prefix: `> - a|` gives `> - a\n> - |`, and
`> 1. [x] a|` gives `> 1. [x] a\n> 2. [ ] |`.

From L4, an ordered continuation renumbers the siblings below it (D6).

The plans, per rule: rules 2, 3 and 8 change no item. Rule 8's exit removes a quote, whose opener
its hunk deletes. Rule 6 adds one sibling after the caret item, and gives it the children and the
held lines past the caret; a fallback item below that opens needs no name (D10, R2). When no
candidate holds, `↩` inserts the plain `\n`. The L1 regression is
`"10. a\n\t# h\n\t9. a"` with `↩` at 8, inside the held heading: rule 2's split leaves `h` as a
paragraph, which `9.` cannot interrupt, so the judge refuses it.

### Why an empty marker line that holds lines continues (P0a, P1)

Decision 6 turns `- a|\n  - c` into `- a\n- |\n  - c`: an empty marker line that holds `c`. D3's
exit there would delete the marker and orphan `c`, which `CommonMark` then reads as a top-level
item; P0a forbids it. So such a line is no empty item, and rule 6 continues it: `↩` gives
`- a\n- \n- |\n  - c`, and the line it leaves is a true empty item, which a further `↩` removes.
`⌫` on it deletes the line and gives the held lines to the item above (D5, rule 1), so `↩` then `⌫`
restores `- a\n  - c` (P1).

## D3. `↩` on an empty item

An empty item holds no other line (Terms); one that holds lines falls under D2's rule 6.

- **Top level**: the edit deletes the item part's bytes and any blanks after them, from the item
  part's start to the line end. The quote part stays. So `- a\n- |` gives `- a\n|`, and the list
  ends. `> - |` gives `> |`, and the quote goes on: one level per `↩`. When the item is the one
  item of its list, between two lists of one kind with only blank lines between, the two join, as
  a blank line typed by hand joins them: `1. a\n- |\n1. a` gives `1. a\n|\n1. a` (Open question 13).
  The parse joins them only where every line between lies in as many quotes: a line in fewer ends
  the quote, so `> 1. a\n\n- |\n\n1. b` gives `> 1. a\n\n|\n\n1. b`, two lists still.
- **Nested**: the item outdents one level, as `⇧⇥` does (D4). `- a\n  - b\n  - |` gives
  `- a\n  - b\n- |`. A second `↩` then leaves the list.
- A fallback item is nested when its line has a holder (D8).
- The caret lands at the line's new text start: the quote part's end at the top level, the
  outdented item's text start when nested.
- Each case is one candidate. At the top level its plan removes the item. The lists around it may
  join unnamed: no hunk writes a number below, so condition 1 reads neither list (D10, R1). Nested,
  it moves the item
  after its parent, under its grandparent, as D4's plan does. When it does not hold, `↩` inserts the
  plain `\n`. So an empty item above a blank line, which would leave the lines past that blank line
  outside it, takes the plain key (Known limits).

Zed and CodeMirror agree on both cases. CodeMirror's `nonTightLists` blank line is not followed: a
note app's lists are tight by habit (Deviations).

## D4. `⇥` and `⇧⇥`

Two editor actions, `editor::IndentItem` on `tab` and `editor::OutdentItem` on `shift-tab`, in the
editor context. Both go on the palette's hide list: from the palette, they would act on whatever
line the caret sits on.

`indent_items(text, markdown, selection) -> Option<ItemEdit>` and `outdent_items(...)`. `None`
means the selection touches no item and no empty fallback item. `ItemEdit::Nothing` means it
touches one and no item can move by the rules below, or the judge refuses the batch (J2). So the
`ListEdit` of `ItemEdit::Edit` always has hunks, and its `parsed` is the judge's parse, which the
app seeds (D9). `⇥` and `⇧⇥` insert no `\n`, so the container prefix's invariant (D2) holds
trivially.

```rust
pub enum ItemEdit {
    Edit(ListEdit),
    Nothing,
}
```

**The candidate.** The whole selection is one candidate (Open question 11): its plan
changes every run's items and the siblings they adopt, and gives each outdented run's last item the
lines it takes from the old parent (D10). When it does not hold, the key writes nothing, and no run
moves alone. A selection where no item can move builds no candidate and parses
nothing.

**The items.** The lines the selection touches, by `⌘L`'s rule: the first, then each later line
that starts before the selection's end (task boxes spec, D6, (H)). Each line gives its caret item,
on a marker line or a held line. A line inside a code block gives none, so a caret or a selection
inside an item's code never moves the item. An item whose ancestor is also given moves with that
ancestor only. Consecutive siblings among the given items form a **run**.

**`⇥` on a run.** The run's first item needs a previous sibling, in its own list, which becomes the
run's parent.

- **The target.** The run's markers land on that sibling's content indent: its content column
  counted past its own line's quote part, as pulldown-cmark counts an item's indent (D10, the
  narrowing). Each item's shift is the target less its own marker indent, so a misaligned sibling
  lands on the target too. So `> * a\n > * b` gives `> * a\n >   * b`, and `>>- a\n> > - b` gives
  `>>- a\n> >   - b`, though their quote parts end at other columns. `CommonMark` reads each moved
  item as a child (5.2): `- a\n- b` gives `- a\n  - b`, and `10. a\n11. b` gives `10. a\n    1. b`.
- The edit moves every line of an item's block by that item's shift, after the line's quote
  part. A blank line takes none, so no line gets trailing blanks. A lazy line takes them too
  and stays a continuation. A held code line takes them too, so the code stays in the item.
- **The marker kind.** When the new parent already has children, each moved marker takes the kind
  of its last child, so the run joins that list: a bullet takes its byte, a number takes the last
  number plus one, then counts up. Else a bullet keeps its byte and a number restarts at `1` with
  its own delimiter. A marker whose width changes takes the width shift (D7).
- A run whose first item has no previous sibling does not move. Nothing else is written: a first
  item cannot become a child (decision 7). In `> - a\n\n- b`, `b` is the first of its list, so `⇥`
  writes nothing; a shift there made indented code.
- A run whose previous sibling is an empty item above a blank line does not move either, as decision
  7 reads it: the parse ends that item at the blank line, so it can hold no child. `- a\n- \n\n- c|`
  and `- a\n- [ ] \n\n- c|` with `⇥` write nothing (owner decision, 2026-11-25).
- `⇥` on an empty fallback item writes nothing: its marker already sits where the parse will read
  a child once text arrives.
- `⇥` on an empty item under a paragraph makes the transient heading of D8. Its plan marks the
  item transient, the judge's one exemption (D10): `- a\n- |` gives `- a\n  - |`.

**`⇧⇥` on a run.** The run's items need a parent; they become its siblings, right after it in the
source.

- **The target** is the parent's marker indent. Each item of the run lands there; its shift is its
  marker indent less the target. The edit removes that many columns of blanks from the start of
  every line of its block, after the quote part. A line with fewer leading blanks, such as a lazy
  line, loses all it has. When the cut falls inside a tab, that line's leading blanks are first
  rewritten as spaces.
- **The marker kind.** Each outdented marker takes the parent's kind: the parent's bullet byte, or
  the parent's number plus one, then counting up.
- **The adopted siblings.** The siblings after the run stay in place in the source, and become the
  last outdented item's children (decision 7). The same batch makes them parse as its children:
  - their blocks take the width shift to the new parent's content column (D7);
  - an ordered run of them renumbers, as `⇥`'s run does. It goes on the list the outdented item's
    block ends with, when they share a kind and only blank lines part them (R1), and takes that
    list's next numbers: `- a\n  - b|\n\n    5. x\n  6. c` gives `- a\n- b|\n\n  5. x\n  6. c`.
    Else it starts a list of its own from `1`, since a list that starts past `1` cannot interrupt
    the new parent's paragraph: `- a\n  1. b\n  2. c` with `⇧⇥` on `b` gives `- a\n- b\n  1. c`.
    A block between starts a list of its own, as the code in
    `- a\n  - b|\n    1. x\n\n  ```\n  y\n  ```\n  9. c` does.
  - a list whose markers stand past an inner `>` is no adopted sibling: the quote opens in the
    parent, so its lines move with the rest of the block. `- a\n  - b\n  > 1. c` with `⇧⇥` on `b`
    gives `- a\n- b\n  > 1. c`.
- A top-level item does not move, and `⇧⇥` writes nothing. Leaving the list is `⌫`'s job (D5).
- An item on its parent's marker line, as `b` in `- - b`, does not move, and nor does a run that
  starts on such a line (L2 amendment 1, owner decision 2 of 2026-11-25).
- An empty fallback item outdents to its holder's marker column with the holder's kind (D8). Its
  plan, under D3's `↩` and under `⇧⇥`, adds the item it becomes, which always opens there (J1
  amendment 7).
- When the outdented item is an empty item above a blank line, the siblings it would adopt stay
  past the blank line, outside it. The judge refuses that candidate, so `⇧⇥` writes nothing (Known
  limits).

**Off a list.** `⇧⇥` never inserts a byte, anywhere. `⇥` acts as follows:

- a caret on a line with no caret item, or inside any code block, an item's included: insert `\t`,
  the plain key, since code wants its tab;
- a selection that touches no item: nothing, so a `⇥` never replaces selected text.

**Depth.** No limit is set. Each level costs one slot in the gutter (task boxes spec, D11).

**The caret and the selection** keep their place in the text. `apply_diff` maps them: an insertion at
a line's start moves a caret on that line to the right.

An ordered item that changes level renumbers the siblings it leaves and the ones it joins (D6).

## D5. `⌫` at the text start

L3' builds it on the judge, not yet on `main` (Slices). `list-editing-l3` holds the frozen L3.

`remove_markup(text, markdown, caret) -> Option<ListEdit>`, for an empty selection with the caret
at a marker line's text start, a fallback item's included. `None` means the plain key: no rule
applies, or no candidate holds (D10). Any other `⌫` takes the plain key, the D2 atom included: a
held line's `⌫` still joins it to the line above (task boxes spec, D2). One step per press, first
match wins. Each rule lists its candidates in order.

**The item's lines go where its text goes** (owner-approved on 2026-11-27). Every rule that removes
an item gives its held lines, children included, to the item its text joins, with the width shift
to that item's content column (D7). An item's content column is one past its marker when its
marker line is blank past it (`CommonMark` 5.2). A child list right below the marker line that
starts past `1` renumbers from `1`, as D4 does for adopted siblings: it cannot interrupt the
paragraph now above it. An empty first child keeps its number, since it reads as text there anyway
(D8), so `↩` then `⌫` on `- a|\n  9. ` gives it back (L3'). The removed item's empty descendants are
transient, as `⇥`'s moved empty items are, so `- a\n- |\n  - \na` gives `- a|\n  - \na`, where
the `- ` reads as `a`'s setext underline (L3'). An empty fallback item's line marks one item
transient: the empty item whose marker line is right below it. Once the line goes, that item may
read as the text's underline (`-`), as its text (`*`, `+`, `1.`), or stay an item. So
`- a\n  - |\n  - ` gives `- a|\n  - `. An empty item further down stays judged, even where it
becomes the underline: `z\n- |\n1. \n- ` refuses, since `1. ` reads as text and the `- ` below
underlines `z 1.` (Tests, P0b's reach). And `z\n- |\na\n\n- ` refuses: `z` and `a` would join
(Known limits). The marked item is empty by its marker line alone, so one that holds text below
it can go (Known limits).

The renumbering deviates from that sentence in two ways (L3'). Where no paragraph stands above the
list, nothing renumbers: rule 1's first candidate after a blank line, its second candidate, and an
empty item on its parent's marker line. So `- a\n\n- |\n  3. c` gives `- a\n|\n  3. c`. And the
list renumbers below any text the edit leaves, not only a paragraph: `- a\n- |# h\n  3. c` gives
`- a\n  # h\n  1. c`, where `3.` could stay under the heading (Open question 23). A list that goes
on the heir's last list of its kind keeps its numbers: `- a\n  1. x\n- |\n  3. c` gives
`- a\n  1. x|\n  3. c` (R1).

1. **An empty marker line**, whether its item holds other lines or not (`- |`, `1. |`, `- [ ] |`,
   and the `- |` of `- a\n- |\n  - c`). Its held lines go to the item above: its previous sibling,
   else its parent, else the removed marker's column.
   1. The line goes: the edit deletes its item part, its trailing blanks, and the `\n` before the
      line, so the caret lands at the previous line's end. `- a\n- |\n  3. c` gives `- a|\n  1. c`,
      and `- a\n- |\n  - c` gives `- a|\n  - c`. So `↩` then `⌫` restores the text and the caret,
      whether `↩` continued a plain item or one with children (P1). On a note's first line, only
      the item part goes, and its held lines take no shift. A quoted empty item keeps its quote
      part: `> - a\n> - |` gives `> - a|`.
   2. The item part goes, and the line stays blank. `- a\n- |\nz` gives `- a\n|\nz`: the first
      candidate made `z` a lazy line of `a`, a holder the plan does not name.

   An empty item on its parent's marker line loses its marker alone, as `↩` does (L2 amendment 1):
   `- - |` gives `- |`, and `> 1. - |` gives `> 1. |`. Its held lines go to the parent. One
   candidate.
2. **A task**: the checkbox and the one blank after it go. `- [ ] abc` gives `- abc`, and
   `1. [x] a` gives `1. a`. One candidate.
3. **Any other item.** The bytes before the marker stay, the quote part and the ancestors' indent.
   One candidate:
   - **With a previous sibling**, in a tight or a loose list, the marker and its blanks up to the
     text start become spaces, up to that sibling's content column (decision 3 of 2026-11-27, as
     CodeMirror does). The text joins that sibling: `- a\n- |b` gives `- a\n  |b`, a line of `a`'s
     paragraph, and `1. a\n\n2. |b\n\n3. c` gives `1. a\n\n   |b\n\n3. c`, a paragraph of `a`.
     `-   a\n- |b` gives `-   a\n    |b`: the column, not CodeMirror's same width. And
     `10. a\n11. |# h\n    - c` gives `10. a\n    # h\n    - c`: the heading and `c` go to `10.`.
   - **A first item** has no sibling column. Its marker and blanks go, so the text lands at the
     marker's column. `- a\n  - |b` gives `- a\n  |b`, a held line of `a`, and a top-level first
     item gives a paragraph. `10. |b\n    - c` gives `b\n- c`, its child at the marker's column.

   The caret lands at the text. A further `⌫` reaches the atom or the plain key and joins the line
   above (decision 7). Once L4 renumbers, `1. |a\n2. b` gives `a\n1. b`. Until then the candidate
   leaves `2. b` as text, since a list that starts past `1` cannot interrupt the paragraph `a`. So
   the judge refuses it, and `⌫` takes the plain key.
- **An empty fallback item** (D8): its line goes, as rule 1's first candidate. One candidate.

When no candidate holds, `⌫` takes the plain key. A removed ordered marker renumbers the siblings
below it (D6).

**The seam.** `backspace` binds once, in `TextInput`, and the field must keep the plain key. So the
editor does not bind it a second time. `InputHost` gains one method:

```rust
/// The edit `⌫` makes instead of deleting a grapheme, as the text was last parsed. A host that
/// returns `Edit` has seeded its parse (D10).
fn backspace_markup(&self, cx: &mut App) -> Markup {
    Markup::Plain
}

pub(crate) enum Markup {
    /// Delete a grapheme.
    Plain,
    /// The parse lags the text: edit nothing (D9).
    Stale,
    /// The list edit's diff, and its caret in the text before it.
    Edit { diff: Diff, caret: ByteOffset },
}
```

The shared handler lands the diff through `land`, which `newline` shares: `apply_diff`, then the
caret as D9 places it. It never touches `Parses`: the host seeds the parse in `backspace_markup`
and clears it in `after_edit` (D10). With `Plain` it calls `EditorState::backspace` as today. With
`Stale` it returns before it takes a lease, so the key edits nothing, as `newline` does.
`EditorView`'s builds the diff from `remove_markup`'s `ListEdit` through `seeded`, as `↩` does, so
the parse goes to the seed and never travels to the handler. It returns `Plain` when
`remove_markup` returns `None`. `NameField` takes the default. The
trait already has two implementers, so this adds no trait with one. `impl InputHost for EditorView`
lives in `editor/host.rs`: one more method breaks `editor/mod.rs`'s line ceiling.

**Delete and `⌘⌫`** are out of scope (Deferred). `⌘⌫` has no editor binding (`keymap.rs:72` is the
sidebar's).

## D6. Renumbering

Built in part. `⇥` and `⇧⇥` number the markers they move, and `⇧⇥` renumbers the adopted siblings:
on the list they join, else from `1` (D4). `↩` writes the next number. On an empty nested item it renumbers the
adopted siblings, as `⇧⇥` does (D3). It renumbers no other sibling. L4 builds the rest (Slices).

After an edit adds, removes or moves an ordered item, the siblings of that item's list below the
edit get new digits, CodeMirror's rule (decision 5):

- The walk starts at the first sibling after the edit, with the number the edited list now expects
  there. It rewrites a sibling's digits, zero-padded to that sibling's own digit count.
- It stops at the first sibling whose number was not the previous one plus one before the edit, or
  whose marker kind differs. So a list the user numbers by hand, as `1. 1. 1.` or `1. 5. 9.`, is
  left alone.
- D4's two lists both renumber: the one an item leaves and the one it joins. An adopted ordered run
  restarts at `1` (D4).
- A sibling whose digit count changes takes the width shift (D7).
- The hunks join the command's own batch, so the whole command stays one undo step.
- The rewritten markers join the candidate's hunks; the plan is unchanged, since a renumbered item
  keeps its place. A number past nine digits is no marker in `CommonMark`, so the item does not
  open, and the judge refuses the candidate (Known limits).

The walk costs the edited list's later siblings and their descendants, never the note.

## D7. The width shift

A marker's width sets its item's content column. When a command changes it, the item's other lines
would leave the item or turn lazy: `9. a\n   b` renumbered to `10.` puts `b` at column 3, before
the content column 4. So the same batch shifts them (decision 4).

- It applies to every marker a command rewrites: a renumbered sibling, a marker that takes a new
  kind under `⇥` or `⇧⇥`, a new continuation's moved lines (D2, rule 6), adopted siblings (D4),
  and an outdented fallback item, whose lines are the rest of its holder's block (D8).
- The shift is the new content column less the old one. Every line of the item's block but its
  marker line takes it, after the quote part, as D4 inserts or cuts blanks. Blank lines take none.
- Its hunks join the command's batch, so the command stays one undo step.
- The hunks of one command never overlap: a line takes the sum of the shifts of the items that hold
  it, written as one hunk.

## D8. A marker the parse reads as no item

An empty item cannot interrupt a paragraph (`CommonMark` 5.2). Checked with pulldown-cmark 0.13.6:

- `- a\n  - ` reads the `-` as a setext underline, so `a` shows as a level-2 heading. Only `-` does
  this.
- `- a\n  * `, `- a\n  + ` and `1. a\n   1. ` read the marker as paragraph text, `a *`, with no item.
- The same holds at the top level after a paragraph: `para\n- ` and `para\n* `.

The parse stays `CommonMark` (decision 3): the screen shows the heading or the text until the first
letter, which makes the line an item. The judge accepts this reading, its one exemption (D10). The
commands still read the marker:

- On a line where no gutter item opens and that holds no code, the commands run the fallback
  (`innermost_item`) on the line's item part: its text past its quote part and leading blanks,
  padded as `cycle.rs` pads it. The item part holds markers and blanks only: when the pass reads
  a quote there, the line holds no fallback item. Otherwise the innermost marker the pass reads,
  with nothing after it, is a **fallback item**; `para\n2. - ` holds one, the `-`.
- A line whose pass reads a quote takes the held-line rule: `⇧⇥` moves its holder (D4), and
  `↩` splits it (D2, rule 2). `- p\n  - a\n    > q\n    >   - |` with `⇧⇥` gives
  `- p\n- a\n  > q\n  >   - |`; with a top-level holder, as in `- a\n  >   - |`, it writes
  nothing. So an item inside an inner quote is never moved on its own, as History records.
- A fallback item's holder is the line's holder (D1), and its marker indent is its own.
- `↩` treats it as an empty item (D3): nested under a holder, it outdents; with none, it leaves the
  list. `- p\n  - |` gives `- p\n- |`, and the heading is gone.
- `⇧⇥` outdents it to its holder's marker indent, with the holder's kind (D4), and the rest of
  the holder's block takes the width shift to its content indent (D7). With no holder it writes
  nothing. Where an outer marker on its line would open an item too, the judge refuses, under
  `⇧⇥` as under `↩`: `- a\n  2. - |` writes nothing, since `2.` would open at the top level.
- `⌫` deletes its line (D5, rule 1).
- `⇥` writes nothing (D4).
- `↩` by rule 6 at the end of the text right above it leaves an empty new item there, which has no
  paragraph for the marker to continue. So it opens under that item, which the judge allows
  unnamed (D2, rule 6; D10, R2). `- a`, `↩`, `⇥`, then `↩` at the end of `a` gives
  `- a\n- |\n  - `.
- A fallback marker with text after it, as a lazy `para\n2. b`, is not a fallback item; the line
  takes the held-line or plain rules.
- A line in a `Structure::skipped` range runs no fallback: a `- ` in front matter or in an HTML block
  is no markdown marker, so `---\ntags:\n  - |\n---` and `<div>\n- |\n</div>` take the plain key.

The fallback is one pulldown-cmark pass over one line, and runs only on the caret's line when no
item opens there.

## D9. The app

Every list command returns a `ListEdit`:

```rust
pub struct ListEdit {
    /// In order and disjoint, as `Diff::new` asserts.
    pub hunks: Vec<Hunk>,
    /// Where the caret lands, as an offset in the text before the edit: the hunks move it as an
    /// anchor biased right, `Diff::map(caret, Bias::Right)`.
    pub caret: ByteOffset,
    /// The parse of the text the hunks make, which the judge read (D10); empty when there are no
    /// hunks, since the text then keeps the parse the caller holds.
    pub parsed: Markdown,
}
```

`⇥` and `⇧⇥` return `ItemEdit` (D4): `ItemEdit::Nothing` when nothing moves or the judge refuses,
so their `ListEdit` always has hunks and the judge's parse.

The caret is explicit because `apply_diff`'s mapping cannot place it everywhere: D2's rule 6 can
write the new marker line after blank lines, below the caret. `⇥` and `⇧⇥` with a selection keep
`apply_diff`'s mapping of the selection, and their `caret` is the selection's end.

- `newline`: with an empty selection, no marked text and `parsed_at` equal to the buffer's version,
  it calls `continue_list` on `EditorView::markdown`. The hunks become a `Diff` at `parsed_at`.
  Inside one `edit_buffer`, `apply_diff` applies it and, when it lands, `EditorState::move_to`
  collapses the selection at the mapped `caret`. The parse is seeded (D10). The state's snap is the
  parse's before the edit, set for the version before it, so it moves nothing: read against the old
  atoms, the new offsets of `- a\n  b |\n  c` with `↩` would land at 13. `refresh` sets the new
  parse's snap, which snaps the caret, as it does for marked text (task boxes spec, D2). `None` inserts `\n` through `EditorState::insert`, so a
  plain `↩` still merges with typing.
- `indent_item` and `outdent_item`: the same shape, with D4's keys off a list. An edit with no
  hunks takes no lease and seeds nothing, as `toggle_task`'s empty edit does.
- **A stale parse.** When `parsed_at` is not the buffer's version, the handler returns before it
  calls `continue_list`, and takes no lease: the old parse's offsets could fall outside the text. The
  key edits nothing on that press. It never takes the plain key, whose edit could be the
  wrong one. `refresh` then parses as usual, so the next press works. No user path reaches it: every
  edit refreshes before the next key.
- The three handlers live in a new `crates/app/src/editor/actions/lists.rs`, declared from
  `actions.rs`, which declares the two actions and registers them, as it does `ToggleTask`. Not
  `editor/lists.rs`: `editor/mod.rs` sits at its line ceiling (`scripts/line-ceilings.tsv`), which
  one more `mod` line would break.
- `keymap.rs` gains `tab` → `IndentItem` and `shift-tab` → `OutdentItem` in the editor context.
  `ctrl-tab` and `ctrl-shift-tab` stay `AppShell`'s (`keymap.rs:98-99`).
- Each list command is one undo step, since `apply_diff` transacts on its own.

**The caret after `⌘Z`.** `Buffer::undo` returns the range its last inverse edit restored
(`crates/text/src/buffer/history.rs:180-187`), and `EditorState::undo` puts the caret at its end
(`state.rs:278-284`). `Buffer::apply_diff` replaces the hunks last first (`diff.rs:183-187`), and
undo replays the recorded edits backwards, so it ends on the hunk furthest down the note. The caret
lands at the end of that hunk's restored text. The owner accepts it (Open question 8). Per case:

| Command | Caret after `⌘Z` |
|---|---|
| `↩` rule 2, 3, 6 or 8 on the caret's line alone (rule 6 with blanks after the caret writes the cut and the new line as two adjacent hunks) | Where it was: the last hunk ends at the caret. |
| `↩` rule 6 with moved lines, a lazy-line prefix, a width shift or a renumbering; rule 2 or 8 with a lazy-line prefix | At the end of the lowest hunk, on a line below. |
| `↩` rule 6 written after blank lines | At the end of the lowest hunk: the new marker line's start or a moved line. |
| `↩` rule 7, either form | At the marker line's start, before the item part: the hunk is an insertion there. |
| D3 top level | Where it was: the restored item part ends at the line's end. |
| D3 nested | After the restored blanks, or after the restored marker when its kind changed: before the text start, so the item part reveals. |
| `⌫` rule 1 or 3 when no line moves, rule 2 | Where it was: the edit is one hunk. |
| `⌫` rule 1 or 3 with moved lines, or a renumbering | At the end of the lowest hunk, on a line below. |
| `⇥`, `⇧⇥` | At the end of the lowest hunk: after the restored blanks of the block's last line. |

`inkra-markdown` gains `crates/markdown/src/list_edit.rs`, with one submodule per command
(`newline.rs` for `↩`, `indent.rs` for `⇥` and `⇧⇥`), `shift.rs` (D7), `plans.rs` and `check.rs`
(D10), `columns.rs` (indents) and `inner.rs` (inner quotes, D2), their tests in their own files.
It exports `ListEdit`, `ItemEdit`, `continue_list`, `indent_items` and `outdent_items`. L3' adds
`backspace.rs` and `remove_markup`, and L4 `renumber.rs`. No marker or quote grammar is written
there: every marker, item and quote comes from the parse, the fallback or the gutter, as in
`cycle.rs`. Columns that cross lines are `Indent`s, made by `inkra-markdown`'s gutters from a
parsed line or from a `Written` one. A raw column (`column_after`, `Content::column`,
`content_column`) is private to `items`, so `list_edit` cannot compile one. An indent is read at
a byte of its own line, past its quote part and before any inner `>`, whose items count from
elsewhere: `Line::indent` and `Markdown::indent` assert both.

A `Written` takes text only as a marker (`push_marker`, from a `Kind` and a step, which ends it),
as spaces (`pad`, `pad_to`), or as an inner quote's `>` and the space that closes it
(`push_quote`); its `push_str` is private. So the blank an open quote takes is added in one place,
`Pen::pad`: the width shift writes its spaces past a line's own blanks through it, from
`Written::past_lead`, which starts at the gutter's quote stop and copies no byte (D7). A marker that is measured but not written gives its content indent
through `Indent::of_marker`, with no text built. A gutter's quote stop is read through
`Gutter::quote`, and `Gutter::indent` is private to `items`. Four rules rest on convention, since no
cheap type closes them:

- `Kind` comes from a marker the parse found (`Kind::at`) or from `Kind::first`; an enum's variants
  let any module build one from any byte.
- `pad` takes only a count of columns that a shift gave.
- A shift, one `Indent` less another, is a number (D4), so a command passes it to `pad` or a hunk
  and never back into an `Indent`.
- `InnerWalk::new` takes the walk's inputs from `list_edit`'s reads of the line's holder and item,
  which `items` cannot make, and checks none of them.

Reading the digits and the delimiter at a marker found that way is `marker_end`'s job
(`items.rs:285-290`).

## D10. Checked list edits

Decided by the owner on 2026-11-27 (History), from the advisor's report of the same day.

### Why

Each command committed its bytes after it predicted how `CommonMark` would read them, and only the
test oracle asked the parser. What a byte means depends on blocks the command does not read:
laziness, paragraph interruption, setext underlines, HTML blocks that run to a blank line. So every
review found one more case of the same class, and the predictions grew into a second `CommonMark`.
Now the parser decides: no list edit commits until a parse of its result shows what the command
meant.

### The candidate, the plan and the judge

A command builds **candidates** in the order its rule gives (D2–D5), lazily, one at a time. The
**judge** splices a candidate's hunks into a copy of the text, parses the copy with `parse`, and
compares that parse with the candidate's **plan**. The first candidate that holds commits, with its
parse. When none holds, the key takes its **refusal** (decision 2 of 2026-11-27). The types live in
`crates/markdown/src/list_edit/check.rs`, beside `Doc` and `ListEdit` in `list_edit.rs`:

```rust
/// An edit a command proposes; the judge decides whether it commits.
struct Candidate {
    /// In order and disjoint, in the text before the edit, as `ListEdit::hunks`.
    hunks: Vec<Hunk>,
    /// Where the caret lands, as `ListEdit::caret`.
    caret: ByteOffset,
    plan: Plan,
}

/// The parse the command means the result to have, as changes to the old parse. What the plan
/// does not name keeps its place.
#[derive(Default)]
struct Plan {
    /// Old items the edit removes.
    removed: ByItem<Removed>,
    /// Old items the edit keeps but changes.
    changed: ByItem<Changed>,
    /// Items that open in the result, in document order: the ones the hunks write, and a fallback
    /// marker that opens once no paragraph is left for it to continue (D8).
    added: Vec<Added>,
    /// Quote openers in the result that no old quote maps to: an exit's quote opening again on
    /// the lines below it (J1 amendment 1).
    opened: Vec<ByteOffset>,
    /// Old empty items that may read as no item until text arrives: each one a `⇥` or `⇧⇥` batch
    /// moves, a moved item's descendants and the siblings `⇧⇥` adopts included, since the move can
    /// leave it under a paragraph (D4, D8).
    transient: ByItem<usize>,
}

/// Entries sorted by the old item each names, one per item, so the judge finds one by binary
/// search: built only through `FromIterator` or `From<[T; N]>`, which sort.
struct ByItem<T>(Vec<T>);

struct Removed {
    /// An index in the old `Structure::items`.
    item: usize,
    /// The item that receives the lines it held; `None` when they leave every item.
    heir: Option<Who>,
}

/// An old item the edit keeps: its marker, its place or its lines change.
struct Changed {
    /// An index in the old `Structure::items`.
    item: usize,
    /// Its marker's first byte in the result, when a hunk rewrites the marker; else it maps.
    marker: Option<ByteOffset>,
    /// Its new place; `None` keeps the old one.
    place: Option<Place>,
    /// An item whose held lines below this item's marker this item now holds.
    takes: Option<Who>,
}

/// Where an item sits in the parse of the result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Place {
    parent: Option<Who>,
    /// `None` for its list's first item.
    previous: Option<Who>,
}

/// An item of the plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Who {
    /// An index in the old `Structure::items`.
    Old(usize),
    /// An index in `Plan::added`.
    New(usize),
    /// The judge's own: an item no plan names, opened on the old fallback line starting here (R2).
    Fallback(usize),
}

struct Added {
    /// Its marker's first byte, in the result.
    marker: ByteOffset,
    place: Place,
    /// An item whose held lines below this item's marker this item now holds.
    takes: Option<Who>,
}

/// Parses of a copy per key at most (decision 4 of 2026-11-27).
const PARSES: usize = 3;

/// The parse of the result `candidate` makes, when it holds.
fn judge(doc: Doc<'_>, candidate: &Candidate) -> Option<Markdown>;

/// The first of `candidates` that holds, as a `ListEdit`; `None` when none of the first `PARSES`
/// does.
fn first_holding(doc: Doc<'_>, candidates: impl IntoIterator<Item = Candidate>) -> Option<ListEdit>;
```

- An unnamed old item has the parent its marker line's intended holder derives from its old parent,
  as for any line (below). A `Who::Old` that names a removed item is a plan bug. `ByItem` sorts
  a plan's removals, changes and transient items by construction; debug builds assert that it
  names no item twice.
- **A line's intended holder is derived**, never listed. Start from its old chain: the items that
  hold it and the first item that opens on it, outermost first, and the quotes between them. Read each removed item as
  its `heir`, or drop it when it has none. The holder is the deepest item left that no quote below
  a kept item takes out of the gutter (L3'; D1). So `- |a\n  > - b\n  >   c` gives `c` to `b`,
  whose quote leads once `a` goes. Then, when an added or changed item `takes` that holder and
  its marker lies above the line, the line goes to the lowest such item. So `↩` rule 6's new item
  takes the caret item's lines below it, `⇧⇥`'s last outdented item takes its old parent's, and
  `⌫` names its removed item's `heir`.
- Every item whose marker a hunk rewrites has `Changed::marker`, as an added item has `marker`: a
  renumbering, a kind change, a width-shifted marker.
- The plan states the command's meaning, as P0a states it for the tests (Tests). It names a
  previous sibling only where condition 1 reads one (R1): for an item it places, and for one whose
  marker a hunk writes as a number or over one. So it predicts no list join or restart of bullets, no item a
  fallback line opens (R2), and no next sibling whose number no hunk writes. A wrong prediction
  can only make the judge refuse, never commit a wrong edit. P0b measures those refusals.
- `Item` stays as D1 has it. The judge reads `Doc::previous_sibling`, `Item::parent` and
  `Line::holder` on both parses.
- `Plan::transient` lists the old empty items that may read as no item until text arrives (D8, the
  exemption). `⇥` and `⇧⇥` mark each empty item their batch moves, a moved item's descendants and
  the siblings `⇧⇥` adopts included (J2); `↩`'s exit shares `⇧⇥`'s run and marks none. Condition 1
  finds the transient items the result reads as no item once per candidate. The judge cannot derive
  the list from the result: with any item read as no item handing its lines on, the window and the
  whole-note judge disagree on `- a\n  - a\n  b c` with `↩` writing `\n    ` at 13 (J2, open
  question 1 of the design audit).

### The leaves

`Structure` gains two fields, filled in the parse's one pass:

```rust
/// Each leaf block, in document order, disjoint.
pub(crate) leaves: Vec<Leaf>,
/// Each front matter's start, in document order (D10, the start).
pub(crate) front_matter: Vec<ByteOffset>,

pub(crate) struct Leaf {
    /// From its first text byte to its last line's end, without its line ending.
    pub(crate) range: Range<ByteOffset>,
    pub(crate) kind: LeafKind,
}

pub(crate) enum LeafKind {
    Paragraph,
    Heading,
    Code,
    Html,
    Table,
    Rule,
    Definition,
    FrontMatter,
}
```

- A tight item's paragraph is a `Paragraph`, though pulldown-cmark opens it with no event. The
  collector reads it from the inline events, as the frozen L3 branch's `Collector::event` does.
  It starts past its first line's blanks, as a loose one's range does: the text event of an
  escape leaves out its backslash, so `- \*d` would start a byte later tight than loose.
- **A link reference definition has its own kind**, read from `Parser::reference_definitions`. It
  cannot interrupt a paragraph, so `para\n- |[a]: /u` under `⌫` turns it into paragraph text. As a
  `Paragraph`, as the frozen L3 branch merged it, the judge would pass that edit.
- **Tightness is not checked.** Inkra's parse records none, and the layout paints a tight and a
  loose list alike. A tight item's paragraph is a `Paragraph` with a loose one's range.
- pulldown-cmark keeps only the first definition of a label, so a repeated `[a]: /v` line has no
  leaf.
- A line's **leaf kind** is `Option<LeafKind>`: the kind of the leaf that holds its text start, or
  `None`. A blank line, an empty marker line and a repeated definition have `None`. `None` compares
  as a value, never as a wildcard: a line that goes from `None` to `Paragraph` changes its kind. A
  setext heading is a `Heading` from its first line.

### What the judge compares

- **The map**, the one offset mapping the judge uses. An old offset `o` maps to `o` plus the
  growth of every hunk whose range ends at or before `o`. `splice.rs`'s `Map` is its one owner;
  `⌘L`'s `moved` (`cycle.rs`) and the judge both read it, as they share `splice::spliced`. `Map`
  also owns what the judge and the plans derive from it: `ahead`, the first hunk that ends past an
  offset; `replaces`, whether that hunk replaces it; `back`, the inverse, `None` on a byte a hunk
  writes; and `written_at`, where a hunk's text starts in the result. `⌘L`'s `landed` keeps its own count of growth on purpose: it places
  a line's start before an insertion at it, the other side of the map's boundary. It is
  not `Diff::map(_, Bias::Right)`, which sends an offset at or inside a replaced range past the
  inserted text (`anchor.rs:29-33`). The judge maps only offsets that no replaced range holds: a
  line's typed start (`Line::typed_start`, its first text byte past its inner `>`s and the blanks
  after them), a quote's opener, and an item's marker that no hunk rewrites. A rewritten
  marker's result offset comes from the plan (`Changed::marker`), so no rule decides where it lands.
- **A kept line** is an old non-blank line where no hunk writes past its typed start. A hunk may cut
  or insert blanks before the typed start, or rewrite the marker; the line is still kept. It maps
  by its typed start.

A candidate holds when all four conditions hold. Each reads only the window (the narrowing, below).

1. **The items.** The result's items are exactly the expected ones: each old item the plan does not
   remove, at its mapped or planned marker, and each added item, at its marker. Each has its
   intended parent: its place's, or its marker line's intended holder. Two owner relaxations
   (2026-11-28) bound the rest:
   - **R1, the previous sibling.** It is checked only for an item the plan places, and for an
     item whose marker a hunk writes where that marker is a number in either parse. Inkra paints a tight and a loose list alike, so a
     list's membership shows only through written numbers: two bullet lists that join, or one that
     restarts, pass.
   - **R2, a fallback line.** A line that reads a fallback item in either parse (D8) may open an
     empty item or not. An expected item there may be absent when the result reads a fallback on
     its line. An item no plan names may open on an old fallback line, as `Who::Fallback`; its
     parent is the line's intended holder.

   No item opens elsewhere, and none moves to another parent. Conditions 2 and 3 still hold every
   line to its containers and its leaf kind, the lines below a fallback line included.
2. **The quotes.** The result's quote openers are the old ones mapped, less those whose opener a
   hunk replaces, and the ones the plan opens (`Plan::opened`). Each old one is nested as deep as
   before (`Structure::quotes`); a planned one's nesting is not compared (J1 amendment 1). A
   quote's nesting counts every quote that holds its line's text, leading or opened in an item's
   text, less those opening past it on its line (L3'), so `⌫` on `- |> q` gives `> q`. The order
   of a line's containers is no condition's: condition 3 catches a quote that leaves or enters an
   item, by the line's holder. A swap of `> - a` for `- > a` passes condition 2; no command was
   found to build one.
3. **The lines.** Every kept line keeps its leaf kind and the quotes that hold it: the ones its
   gutter counts (`Gutter::depth`), and the ones that open inside its innermost item, which no
   gutter counts (D2, the inner quote part). On a marker line that item is the one opening there,
   so the quote an item's text opens holds its line wherever the item moves: `- a\n- > q|` with
   `⇥` gives `- a\n  - > q|` (`Line::text_quotes`). So a line that enters or leaves a quote's
   range fails. A lazy `>` that turns between text and marker keeps every range, and passes: the
   known hole (Known limits, Remaining). An empty
   marker line, with no text to keep, is checked too: its last container byte, a marker or an
   inner `>`, places it in the result. pulldown-cmark holds no empty marker line lazily, so
   `> p\n* ` leaves `* ` out of the quote, and the line fails. Only a blank line is skipped. Its
   holder in the result is its intended holder, derived from the plan. This is P5 as a runtime
   check.
4. **The boundaries.** Past the last hunk's line, the entries of `items` (marker and end),
   `quotes`, `leaves`, `code_blocks` and `skipped` that start there equal the old ones, shifted by
   the edit's growth. So two blocks that merge, or a boundary that moves, fail here, where every
   line could keep its kind. A transient item's lines are conditions 1 and 3's, so the condition
   starts past the last of them (J2): `⇧⇥` on `- p\n  - a|\n  9. \n     a` gives
   `- p\n- a|\n  1. \n     a`, where the item reads as `a`'s text and hands `a` on. A removed
   item's lines go to its heir, and are conditions 1 and 3's too (L3'): `⌫` on
   `- a\n- |\n  c\n\n  d` gives `- a|\n  c\n\n  d`, where `c` joins `a`'s paragraph.

**The narrowing** (2026-11-28). The four conditions read one window, a span of the old text and
the same span of the result. The judge computes it once per candidate, from the hunks, the plan
and both parses (`check/window.rs`). The parse itself stays whole: the app reuses it.

- **The start** is the start of the first hunk's line, or of the last leaf that starts before that
  line in either parse. A setext underline, a table's delimiter row and a definition's next line
  re-read the leaf above them, and a definition's title can run on from the lines above, so the
  result's leaf can start higher. The start also reaches the line of the first front matter that
  one parse opens above that line and the other does not. The start moves up to the marker line
  of any item the plan names or writes above it.

  pulldown-cmark tries front matter at any block start whose line, past its containers, is `---`
  and blanks (`firstpass.rs:320-331`): in an item, in a quote and mid-note too. It opens one when
  the next raw line is neither blank nor a closing line, and a later raw line, at any depth, lazy
  or not, is `---` or `...` and spaces (`scanners.rs:748-789`, `scanners.rs:535-553`). The block
  ends at a closing line read on the raw line, before any container prefix, so in practice at the
  top level; or where its container ends (`firstpass.rs:1437-1446`). `> ---` closes none,
  so other leaves can lie between it and the closing line its opening rests on. An edit that
  writes or unmakes a closing line therefore opens or unmakes each front matter above whose scan
  that line decides, however many leaves above. Above the first one that changes, both parses
  read alike, so the first difference between the two lists of front matter starts
  (`Structure::front_matter`) is the highest line the edit can re-read. A front matter the edit
  leaves open in both and that reaches the first hunk's line is the leaf above it. This rule
  reaches only the front matter that changes. A rule keyed on closing-shaped lines in the hunks
  would also send every `---` typed below a note's own front matter back to the note's start. The
  two lists hold one entry in most notes, so comparing them costs nothing.
- **The reach** is what the plan names, in the old text: the marker of each item it removes or
  changes, the block of each item another takes lines from, and the markers it writes, mapped
  back by the growth. It reads a removed or changed item's marker, not its block, since the end
  cannot fall inside that block unless the item holds its lines as before: the end's chain of
  items admits no removed item, and a changed one only at its planned marker, as wide past its
  quote part, in a list of its kind.
- **The end** is the line past the first old line `E`, below the last hunk's line and the reach,
  where both parses read alike:
  - the same leaf starts on `E` in both, at the same column and of the same kind, and no leaf
    runs into `E` from above;
  - `E` has the same quote depth (`Gutter::depth`) in both;
  - the items that hold `E` form two chains of one length, and each pair is one item by the plan:
    not removed, opening at its planned or mapped marker, with one content column past its quote
    part and one list kind;
  - no quote opens inside the outermost of them before `E`, in either parse. Such a quote can
    hold `E`, and no gutter counts it.

  With no such line, the window runs to the text's end.

  The chains compare the containers on `E` by position, as pulldown-cmark matches them on each
  line below. A quote has no width: `E`'s text is the same in both, and with one quote depth its
  leading quotes are the same `>`s. An item holds a line by its indent, which pulldown-cmark counts
  from its parent's content, or from the quote part's end. That end is where its scan of the
  `>`s stops: past each `>` it takes one column of the blank there, even of a tab
  (`scanners.rs`, `scan_blockquote_marker`). A continued quote takes up to three columns before
  its `>` (`parse.rs:1515-1518`); when they end inside a tab, the `>` past the tab still matches,
  and the tab's rest is the column it takes (`scanners.rs:160-187`). So on `\t>- a` and
  `\t> - a`, in a quote opened above, the end is the column past the `>` in both, and the blank
  in the second is item indent. Each item's content column is counted from its marker line's
  quote part's end, and two chains of these columns match only where each indent does. A marker followed by blanks alone indents one column
  past it (`CommonMark` 5.2), not past the blanks. Counted from the line's start, `>  - a` and
  ` > - a` both put the content at column 5, though its indent is 3 in one and 2 in the other.
- **A definition widens it.** When a definition starts in the window, in either parse, the window
  runs to the text's end. A definition makes or unmakes a label. pulldown-cmark keeps a label's
  first definition (`firstpass.rs:380`), and only that one has a leaf, so a repeat below gains or
  loses its leaf.
- **Why it is sound.** pulldown-cmark's first pass reads forward. Which block a line opens or
  continues depends on the open containers and the line's text. On `E` both parses hold the same
  containers, each as wide, and start the same leaf. Past `E` the two texts are equal, shifted by
  the growth, so the passes read the same blocks there, shifted. A lazy line past `E` continues
  the leaf `E` starts in both. Past the window every entry is the old one shifted, so a condition
  that read it there would pass.
- **What is decided after the fact.** A reading that a later line settles could escape the
  window. Each one, and how the window holds it:
  - a list's tightness, set when the list ends: it moves no entry the judge reads, since a tight
    paragraph's leaf starts and ends as a loose one's (the leaves), and an item's range does not
    depend on it;
  - the label set: a link resolves against every definition, but only inline events read it, and
    no leaf range depends on them. A label's first definition keeps its leaf, so the definition
    rule widens the window;
  - front matter, opened only when a closing line follows anywhere below: the start reaches the
    first one the parses open apart, and the end syncs on what it changes below the hunks;
  - the end of an HTML block, a fence, indented code and a definition's title, settled by a later
    line: such a leaf spans the first hunk's line, so the start reaches it in the parse that has
    it, and no leaf runs into `E`;
  - a setext heading, a table's header and a definition's destination, settled by the next line:
    the start reaches the leaf above the first hunk's line;
  - an item's end: a line above the window keeps its holder, since the lines between it and its
    holder's marker do not change, and past `E` the same items hold the same lines.
- **The reference.** The whole-note judge stays under `cfg(test)`. A differential property runs
  both on every candidate and asserts the same failed conditions (`check/differential.rs`): `↩`
  from P0a's generators, and `⇥` and `⇧⇥` with the commands' plans and with plans read off both
  parses. It runs again on the varied forms, texts led by an escape and quote prefixes of zero to
  three leading spaces or a tab within them, and a space, none or a tab past the `>`: those feed
  only the differential property, since P0b and the `⇥` properties fail on them on main's
  semantics (History). Targeted cases cover each block that reads back: a setext underline, a
  delimiter row, a definition's next line, the label set, a lazy line, an HTML block, a fence,
  indented code, front matter edited and closed, and a list made loose above an escape. Others
  cover the end's guards, a quote part of another width, a tab before a `>` and a marker line
  blank past its marker among them.

- **Blank lines are not checked.** A blank line's container is decided by the text that follows
  it, which the next key's judge reads. P5 tests the prefix the commands write on them.
- **Two paragraphs that merge** under one holder pass condition 3: no command deletes the blank line
  between two paragraphs of one item, and D5's rule 3 merges one by design.

### The exemption

The D8 transient reading is the judge's one built-in exemption. It reads both parses, since the
reading can be in either. pulldown-cmark reads `- p\n  - ` with `p` as a level-2 heading, and
`- p\n- ` as two items with `p` a paragraph. So `↩` (D3 nested) or `⇧⇥` on `- p\n  - |` leaves
the transient reading, and `⇥` on `- p\n- |` enters it.

- **Condition 3.** A line where the old parse or the result reads a fallback item, an empty marker
  that opens no item (`Line::empty_fallback`), is an empty marker line. Its leaf kind is exempt
  where both parses read one; its quotes and its holder are checked as any line's. A leaf whose
  last line reads a fallback item, a paragraph or the setext heading it became, has the kind
  `Paragraph`: the kind it takes once the item gets text and opens. The heading's range takes in
  the fallback line itself (`- p\n  - ` reads `p` as `2..8`). The exemption covers that kind
  alone. D8 changes kinds, never containers, so every line keeps its quote depth and its holder
  checked, and a line below a fallback line in its leaf keeps its own kind: `para\n* |\n    x`,
  where `x` would turn into code, and `> para\n> * |\nlazy`, where `lazy` would leave the quote,
  refuse. A fallback line continues a paragraph, so only a setext heading changes its kind this
  way: the judge reads the fallback on the last line of a heading that spans two lines or more.
  A transient item the result reads as no item leaves its lines to its planned parent, its marker
  line included: the parent holds them until text arrives. `1. a\n1. |\n   > q` with `⇥` gives
  `1. a\n   1. |\n      > q`, where the quote is `a`'s until the item gets text.
- **Condition 1.** An item the plan marks transient may be absent from the result. The judge then
  requires that the result reads a fallback item on its line, and its children's intended parent
  is then its planned parent: `1. a\n1. |\n   - b` with `⇥` gives `1. a\n   1. |\n      - b`,
  where `b` is `a`'s child until the item gets text. When the item opens, it is checked as any
  other. `⇥` and `⇧⇥` mark each empty item their batch moves, the caret's or one in a moved block
  (D4): a move can leave any of them under a paragraph. J2 built this against J1 amendment 7's
  "only `⇥` on an empty item marks one", pending the owner's answer to Open question 17: `⇧⇥` on
  `- p\n  - a|\n  - ` gives `- p\n- a|\n  - `, where the adopted empty item reads as `a`'s
  heading underline. `↩`'s exit marks none. `⇧⇥`
  and `↩` on a fallback item mark none: the item they make sits at its holder's marker column,
  where pulldown-cmark 0.13.6 opens it, since it continues no paragraph there
  (`firstpass.rs:2150-2156`; J1 amendment 7). Any other fallback line falls under R2: it may open
  or not, under its intended holder.

### Candidates and refusals, per key

| Key and rule | Candidates, in order | Refusal |
|---|---|---|
| `↩` rules 1, 4, 9, 10 | none: the plain key by rule | — |
| `↩` rules 2, 3, 8, D3 | the rule's edit | the plain `\n` |
| `↩` rule 6 | the continuation | the plain `\n` |
| `↩` rule 7 | an empty sibling above; a blank line above | the plain `\n` |
| `⇥`, `⇧⇥` | the whole selection's batch | nothing |
| `⌫` rule 1 | the line goes; the item part goes, the line stays | the plain key |
| `⌫` rules 2, 3, a fallback item | the rule's edit | the plain key |

L3' builds the `⌫` rows (D5).

Every key judges two candidates at most, under `PARSES`. A rule that writes nothing by an owner
decision, as `⇥` on a first item or `⇧⇥` in `- - b`, builds no candidate and parses nothing.

### The app

- **`ListEdit::parsed`** is the judge's parse of the result. The handler applies the hunks with
  `apply_diff` at `parsed_at`, as before (D9).
- **The seed.** `Parses` (`crates/app/src/editor/parses.rs`) gains a one-shot slot per buffer:
  `parses::seed(buffer, base, parsed, cx)`. `EditorView`, the host, fills it before `edit_buffer`:
  in `newline` and `move_items`, and, from L3', in `backspace_markup` when it returns
  `Markup::Edit`. `toggle_task` fills it too: `cycle_tasks` returns a `ListEdit` whose parse is its
  last round's (task boxes spec, D6; design audit 2026-12-05, MD-LIST-5).
- **The slot is taken inside `parses::parsed`**, not in `refresh`: the first caller after the edit
  takes it, whoever that is. `refresh` calls `decorations::sync` first (`mod.rs:136`), and the
  highlighting listener calls `parsed` from there, synchronously (`highlighting/mod.rs:70`). On a
  miss at the new version, `parsed` takes the slot when the slot's base is the version its entry
  holds. It then stores the slot's parse for the new version, so no caller parses.
- **Who clears it.** `EditorView::after_edit` drops an untaken slot when it ends, whether the edit
  landed or not. So the shared `⌫` handler in `text_input` needs no access to `editor::parses`,
  which would reverse the layering: the host fills the slot and the host clears it.
- **The invariant: the buffer's text equals the spliced copy.** The command read the buffer's text
  at `parsed_at`. The diff's base is `parsed_at`, and `apply_diff` applies every hunk or none. No
  other edit runs inside the lease. The slot also stores the result's length, and when `parsed`
  takes it, a debug assert checks that the buffer's length equals it. Two tests assert the
  invariant itself: P0a compares `edit.parsed` with `parse` of the applied text, and the app's seed
  test compares the seeded parse with a fresh one after each key.
- A refusal that takes the plain key seeds nothing: `parsed` parses as for any keystroke.

### The judge and the oracle stay independent

The judge reads `Markdown`, built by `parse`'s collector, and compares it with a plan the command
builds. The oracle (`oracle.rs`, test-only) walks pulldown-cmark's events in a pass of its own, and
writes each command's meaning from the spec's rules (`indented`, `outdented`, and their peers), not
from a `Plan`.

- **The oracle reads every condition the judge checks.** Today it reads items and quotes only
  (`oracle.rs:26`). It gains, in the same pass, each non-blank line's leaf kind and holder. It reads
  the definitions from `Parser::reference_definitions` itself, and a tight paragraph from the
  inline events with its own walk. So a `leaves` kind that `parse` misreads, as in
  `para\n- |[a]: /u`, fails P0a even when the judge passes it.
- **What they share.** Both take their options from `cmark::options`: that is the dialect, which
  must be the same, not a reading. The oracle drops its use of `spans`
  and finds its own line starts. It imports nothing from `check.rs`, `parse`,
  `Structure`, `items` or `spans`. `check.rs` imports nothing from the oracle.

- **The relaxed comparison** is the oracle's own (`oracle/relaxed.rs`). It compares the result's
  items with the meaning by depth, each in order, and by list only for an item whose marker lies in
  text a hunk writes (R1). An item that opens on an old fallback line other than the caret's may
  be missing from either side, and so may a meant item whose line reads a fallback in the result
  (R2). It shares no code with condition 1.

So a plan with the wrong meaning, or a judge that passes too much, fails P0a: the two share
pulldown-cmark and its options, the ground truth, and no code that reads it.

## Performance

- Each list command builds its candidates from the parse already cached for the buffer's version.
  The fallback (D8) is one pass over the caret's line, only where no item opens.
- Finding the caret item costs two binary searches. A sibling, parent or holder costs the depth.
- `↩` writes O(line) bytes, plus the lines that move. With no width shift, it reads the lines below
  the caret item's marker line up to the first non-blank one, not the item's whole block. `⇥` and
  `⇧⇥` cost the moved blocks' lines. Renumbering and the width shift cost the edited list's later
  siblings and their lines.
- **Every list command verifies its edit by parsing a copy, as `⌘L` does** (D10). This reverses the
  earlier rule that no command parses a copy.
- **The success path**, where the first candidate holds: one copy of the text, one parse of it, and
  a check. The parse is the one `refresh` would run anyway, since the seed hands it over. So the
  key adds the copy, about 0.5 MB written at 500 KB, and the check. The copy ends with a `\n`, so
  `parse` does not copy it a second time (`parse.rs:68-73`). The check reads both parses' entries,
  `items`, `quotes`, `gutters` and `leaves`, in the window only (D10, the narrowing). Each condition
  finds the window's start with one binary search per entry list, then walks forward; no condition
  scans the whole note. Two searches remain per use, not per line: the exemption's once per
  multi-line heading, and `is_gutter_item`'s per item a holder walk passes. Its budget is a tenth
  of the parse, 0.5 ms at 500 KB. The `list_edit` bench measures the key less the parse of its
  note, so the copy included: 0.07 ms for `continue` and 0.01 ms for `one_list` at 500 KB, and
  within the parse's noise after the narrowing's reviews (History, 2026-11-28 and 2026-11-29).
- **The failure path**, a stated exception (decision 4 of 2026-11-27): when a candidate does not
  hold, the key parses again. `PARSES` bounds it at 3 parses per key, and no key builds more than
  two candidates today. At 500 KB a parse costs 4.9 ms, so a refused key costs 15–20 ms at worst,
  plus the plain key's own parse in `refresh`. It is rare: P0b measures how rare.
- `Item` grows `Structure::items` from 8 to 32 bytes per item, filled in the existing pass. No
  projected vector is built (D1). `Structure::leaves` adds one entry per leaf block, in the same
  pass. Measure `cargo bench -p inkra-markdown --bench parse -- --quick 'markdown_parse/500000$'`
  before and after L1 and J1; it should stay within noise.
- **A new bench**, `crates/markdown/benches/list_edit.rs`, measures one key on the bench's 500 KB
  note: `list_edit/continue/500000`, `↩` at an item's end whose first candidate holds;
  `list_edit/one_list/500000`, the same key in a note that is one 500 KB list, where every line is
  an item's; and `list_edit/refused/500000`, `↩` in the held heading of J1's regression, which
  judges one candidate and refuses. Run `cargo bench -p inkra-markdown --bench list_edit -- --quick`
  and compare each with `markdown_parse/500000`: the first two should cost the parse plus the copy
  and the check.
- If the parse becomes incremental, the judge moves with it: it parses the edited top-level blocks
  only, since pulldown-cmark's block boundaries depend on local text (Deferred).

## Tests

`inkra-markdown`, `#[test]` tables per rule, input and expected text with `|` for the caret:

- D1: the holder of `c` in `- a\n  - b\n\n  c` is `a`; `1. a\n\npara\n\n2. x` has two lists;
  `> - a\n\n- b` has two lists.
- D2: every rule, each with a quoted variant; `- [x] a|`, `1) a|`, `09. a|`, `- - a|`, `-   a|`,
  `- it|em`, `- a |b` (the blank trimmed), `- a\n  b|`, `|- a`, `- > - a|`, `- a|\n  - c`,
  `- a|\nb`, `- a\n- |b`, `para\n- |abc`, `- p\n  - |abc`, a task's fenced code, an indented code
  block in an item, a fence on a marker line, a top-level fence, a lazy line; the three quoted
  cases `> para\n> - |abc`, `> - a\n>   |b` and `> - a|\nb`; quoted code `> ```\n> x\n> |`; the
  empty marker line that holds lines, `- a\n- |\n  - c`; `- a|\n\n  b`; `9. a|\n   - c`.
- The container prefix: one table over a quote, nested quotes, an item in a quote, a quote held by
  nothing, a lazy caret line, a blank new line, a tab in the indent.
- D3: top level, nested once and twice, inside a quote, an ordered parent.
- D4: one item, an item with children, a run, a run with a non-item line, a first item,
  `> - a\n\n- b`, a top-level `⇧⇥`, a tab in the leading blanks, a held code line, a selection
  inside an item's code, each marker-kind case, `- a\n  1. b\n  2. c` with `⇧⇥` on `b`.
- D5: each rule and each candidate; a task with no text; the first line of a note; an empty marker
  line that holds a child, with a previous sibling, with a parent only, and with a wider previous
  sibling (`10.`); `- a\n- |\nz`; rule 3 in a tight and a loose list, on a first item, with a wider
  previous sibling, and `10. a\n11. |# h\n    - c`.
- D6: an insertion, a removal, a move, a hand-numbered list, a kind change.
- D7: `9.` to `10.` with a held line and a child list, by renumbering, by `⇧⇥` and by `↩`; `10.` to
  `-` under `⇧⇥`.
- D8: `- p\n  - |`, `- p\n  * |`, `1. a\n   1. |` and `para\n- |` under `↩`, `⇧⇥`, `⌫` and `⇥`.
- D10, the judge, on hand-built candidates: per condition, one candidate that fails it alone. The
  L1 regression `"10. a\n\t# h\n\t9. a"` with `↩` at 8 fails condition 1. A lost quote fails 2.
  `para\n- |[a]: /u` under `⌫` fails 3 by its leaf kind alone. A fence opened in an item, which
  swallows the rest, fails 4. Each condition's mutant must die.
- The map: `- a\n  * x\n- |b` with `⇥` inserts two blanks and rewrites `-` as `*`; it holds, since
  its plan gives the rewritten marker's offset. A plan that leaves it out fails condition 1. So
  does a renumbering whose marker grows a digit.
- The exemption, both ways: `⇥` on `- p\n- |` holds, and a plan without the transient mark fails
  it (J2). `↩` and `⇧⇥` on `- p\n  - |`, where the old parse reads `p` as a heading, hold (J1).
- The judge's leaves: a tight and a loose paragraph, a definition, a repeated definition with no
  leaf, a setext heading, front matter.
- Every Known limit that became a refusal has a test that the key refuses on it.
- At most `PARSES` parses per key, and one when the first candidate holds: a thread-local counter
  in `check.rs`, as `cycle.rs`'s `PARSES`. `FALLBACKS`, the counter `Fallback::read` keeps for
  `⌘L` and the list commands alike (`structure.rs`), still allows one fallback pass per command.

Proptests over generated notes: lists of bullets, numbers up to three digits, tasks, quotes, tabs in
the indent, held lines, lazy lines, code blocks and quotes in items, nesting up to four. A quote row
at the depth already open ends no list. The **block forms**
add texts that open a block of their own, or change the block above: `# h`, `> q`, a fence, `***`,
`<div>`, `[a]: /u`, `===`, `---`, a table (`| a |` over `| - |`) and `<span>x` (`BLOCKS`, from the
frozen L3 branch's `notes.rs`, extended).

- **P0a, committed edits match the oracle.** On the generator with the block forms, whatever its
  notes' items read, fallback items included (D8), every edit a
  command commits gives the structure the command meant, as the oracle reads it (D10, the
  independence). Each command states it as a change to the old items, each given by its depth and
  its list: `↩` by rule 6 adds one item, a sibling of the caret item in its list, and gives it the
  old item's children; `⇥` makes the run children of the previous sibling, in its last child's list
  when it has one; `⇧⇥` makes the run siblings of the parent and the following siblings children of
  the run's last item; `⌫` removes one item, whose children become those of the item its text
  joins; `↩` on an empty item removes it or moves it up one level, and rule 2 or 8 adds no item.
  Every other item keeps its depth, its list and its order, and every quote still opens. The
  oracle compares them by the relaxed comparison (D10, R1 and R2). Every
  other line keeps its quotes and the count of items that hold it, whatever the edit. Every
  non-blank line the edit keeps whole, the caret's included, keeps its leaf kind as the oracle
  reads it, with the D8 exemption's reading: a bare marker line no item opens on is left out, and
  a block it ends reads as a paragraph. P0a does not judge the kind of a line a hunk writes a line
  break on past its start: a line the edit splits, and a caret line whose break lands in its
  lead of blanks and `>`s, whose text then moves whole (Known limits, Remaining). Nor does it judge
  the two lines a removed line break joins, as `⌫` on an empty marker line removes one. For `⌫`,
  P0a judges the caret's text, which the key keeps past the markup it removes: its leaf kind, its
  quotes, and its holder, the removed item's heir (L3'). It reads the holders of a kept line, the
  caret's text included, from the line's old containers, each removed item replaced by its
  previous sibling or dropped with its list, by the gutter rule. A container holds a line only past
  the line's lead: pulldown-cmark can end a list inside the next line's lead. P0a also
  asserts that `edit.parsed` equals `parse` of the applied text. A refusal passes P0a, so the
  property skips for cases that now refuse go; a skip stays only for a Known limit that remains,
  named after it.
- **P0b, no dead keys.** On the generator without the block forms, whose notes read as written
  but for an empty marker that may read as no item (D8), every key that builds a candidate commits
  one, or refuses rightly. For `⇥` and `⇧⇥`, P0b also runs with HTML blocks, fences open and
  closed, indented code and tables in those notes. A refusal is right where P0a rejects the
  judge's candidate, every candidate for `↩`, or where a Known limit names it. So a refusal the
  judge owes never fails P0b, and a too strict judge still does: its candidate is sound, P0a
  accepts it, and a limit must name it. P0a reads a blank caret line by D1's holder, as every
  other line: an item's block ends before its range's last line ending in the note, the `\n` the
  oracle appends to parse left out (`caret_item`). It rejects
  none of 1,417,781 commits on 200,000 notes, blank caret lines included. This is no count
  snapshot: P0b judges each refusal on its own note, so a refusal traded for another still fails.
  A Known limit keeps a predicate only where it names refusals of a candidate P0a accepts. The
  others keep their sentence (Known limits) and a pinned example (`indent/refusals.rs`). P0b and
  P0a run 2,000 cases per property in `cargo test` (`with_cases(2000)`, which ignores
  `PROPTEST_CASES`). On 100,000 notes per generator, `↩` needs no `Limit`; for
  `⇥` and `⇧⇥` the predicates are the variants of `Limit`, which `known_limit` reads
  (`oracle/limits.rs`). On a blank caret line it reads them at the line's holder, the item the key
  moves (D1):
  - `Limit::EmptyUnderParagraph`: `⇥` or `⇧⇥` lands a bare marker, the moved item or the first
    adopted sibling, right under a paragraph line of the item that now holds it, in its own quotes,
    and a line below changes once the marker reads as text. It reads down to the first line no
    item opens on, and a blank line or an item that stays ends the read with no change: an item
    with text that moves with it turns into text, or that line, unless it
    is a paragraph a bare item from it down holds, goes on with the paragraph. A change further
    down, as the moved item below a merged paragraph in
    `9. [x] \n   1. [ ] b c\n   10. \n\t   b c\n   99. [x] a\n\t   b c` at 19, is P0a's;
  - `Limit::ParagraphBelowFallback`: `⇧⇥` on a fallback item whose paragraph, or setext heading
    text, goes on below its line;
  - `Limit::OpenBlockAbove`: the line `⇥` moves, or the first line past the item `⇧⇥` moves, would
    go on with a block the item above it ends with: an HTML block right above it, a table right
    above it when no item opens on the line, or an open fence.

  `⌫` takes the same shape (L3', amended slice 3): P0b runs on fallback notes with and without
  code, at the text start of the generated caret's line, and `known_limit` reads `Key::Backspace`
  (`oracle/limits/backspace.rs`). A census of `⌫` at every line's text start of 2,000 notes per
  generator, seven generators, seed 11, finds 44 refusals of a candidate P0a accepts, each named;
  the soak names a fifth cause:
  - `Limit::EmptyUnderParagraph`, 30: the removed item has no previous sibling, and the first item
    past its block, a bare marker at its depth, lies right under a paragraph line of the removed
    item's, as `- |b\n- ` and `> 9. |a\n> 1. `;
  - `Limit::OpenBlockAbove`, 7: the removed item has no previous sibling, and the first non-blank
    line past its block, in its parent's, would go on with a block the item ends with, as
    `- |~~~\n```\nx\n```` and `- |a\n  <div>\n<div>`;
  - `Limit::TextAroundFallback`, 1: a fallback line under text, with a paragraph line or a setext
    heading's text right below it, in its quotes, that no item opens on: the two join once it
    goes, as `- p\n  - |\n    c`, `>\t- a\n>\t  - |\n>\t    c` and `z\n- |\n  a\n- `;
  - `Limit::UnjudgedLine`, 6: where rule 3 shifts the removed item's lines, a line from below the
    caret's to the first non-blank line past its block, or with none to its parent's end, that P0a
    does not judge: blanks and `>`s alone with a tab among them, or past its `>`s a bare marker on
    a line no item opens on, as `> - |a\n>   >\t  >`;
  - `Limit::IndentedCodeJoins`, none on the census: the removed item ends with indented code, and
    the first non-blank line past its block is indented code, so the two read as one block, as
    `123) |    x\n    x`. P0a does not compare block identity.

  On a commit, `⌫`'s P0b runs P0a too, so the quoted items and indented code the refusal
  generators write reach P0a's check.

  P0b's reach. P0b holds at the default case count. The full soak, 1,000 runs of 2,000 cases per
  property, finds unnamed refusals: 4 of 1,000 runs of `⌫`'s refusal property fail on the lane's
  final soak (`r14-soak3.log`). A run stops at its first failure, so that is a lower bound near 2
  per million cases, not a measured rate. Each is on the safe side: the key
  refuses, P0a accepts a candidate it judged, and no cause holds. Each is pinned by its input in an
  `unnamed_refusal_` test, and the next lane owns them (L3', round 14):
  - `⌫`, `    x\n123) |\n    x\n- > q\n  >\n  > r…`, `- a\n123) \n    x\n- |\n\n    x`,
    `10. \n\n    a\n10. |\n\n    ```\n    x\n    ```` and `-     x\n  123) |\n      x\n- > q…`: with
    the empty item gone, the indented code above and below it would join. `IndentedCodeJoins`
    reads only an item that holds the code;
  - `⌫`, `- a\n  - |\n  * \n  a` and `z\n- |\n1. \n- `: with the empty `- ` gone, the empty item
    of another list right below reads as text, since it cannot interrupt the text above. So the
    last `a`, the first item's own paragraph, joins `a *`, or the `- ` past it underlines `z 1.`.
    `TextAroundFallback`'s `text_below` reads only the line right below, where an item opens;
  - `⇧⇥`, `-     x\n|  123) [ ] a\n\n           x\n      x`: the outdent would join the two
    indented code blocks. The lane's base refuses it unnamed too.

  P0b for `⌫` does not hold beyond the generators. On the xdiff corpus, 245 refusals of a
  candidate P0a accepts stay unnamed, all in forms the generators cannot write, in four shapes:
  - 154, a quoted item with a lazy bare marker below it, past no `>`, as `>>* |a\n \t-`;
  - 59, a line below with a tab in its quote prefix, as ` * |a\n \t>- > q`;
  - 14, the caret on the inner of two markers on one line, as ` >\t- - |a\n\t-`;
  - 18, other irregular prefixes and leads, as `   a\n >  - |\n>       1. a`.

  The causes are predicates over the old text, and they are not exact: on the census they hold on
  258 of 13,701 commits, 168 of them `UnjudgedLine`'s. An over-broad cause can hide a refusal of
  another cause in the same shape. Next lane's: the generators write those four shapes, and P0b
  checks each cause's mechanism on the refused candidate's result, so a cause that holds on a
  commit fails. The other `⌫` Known
  limits are refusals whose every candidate P0a rejects, each pinned in `backspace/refusals.rs`:
  `- \n\n- |\n  c`, `1. |a\n2. b` until L4, and `- |<div>\n- b`. P0a rejects `starts_past_one`'s
  candidate, since `2. b` turns into text, so it needs no variant.

  `↩` keeps its own predicates; no census has measured which of them P0a makes redundant:
  - `fallback_opens_above_held`: `↩` leaves no paragraph for a fallback line right below to
    continue, and that line's paragraph goes on below it with a lazy line, or its next line, past
    blank lines, starts past its marker's column, inside the item it opens;
  - `code_below`: `↩` leaves no text on its new line above a line that continued the caret line's
    paragraph four columns or more past its holder's content column, or past its quote part's end
    when no item holds it, a tab's columns past that end included;
  - `splits_unread_box`: `↩` inside a task box the parse does not read, before a heading's text;
  - `unheld_quoted_code`: `↩` at the text start of quoted code that no item holds;
  - `blank_under_empty_marker`: rule 7's second candidate, or rule 2 at a text start, writes a
    blank line right under an empty marker line;
  - `splits_opener`: `↩` splits a line where the rest of the line, read alone, opens an item or a
    quote, or inside its code indent;
  - `splits_fence`: `↩` splits a fence's run, or a line whose rest, read alone, opens a fence.

  Any other refusal fails P0b with its note and caret. P0b measures how often a too strict judge
  makes a key dead. It does not see a wrong candidate the judge refuses: P0a rejects that
  candidate, so the refusal passes (Open question 20). P1's continue half yields to `fallback_opens_above_held`,
  `code_below` and `splits_unread_box`, the only refusals at a marker line's end past text.
- **P1.** P1 runs at a marker line's end with text, children and blank lines below included,
  where `continue_list` commits rule 6. Where `↩` builds no candidate or refuses, there is no round
  trip: `prop_assume!` rejects the case, and `↩`'s refusals are P0b's (Open question 20). After
  `↩`, `remove_markup` on the new item must commit, so P1 cannot pass on a `⌫` refusal. The text
  comes back up to each line's lead: the same number of lines, each equal once its blanks, tabs
  and `>`s before the text are stripped. `↩` writes the container prefix before a moved lazy line,
  by design (D2, rule 6), and `⌫` keeps it: `- a|\nb` gives `- a\n  b` back. A second round trip
  at the same offset is a fixed point: `↩` and `⌫` both commit and give that text back byte for
  byte, so no lead drifts. P1 asserts the caret exactly in both rounds: the offset `↩` was pressed
  at, plus the blank lines `↩` put the item past, since rule 1 puts the caret at the end of the
  line above the removed item, blank or not, and a second `⌫` removes that blank line (L3'; Open
  question 22). Pinned by `enter_past_a_blank_line_then_backspace_leaves_the_caret_on_the_blank_line`.
  P0a judges both `⌫` edits, not P1's `↩` edits: `newline::properties` runs P0a on notes of its
  own. P1 runs on `fallback_case`,
  which writes no block forms, no varied forms, no tables and no indented code, and fences only
  held in an item. P1 reads only the end of a marker line with text. On seed 11, round 1 rejects
  102 of 2,000 cases, 16 of 256, and 5,210 of 100,000; about three cases in four are no such line
  end, and pass with no check.
- **P5, the container prefix.** Every `\n` a committed edit inserts is followed by the container
  prefix of its line. The oracle puts each such line, once text follows it, in the quotes and items
  the command meant. The judge checks kept lines at runtime (condition 3); P5 covers the new and
  blank lines it does not check.
- **P2.** `indent_items` then `outdent_items` on an item with no sibling below restores the text, on
  bullet and on sequential ordered lists.
- **P3.** `outdent_items` writes no non-blank byte outside the markers it rewrites, and `⇧⇥` with
  no item writes nothing.
- **P4.** After `continue_list` by rule 6, the new line holds a gutter item, and a task when the
  caret item was one (`Markdown::task_at`).
- **Mutants.** On L3', the markdown diff run at a 180 s timeout leaves one miss and one timeout
  (`r14c-mutants-markdown.log`). The miss, `hand_over`'s `item + 1` → `item * 1`, is equivalent.
  Under rule 3 the item's marker line holds text, so the item is never empty. Under rule 1 the
  item is in `removed`, whose end `bounds` already folds in, and no holder names a removed item.
  The timeout, `Heir::item -> 1`, loops in `chain_holder` and `intended`: removed item 1 becomes
  its own heir. Next lane: a `debug_assert!` in `Batch::written` that `removed` and `transient`
  are disjoint would kill the miss and state the invariant; L3' does not add it.

`app`, headless `#[gpui::test]` against `MemFs`, one `simulate_keystrokes` test per binding:

- `enter` continues `- a`, and on the empty item leaves the list.
- `tab` nests `- b` under `- a`; `tab` on a paragraph inserts `\t`.
- `shift-tab` outdents; `shift-tab` on a paragraph changes nothing.
- `backspace` turns `- [ ] a` into `- a` in the editor, and deletes one byte in the name field.
- `cmd-z` after each restores the text in one step, and puts the caret where D9's table says: one
  test per row, rule 7, D3 nested and rule 2 at the text start included.
- A command on a stale parse, made by a write that skips `refresh`, edits nothing.
- The seed: after `enter`, `tab`, `shift-tab` and `backspace` each commit, with highlighting on, no
  caller of `parses::parsed` parses: the count covers `refresh`, `decorations::sync` and the
  highlighting listener. The seeded parse equals `inkra_markdown::parse` of the buffer's text. A
  diff that does not land leaves no slot behind after `after_edit`.
- Each refusal: `enter` in `"10. a\n\t# h\n\t9. a"` at 8 inserts `\n`; `tab` on a refused batch
  writes nothing; `backspace` on a refused `⌫` deletes one grapheme.
- Keys pressed in a row each read the previous edit's parse: `- a` then `enter enter` leaves the
  list, `1. a` then `enter b enter` gives `3. `.
- The caret of a `ListEdit` snaps against the new parse: `- a\n  b |\n  c` with `enter` lands at
  the new line's text start, not at 13. `backspace` on `- a\n- |\n  3. c` gives `- a|\n  1. c`.
- `keymap/tests.rs` passes: `tab` and `shift-tab` are bound in the editor context alone.

After L1 and L2, render the `markdown-lists` scene with a continued and a nested item, and look at it.

## Slices

Each slice is vertical, shippable alone, and ends green on `./scripts/check.sh`, then runs the
markdown mutants on the diff with zero missed (CLAUDE.md, Commands). A slice that touches `app`
runs the app mutants on its diff too.

**Built.** L1, `↩` continues and leaves, is on `main`. L2, `⇥` and `⇧⇥`, is PR #86, merged before
J1: its edit-building code survives as the candidates' builders. L3, `⌫`, is frozen on
`list-editing-l3` and rebuilt as L3'. J1 is PR #87 and the narrowing PR #88, both on `main`. The
simplification, the quote part's end, J2 and L3' are built, not yet on `main` (History). L3' is
on `da-l3`: `⌫` on the judge, P0a, P0b in J2's shape with four `Limit` variants for `⌫`, P1 and
the `list-backspace-hands-over` scene. L4 is not built.

1. **J1, the judge and `↩`** (~2.5 d). `Structure::leaves`, with the tight-paragraph collector from
   the frozen L3 branch and `Definition` read from the reference definitions. `check.rs`:
   `Candidate`, `Plan`, `judge`, `first_holding`, `PARSES`. `ListEdit::parsed` and the `Parses`
   seed. `↩` through the judge, every rule as D2 and D3 give it, rule 7 as two candidates. Until J2,
   `⇥` and `⇧⇥` fill `parsed` by parsing their result unjudged, so every command seeds `Parses`.
   Accepted when:
   - the L1 regression `"10. a\n\t# h\n\t9. a"` with `↩` at 8 refuses, in a markdown test and in an
     app test that gets the plain `\n`;
   - the judge's per-condition tests, the map test, the exemption test that leaves the transient
     reading and the leaves tests pass, and each condition's mutant dies; the test that enters it
     comes with `⇥`'s mark in J2 (J1 amendment 7);
   - the oracle reads each non-blank line's leaf kind and holder in its own pass, with no import
     from `parse`, `Structure`, `items` or `spans`, and `BLOCKS` holds the extended forms;
   - P0a, P0b, P1's continue half and P5 pass for `↩`, with the generator's block forms in P0a;
   - `blank_under_empty_marker` and `splits_opener` leave the P0a skips in
     `newline/properties/skips.rs` and become P0b's predicates. `unheld_quoted_code` stays a P5
     skip, for its Known limit;
   - the app's seed test passes with highlighting on, and the parse counter shows one parse per
     committed `↩`;
   - `markdown_parse/500000` stays within noise, and the new `list_edit` bench's three figures are
     in the PR. A check above its budget triggers the narrowing before J2 (D10).
2. **J2, `⇥` and `⇧⇥` through the judge** (~1.5 d). Their plans: the changed runs with their
   rewritten markers, the adopted siblings, `takes` for the last outdented item, `Plan::transient`
   and `⇥`'s transient mark (D4). `ItemEdit`, and nothing on a refusal. Accepted when:
   - L2's property skips for an empty item above a blank line, and the empty-item skips, leave P0a,
     which passes without them; `empty_above_blank` becomes P0b's predicate;
   - `⇧⇥` on an empty item above a blank line writes nothing, by a test;
   - P0b, P2 on bullet lists and P3 pass for both keys, with one parse per committed key;
   - `⇥` on `- a\n- |` gives `- a\n  - |`, and `⇧⇥` on `- p\n  - |` gives `- p\n- |`, through the
     exemption.
3. **L3', `⌫` on the judge** (~1.5 d). D5 as written here. From the frozen L3 branch it reuses the
   `backspace_markup` seam and the shared handler (`text_input/actions.rs`), the move of
   `impl InputHost` to `editor/host.rs`, `held_column`, the shape of `hand_over` and `adopt`'s use,
   the tests table with its expectations rewritten, the properties and the scene. It deletes
   `continues`, `loose`, `Item::opens_paragraph`, `Structure::paragraphs` and the merge of
   definitions into it, all replaced by D10. `Markup` replaces the edit with no hunks for a stale
   parse. `EditorView::backspace_markup` fills the seed; `text_input` gains no `Parses` access.
   Accepted when:
   - rule 3 writes spaces in a tight and a loose list, by the D5 tests;
   - every L3 Known limit refuses, by a test each, and `- a\n- |\nz` takes rule 1's second
     candidate;
   - `1. |a\n2. b` refuses, pinned by a test that L4 flips;
   - P0a, P0b, P1 whole and P5 pass for `⌫`. P5 holds trivially: `⌫` inserts no `\n`.
   - Amended by the lead after J2 (2026-12-06). P0b takes J2's shape for `⌫`: a refusal is right
     where P0a rejects every candidate the judge read, or where a `Limit` names it. No predicate is
     written up front. A census counts the refusals whose candidate P0a accepts, per cause; a
     cause counted above 0 gets a `Limit` variant, and every other `⌫` Known limit gets one pinned
     refusing input (`backspace/refusals.rs`). `starts_past_one` should need a variant until L4,
     since P0a checks no numbers yet.
   - P0a judges no line that a line break, written or removed past the line's start, splits or
     joins. So after `⌫` removes the `\n` before an empty marker line, P0a judges neither of the two
     lines it joins. It then cannot see the leaf kind of the line above, pinned by
     `p0a_judges_neither_line_a_backspace_joins`.
4. **L4, renumbering on the judge** (~1 d). D6 in every command as marker hunks in its candidates,
   D7 for renumbered widths. Accepted when:
   - P0a's generator includes hand-numbered lists and checks numbers, and P2 passes on ordered
     lists;
   - `1. |a\n2. b` gives `a\n1. b`, and P0b passes without `starts_past_one`;
   - a sibling renumbered to `1000000000.` refuses, by a test.

## History

- 2026-11-19: drafted from the list-typing audit, after the owner approved chantier A (`56b97c65`).
- 2026-11-19: the owner decided Open questions 1–7 and 9. A red-team review, checked with
  pulldown-cmark 0.13.6, found:
  - B1, only `-` makes a setext heading; `*`, `+` and `1.` read as text. Rewrote the facts (D8),
    gave each command its fallback rule, and made `↩` at a text start write a sibling above or a
    blank line (D2, rule 7).
  - B2, siblings had meant the same parent, so `1. a\n\npara\n\n2. x` renumbered across two lists
    and `> - a\n\n- b` with `⇥` made indented code. `Item` now records its list (D1).
  - M1, a held line's item was the last marker above it; it is now the holder (D1).
  - M2, a wider marker broke its item's lines: the width shift (D7, decision 4).
  - M3, `⇧⇥` in place left an adopted ordered run as text: it renumbers from `1` in L2 (D4).
  - M4, the code rule used the hang column, wrong for a task's code: a code line copies its item
    part (D2, rule 2).
  - M5, L1 lacked the empty-item exit, so it was not shippable: D3's top-level case moved into it.
  - Minor findings: the readers of `Structure::items` (D1), the `parsed_at` stamp and the stale
    parse (D9), the caret after `⌘Z` (D9), a selection in an item's code (D4), lazy lines in a
    split (D2, rule 6), and the central property P0.
- 2026-11-19: the owner accepted Open question 8's option a. A second review of `e30bd84a` found:
  - Two majors, one cause: rules 2, 7 and the lazy-line indent wrote their own prefixes, so
    `> para\n> - |abc`, `> - a\n>   |b` and `> - a|\nb` left the quote or the item. Fixed by one
    invariant, the container prefix, which every inserted `\n` takes (D2), and property P5.
  - An empty marker line that holds lines, which decision 6 creates, fell through every rule and
    broke P0 and P1. Derived from them: `↩` continues it (D2, rule 6), and `⌫` deletes it and gives
    its held lines to the item above with the width shift (D5, rule 1). `- a|\n\n  b` now keeps `b`
    in the list.
  - L1 promised P0 without the width shift its moves need: D7 for moved lines moved into L1.
  - D9's caret after `⌘Z` was wrong for rule 7, D3 nested and rule 2 at the text start: a table
    per case, each tested. `ListEdit` makes the caret after a command explicit.
  - Rule 8 could end quoted code: a line in a code block never leaves its quote (D2, rules 2 and 8).
- 2026-11-19: a final review of `5d3f0d62` found that a `ListEdit`'s caret snapped with the old
  parse (now a snap that moves nothing on the new version, then `refresh`, D9), that P1 failed on lazy lines (exception stated, P1),
  that `backspace_markup` returned a `Diff` (now a `ListEdit`, D5), that `⌫` left an ordered child
  list starting past `1` as text (renumbered, D5 rule 1), and that rule 8 had no source for a lazy
  line's `>`s (`Gutter::depth`, D2 rule 8).
- 2026-11-21: the review of L1 found that rule 2 split a quote at a lazy line's text start (its quote
  part now comes from the container prefix), that rules 2 and 8 left a lazy line below outside its
  item or quote (they write its prefix, as rule 6 does), that the fallback read markers in front
  matter and HTML (D8 skips skipped ranges), that rule 6 kept the blanks after the caret and, past
  blank lines, before it (both go), and that the moved-line walk read the whole block with no shift.
  The handler moved to `editor/actions/lists.rs` for the line ceiling, `Item::end` drops its last
  line ending, the stale-parse check runs before `continue_list`, and four cases became Known
  limits.
- 2026-11-25: L2. Its properties against pulldown-cmark found cases the decisions leave open, now
  numbered amendments, L2 amendment 1 to 7. Code comments cite them by number, without the
  slice: a bare "amendment 1" or "amendment 3" in code is L2's. `Marker` no longer carries its
  kind: the commands read it from the text (`list_edit/kind.rs`).
  1. **An item on its parent's marker line** (owner-approved, decision 2 of 2026-11-25, below), as
     `b` in `- - b`, has no blanks of its own to cut: `⇧⇥` writes nothing. `↩` on such an empty
     item deletes its marker alone, so the parent stays, empty: `- - |` gives `- |`, and
     `> 1. - |` gives `> 1. |`. A run that starts on such a line does not move either:
     `- - |y\n  - w|` with `⇧⇥` writes nothing, as `⇥` leaves a run whose first item cannot move.
  2. **`⇥` joins the last child's list only when that list ends the new parent's block**: only blank
     lines follow it there. After a paragraph, as in `- a\n  * x\n\n  p\n- b`, the run starts a
     list of its own: a bullet keeps its byte, a number restarts at `1`.
  3. **A child list of the parent right below the run**, with no blank line above it, is adopted
     too, and restarts at `1`: under the outdented item's paragraph, a list past `1` would read as
     text. `- a\n  - b|\n  9. c` gives `- a\n- b\n  1. c`. With a blank line above, it moves with
     the rest of the block and keeps its numbers.
  4. **Reversed by the owner** (decision 1 of 2026-11-25, below). It made the adopted siblings join
     the outdented item's last child list, in its kind; they now keep their own.
  5. **Padding.** A restart and an adopted renumbering write `1`, `2`, and so on unpadded; `⇥`'s
     join pads to the last child's digit count, so `01. x` is followed by `02.`. D6 decides the rest
     in L4.
  6. **The width shift reads the written marker.** An item's new content column counts from its new
     marker's end over the blanks already after it, so a tab there counts its columns anew (D7).
  7. **The caret after `⌘Z` on `⇧⇥` whose lowest hunk is a marker rewrite** snaps past the item
     part, to the text start: `1. a\n   - b|` with `⇧⇥`, then `⌘Z`, puts it at 9, not 8 (D9).
- 2026-11-25: the owner decided L2's open points.
  1. **The adopted siblings keep their own kind**, as D4 reads literally: they shift, and an ordered
     run restarts at `1`. `- a\n  - b|\n    1. x\n  - c\n  - d` with `⇧⇥` gives
     `- a\n- b\n  1. x\n  - c\n  - d`: `c` and `d` stay bullets, a list of their own right after
     `x`'s. L2 amendment 4 is reversed; L2 amendment 3 holds, its list restarting at `1` in its own
     kind.
  2. **L2 amendment 1 stands as written**: `⇧⇥` on an item on its parent's marker line writes
     nothing, and `↩` on such an empty item deletes its marker alone.
  3. **`⇥` under an empty item above a blank line writes nothing**, as on a first item (decision 7,
     D4). It replaces that case's Known limit.
- 2026-11-26: L3, `⌫`, built on `list-editing-l3` (last commit `78f53a52`), not merged. Its
  properties found five amendments, L3 amendment 1 to 5: (1) an empty item on its parent's marker
  line loses its marker alone; (2) an item's lines go where its text goes, decided by whether the
  text continues the paragraph above (`continues`, `Item::opens_paragraph`, `Structure::paragraphs`
  with the definitions merged in); (3) a stale parse edits nothing under `⌫`; (4) `1. |a\n2. b`
  leaves `2. b` as text until L4; (5) in a loose list, the marker becomes spaces to the previous
  sibling's content column. It also accepted five Known limits.
- 2026-11-27: **the approach changed: checked list edits (D10).** Three reviews of L3 each found
  edits that broke the structure, and every one was the same class: a command predicted how
  `CommonMark` reads its bytes, and the prediction missed a block it did not read. Each fix widened
  `continues`, from paragraphs to headings, its own block, definitions, setext and tables. An
  advisor's report traced the class to the predictions themselves. The owner decided four points,
  all binding:
  1. **Adopt the judge**, as D10. The advisor's other candidate, a tree with a round-trip printer,
     is rejected: it is the block grammar backwards, and it rewrites bytes nobody edited.
  2. **The refusal**: when no candidate holds, `↩` and `⌫` take the plain key, and `⇥` and `⇧⇥`
     write nothing.
  3. **`⌫` rule 3 writes spaces everywhere**, as CodeMirror does: the marker and its blanks become
     spaces up to the previous sibling's content column, in tight and loose lists alike. It
     replaces the deletion in a tight list, and generalises L3 amendment 5.
  4. **Performance**: a stated exception. On the failure path only, a key parses at most 3
     candidates, as `⌘L` does. The success path's parse goes to `refresh`, so it costs nothing
     extra.

  What the revision supersedes, stated plainly:
  - **L1** (2026-11-21): its fixes stand. Two of its Known limits become refusals: the blank line
    under an empty marker line, and the `1000000000.` sibling. Rule 7's first-item test, from the
    first review's B1, is replaced by rule 7's two candidates.
  - **L2** (2026-11-25): L2 amendments 1, 2, 3, 5, 6 and 7 stand, 1 and 3 as owner decisions. Its
    property skips for an empty item above a blank line go. That Known limit becomes a refusal for
    `⇧⇥` and D3's nested `↩`; `⇥` keeps the owner's rule.
  - **L3** (2026-11-26): L3 amendment 1 stands, in D5 rule 1. L3 amendment 2's rule stands,
    owner-approved: the lines go where the text goes. Its test, `continues` with
    `Item::opens_paragraph` and `Structure::paragraphs`, is superseded by decision 3 of 2026-11-27
    and the judge. L3 amendment 3 stands, as `Markup::Stale`. L3 amendment 4 is superseded: that
    case refuses until L4, then renumbers. L3 amendment 5 is generalised by decision 3 of
    2026-11-27. Its five Known limits become refusals.
  - Every other owner decision stands: adopted siblings keep their kind, `- - b`, the `⇥` empty item
    above a blank line, CodeMirror's renumbering rule, the width shift, and the transient heading.
- 2026-11-27: the owner decided Open questions 10–12 as recommended. A red-team review of D10
  (`c1e045b4`), probed against pulldown-cmark 0.13.6, said "revise first". It found:
  - B1, the exemption read only the result, so `↩` or `⇧⇥` on `- p\n  - |` left the transient
    reading and failed condition 3, against D8 and L1. The exemption now reads both parses.
  - B2, the map was called `Diff::map(_, Bias::Right)`, which places a rewritten marker past its
    new text, so every kind change and renumbering failed condition 1. The map is now defined once,
    as `cycle.rs`'s `moved`, and a rewritten marker's offset comes from the plan
    (`Changed::marker`).
  - B3, P0b could not pass: the generator without the block forms still reaches refusals. P0b now
    allows exactly the Known limits that are refusals, each by a named predicate. L3''s allowance
    narrowed to `starts_past_one`.
  - B4, nothing independent checked condition 3: the oracle read items and quotes only. It now
    reads each line's leaf kind and holder in its own pass, P0a checks kept lines' kinds, and
    `BLOCKS` gained definitions, setext underlines, a table and inline HTML.
  - The seed slot is taken inside `parses::parsed`, since highlighting parses before `refresh`; the
    host fills and clears it, so `text_input` never reaches `Parses`; a repeated definition has no
    leaf, and `None` compares as a value; the bench gains a one-list note; a debug assert checks
    the seed's length; P1 asserts both commands commit.
  - Two simplifications: conditions 1–3 read the whole note, so the edited span is gone until the
    bench calls for it, and a line's holder is derived from the plan. Deriving it from `removed`
    alone missed `↩` rule 6 and `⇧⇥`, which move lines with nothing removed, so added and changed
    items carry `takes`.
- 2026-11-28: J1, the judge and `↩`, built on `list-editing-j1`. Its tests and properties found six
  amendments; code comments cite them as J1 amendments:
  1. **Rule 8's exit restarts its quote, and the lists across it.** An exit from an empty quote
     line inside a quote ends the quote, and the lines below open it again. `Plan::opened` names
     that opener, which no old quote maps to; condition 2 expects it and compares no nesting for
     it. Each list that crosses the line starts again below it: its first item there has no
     previous sibling (`plans::exited`). P0a's oracle states both.
  2. **A candidate does not rewrite the quote part it writes back.** Rule 2's and 8's split at a
     text start, and both rule 7 candidates, start their hunk past the bytes of the line's quote
     part that the written text begins with. Written at the line's start, the hunk replaced or
     moved the quote's opener, so condition 2 lost the quote: `> - [ ] |b` refused.
  3. **Condition 4 starts past a split leaf.** When an old leaf runs on past the last hunk's
     line, condition 4 starts at the line after that leaf. A split makes the rest of the leaf a new
     leaf, which starts past the last hunk's line, so `- a|\n  b` refused. Condition 3 checks the
     kinds of those lines.
  4. **Condition 3 reads a line from its text start.** A line with no text past its text start,
     an empty marker line, is skipped as a blank line is; condition 1 checks its item. A line a
     hunk writes on past its text start keeps its head, so the head is checked as a kept line,
     unless a hunk replaces the text start: `> - a\n> <|div>` turned `<` into text the item
     continues, and now refuses. A line's leaf kind is the kind of the first leaf that reaches the
     line from its text start: a task box the gutter does not read can lie between, as before a
     setext heading's text.
  5. **The exemption reads fallbacks.** `FALLBACKS` still bounds the command at one pass. The
     judge reads one more on the last line of each setext heading a kept line lies in, each
     heading once, and one on a line that fails otherwise: `para\n- |` reads three.
  6. **Two more refusals, each named for P0b.** `unheld_quoted_code`: at the text start of
     quoted code that no item holds, the split loses the code indent, and the judge refuses it.
     `joins_lists`: D3 at the top level on the one item of a list between two lists of one kind
     joins them, which condition 1 refused, as in `1. a\n- |\n1. a`. Open question 13, since
     decided: the join commits (D3).
  7. **`↩` and `⇧⇥` on a fallback item mark nothing transient** (owner decision, 2026-11-28). The
     item they make sits at its holder's marker column, so it continues no paragraph and always
     opens: pulldown-cmark 0.13.6 lets a list item interrupt a paragraph when no container is
     current (`firstpass.rs:2150-2156`). Only `⇥` on an empty item marks one, so `Plan::transient`
     and condition 1's transient branch wait for J2, which has their one producer.
  8. **Rule 6 names the fallback child** (owner decision, 2026-11-28). Typing `- a`, `↩`, `⇥`,
     then `↩` at the end of `a` refused: the empty new item leaves the fallback `-` below no
     paragraph to continue, so it opens, and no plan named it. The plan now adds it, the new item's
     first child in a list of its own, with no lines taken (`plans::continued`). `Plan::added`
     holds the items that open in the result, written or not. The fallback child's own effects on
     the lines below stay refusals (Known limits).

  The success path's check costs about 2.5 ms at 500 KB, against the 0.5 ms budget: the
  `list_edit` bench's `continue` key, 7.65 ms, less the parse of its note, 5.17 ms. J1's review
  split it by condition: condition 1 38 µs, condition 2 80 µs, condition 3 1.65 ms, condition 4
  11 µs. That triggers the narrowing before J2 (Performance).
- 2026-11-28: J1's review. Its fixes, on `list-editing-j1`:
  - The exemption covers one leaf's kind, on the lines at or above the fallback line (D10,
    condition 3), and reads the line's leaf as `Leaves` does. J1 amendment 7 drops the transient
    mark.
  - P0a and P0b run on fallback notes and check every edit's containers. They found the fallback
    outdent's missing width shift (D7, D8) and a tight paragraph's leaf that ended before its
    trailing blanks; both are fixed. Their new refusals are named for P0b (Known limits).
  - The list join commits (D3, Open question 13). `splits_opener` parses the line's rest alone.
  - One owner each: `Hunk::growth`, and `splice.rs`'s `spliced` and `Map`, which `⌘L` and the
    judge share; one bench note.
- 2026-11-28: J1's second review. Its fixes, on `list-editing-j1`:
  - The list join reads quotes (D3). The plan joined two lists across a quote boundary, which the
    judge then refused, so `> 1. a\n\n- |\n\n1. b` took the plain key. The plan now asks every line
    between to lie in as many quotes; the oracle asks the three items to share their innermost
    quote. The generator's `Row::Quotes` changes the quote prefix inside a note, so P0a and P0b
    reach such notes.
  - The oracle's `⇧⇥` merges two child lists only within one quote, so a list in a quote no longer
    reads as joined to the one above it.
  - J1 amendment 8: rule 6 names the fallback child. `fallback_below` keeps the cases that leave a
    blank line or an empty fallback item; `fallback_child_holds_below` names the new refusals.
  - The `↩` tests split by topic: continuations, exits, splits and refusals.
- 2026-11-28: the narrowing, on `list-editing-narrow` (D10, the narrowing; Performance). The four
  conditions read one window; the whole-note judge stays under `cfg(test)` as the reference. The
  differential property agreed at 2000 cases per generator and once at 30000. Its targeted cases
  hold one block per form that reads back, and one per guard of the window's end. The
  `list_edit` bench now runs at 5, 50 and 500 KB and adds `one_list_parse`, the parse of the
  one-list note. J1's review had read `one_list`'s check as 5.3 ms, against the wrong parse. The
  check is the key less the parse of its note, the copy included (`--quick`, medians):

  | Size | `continue` before → after | Its check | `one_list` before → after | Its check |
  |---|---|---|---|---|
  | 5 KB | 72.9 → 58.4 µs | 16 → 1 µs | 95.8 → 86.3 µs | 15 → 2 µs |
  | 50 KB | 704 → 519 µs | 190 → 13 µs | 947 → 801 µs | 189 → 8 µs |
  | 500 KB | 7.65 → 5.15 ms | 2.48 → 0.07 ms | 10.69 → 8.77 ms | 2.13 → 0.01 ms |

  The parses measured 56.5, 514 µs and 5.17 ms before, 57.5, 506 µs and 5.08 ms after; the
  one-list note's 80.9, 758 µs and 8.56 ms before, 84.7, 792 µs and 8.76 ms after. Run-to-run
  noise is a few percent of the parse, so the checks below 20 µs are within it. `refused` did not
  move, 5.81 → 5.78 ms at 500 KB: its cost above the parse lies outside the check.
- 2026-11-28: the narrowing's review, on `list-editing-narrow`. It found two defects, each run:
  1. **Tightness moved a leaf below the window.** A tight paragraph's leaf started at its first
     inline event, a loose one's at its `Paragraph`; an escape's backslash lies between. So in
     `- a\n- \n- b\n- c\n- \*d`, `↩` at 6 made the list loose past the window: the narrowed judge
     committed, the whole one refused on condition 4. The leaf now starts past its line's blanks
     either way, so both commit. The only readers of `leaves` are the judge, the whole judge and
     the `↩` property's skips, so nothing drawn changes.
  2. **The end's sync counted the quote part as item indent.** It compared content columns from
     the line's start, and a brute force over prefix and indent pairs found 396 disagreements. It
     now counts them past the quote part, as pulldown-cmark does (D10, the narrowing). The same
     reading found a marker line blank past its marker counted to its blanks' end.

  Condition 4 also read every quote of the result to drop the plan's, which scanned the note; it
  now cuts each entry list to the window first. Auditing what pulldown-cmark settles after the
  fact found one more: front matter the edit closes (D10, what is decided after the fact). The
  varied forms make six properties fail on main's semantics, so they feed only the differential
  property; the existing strategies draw the same values as before. Unresolved, on main as here:
  - `⇥` on `> * a\n > * a` writes `> * a\n >  * a`, which reads as two siblings;
  - `⇥` then `⇧⇥` on `>\t- a\n> - a` at 6 gives `>\t- a\n>     - a`, not the note back;
  - `⇧⇥` on `> - a\n>   a\n  >\t  - a\n>     1) a` commits a reading the oracle does not mean;
  - `↩` refuses on `- \[x]\n  - ` at 3, inside the escape: the new line reads `[x]` as a box, and
    no Known limit names it;
  - `↩` refuses on ` >  > - \*d\n >  > - a\n> >   - ` at 30, on no Known limit.

  The bench after the fixes (`--quick`, medians): `continue` 59.1 µs, 526 µs and 5.26 ms against
  the parse's 56.9 µs, 514 µs and 5.29 ms; `one_list` 87.2 µs, 811 µs and 8.83 ms against its
  parse's 84.4 µs, 799 µs and 9.39 ms. The checks are 2–3 µs at 5 KB and 12–16 µs at 50 KB; at
  500 KB the parses' noise, a few tenths of a millisecond, hides them.
- 2026-11-29: the narrowing's second review, on `list-editing-narrow`. Its fixes:
  1. **Front matter opened above the window.** pulldown-cmark tries front matter at any block
     start, in an item, in a quote or mid-note, and finds its closing line by a raw scan to the
     note's end. So `↩` splitting a closing `...` unmade a front matter several leaves above the
     window, in `* ---\n  x\n\n- a\n...` at 16 among others: the narrowed judge committed where
     the whole one, and main, refused. The start now reaches the first front matter the two
     parses open apart (D10, the start). Whether a note should read front matter mid-note at all
     is a rendering question, left to the owner; the parse is unchanged.
  2. **A tab before a continued quote's `>`.** The quote part's end missed pulldown-cmark's partial
     tab: three columns that end inside the tab leave its rest for the column the `>` takes, so
     the blank past the `>` is item indent. The end now follows that scan. A brute force over 35
     quote prefixes for the marker line before and after and for the lines below, 7 marker gaps
     and 6 indents of the last line, 1,800,750 cases, finds no disagreement; it found some
     before. The varied forms put a tab before the `>` too.

  `Sync::same` still maps each marker from the first hunk: a `Map` reads forward only, and the
  chains walk each line's items innermost first. The bench after the fixes (`--quick`,
  medians): `continue` 58.6 µs, 511 µs and 5.14 ms against the parse's 57.1 µs, 514 µs and
  5.16 ms; `one_list` 85.6 µs, 794 µs and 8.72 ms against its parse's 83.5 µs, 780 µs and
  8.86 ms. The checks are 1–2 µs at 5 KB and up to 14 µs at 50 KB; at 500 KB the parses' noise
  hides them.
- 2026-11-29: the simplification, on `list-editing-simplify`, from the J1 step-back review and the
  owner's decisions of 2026-11-28 (D10, R1 and R2; D2, the inner quote part).
  - **R1 and R2 in condition 1.** The plans lose the predictions the relaxations make moot:
    `plans::joined`, `exited`'s restart loop, rule 6's fallback child with `fallback_marker`, and
    the adopted children each changed item named. The oracle loses `joined_lists` and the fallback
    child, and compares by `oracle/relaxed.rs` instead. P0b's `fallback_below` and
    `fallback_child_holds_below` become one narrower predicate, `fallback_opens_above_held`:
    `- a|\n  - \n\n  x` now commits, and `- a\n  b|\n  - ` and `1. a|\n   1. \n   1. ` with it.
  - **A quote inside an item** continues past the item's content column (D2). `Structure::quotes`
    holds each quote's range, so a line knows the quotes inside its holder that reach it. The
    generator writes such quotes.
  - **Main's bugs.** `⇥` and `⇧⇥` count columns past each line's quote part (D4), so `> * a\n > * b`
    nests. An empty marker line's content starts one column past its marker, whatever its blanks
    (`CommonMark` 5.2). `Row::Quotes` at the open depth ends no list, as its doc says.
  - **The 1.8 ms figure.** The review asked to correct a 1.8 ms cost in this History. No such
    figure is on the base: the narrowing's entry already replaced it with measured numbers. The
    figures below are this slice's.
  - **Deviations from the review.**
    1. `outdented_fallback` keeps its added item. The item lands under the holder's parent, not
       under the line's old holder, so R2's derived parent would be wrong for it; and it always
       opens (J1 amendment 7), so naming it costs no refusal.
    2. The oracle keeps its merge of child lists in `outdented`. `⇧⇥` writes the adopted siblings'
       numbers, so R1 checks their list, as in `- a\n  - [ ] \n    1. a\n  9. a`.
    3. An old item the plan does not place takes the parent its marker line's intended holder
       derives. Each adopted child no longer needs a place, which R1 would then check.
    4. The judge gains `Who::Fallback`, an item no plan names on an old fallback line, so its
       parent can be derived. No plan writes it.
    5. `splits_opener`, `code_below` and `splits_unread_box` stay: each names a refusal the
       generators still reach.
    6. Condition 4 compares quotes by their start, as before; a quote's end follows its lines,
       which condition 3 checks.
    7. No `⇥` or `⇧⇥` property runs on the varied forms until J2 judges both keys. `⇧⇥`'s cut
       rewrites a lazy line's tab as spaces, so a second `>` on that line becomes a quote marker.
       `⇥` fails in three ways, each the same on the base (Known limits): a narrowed marker lets a
       quote below join the item, inserted spaces widen a tab so a nested quote becomes code, and
       the shift turns lazy fence lines into a fence. The `⇥` property ran for this slice and was
       removed: on random seeds it failed about one run in fourteen. Its regression,
       `tab_joins_no_list_inside_a_quote_in_the_new_parent`, stays.
  - **Left to the owner.** Rule 10 still takes the plain key on the line an inner quote opens on,
    `- a\n\n  > q|`. Items inside an inner quote are no gutter items, so `⇥` and `⇧⇥` on them
    write nothing, as on `- a\n\n  > - b\n  > - c`.
  - **The review's fixes.** Condition 3 compares each kept line's quotes, the inner ones included,
    so the old deviation 6 is gone. A partly lazy line inside an inner quote takes every inner
    quote, as `quoted_start` now reads it. The generator writes inner quotes past a tab, with no
    blank after `>`, nested, partly lazy, and holding items. `⇥` joins no list inside a quote the
    run is not in. The judge reads a fallback item through one definition, `lines::fallback`.
    `fallback_opens_above_held` allows a refusal only where a lazy line leaves its holder. The
    plans name no next sibling whose marker no hunk writes; `outdented` names none of its parent's,
    since `outdent_run` moves no line past the parent's block. `Marker::at` and `Marker::typed`
    replace the `typed` flag, and `shifted` reads the taken blank from `quote_scan`.
    `items/marker.rs` and `list_edit/columns.rs` keep both files under the ceiling. The corpus and
    the bench are as below: no change in refusals, and base → branch within the parses' noise.
  - **The second review's fixes.** Condition 3 skipped an empty marker line and exempted a
    fallback line whole, so `> - a\n> - ` with the second `> ` deleted committed, as
    `> a\n>\n> - ` did on the base. Every non-blank line now keeps its quotes and its holder; only
    its leaf kind stays exempt (condition 3, D8). The `⇥` property on the varied forms is dropped
    until J2 (deviation 7, Known limits). `inner_prefix` reads no line above the holding item's
    marker line. A full mutants run replaced the iterated one, which had skipped the mutants
    caught before. The corpus is unchanged.
  - **The third review's fixes.** R1 checks the previous sibling of an item whose marker a hunk
    writes where the marker is a number in either parse, so `1.` written over a bullet is read.
    `fallback_opens_above_held` reads past a run of fallback lines, each of which opens once the
    first does, to the line the paragraph went on with: `- a\n  a|\n  * \n  * \nz` refuses
    there. A line of the run may itself move, into the item opened above it:
    `- a|\n  * \n    - `.

  The j1-corpus, `↩` at each line's end and text start, before → after: the 25 hand notes refuse
  3 → 3 keys at the end and 4 → 3 at the start; the 80 docs refuse 139 → 123 and 141 → 123, 0.79 →
  0.70% and 0.81 → 0.71% of the keys a rule handles. The quote-inside-an-item refusals are gone.
  120 of the docs' refusals at each position are a table's rows inside an item (condition 3); the
  other three, on held lines, fail condition 1. The bench, base → branch (`--quick`, medians of
  two runs each): `continue` 58.6 → 59.6 µs, 518.7 → 520.0 µs and 5.19 → 5.19 ms; `one_list`
  86.3 → 86.9 µs, 809.1 → 811.5 µs and 8.72 → 8.92 ms, against its parse's 84.4 → 84.8 µs, 796 →
  803 µs and 8.94 → 9.12 ms; `markdown_parse/500000` 5.13 → 5.09 ms. The checks stay within the
  parses' noise at every size.

- 2026-12-04: the quote part's end, kept once, and `Indent` the one column that crosses lines (D2,
  D9). `gutter()` computed the column where the quote scan stops and kept only bytes. `list_edit` re-derived it in `quote_scan`, which drifted
  once (the partial tab), and elsewhere compared columns from the line's start across lines, or
  against a line it wrote. `Gutter` now keeps `QuoteEnd`, from the one scan `scan_quotes`;
  `Indent` is the one column that crosses lines, and a raw column is private to `items` (D9). The
  written `>`s follow one rule with two encodings (D2): the quote part copies the source line's
  bytes, and an inner quote's `>`s, read by pulldown-cmark's container walk, are written in spaces.
  Two properties pin both against pulldown-cmark. An indent read past an inner `>`, or at a byte
  off its line, panics (D9). The fallback now reads only a line's item part; nested fallback
  markers stay fallback items (D8-N). The judge reads the same rule, so `- a\n\n  > p\n  > * ` with
  its `> ` deleted now fails condition 1, an unnamed item where no fallback stood, where it failed
  condition 3.
  - A sibling's shift may now be negative, as a tab after the new marker reads anew:
    `>-\ta|\n>    b` gives `>-\ta\n> -\t|\n>   b`. Marker moves take a target indent, so `⇥` and
    `⇧⇥` land every item of a run on it, misaligned siblings included.
  - Two refusals of Known limits are gone, as their prefixes now count past their own quote part:
    `>- - a|` gives `>- - a\n>   - |`, and `>   10. a|\n  > a` gives
    `>   10. a\n>   11. |\n  >       a`.
  - A cut inside a tab past a `>` writes the quote's blank even when no column of indent is left,
    so an over-cut line reads `> b`, where it read `>b`.
  - `⇥` and `⇧⇥` on a line whose fallback pass reads a quote, with no holder, found no caret item
    and answered an edit with no hunks, so `⇥` did nothing. They now answer none: `⇥` types the
    plain tab, which D4's "Off a list" gives a line with no caret item, so `b\n|\t> 1.` gives
    `b\n\t|\t> 1.`.
  - `⇧⇥` adopted a child list inside an inner quote as the outdented item's sibling list, and
    moved its markers past the quote's `>`: `- a\n  - |b\n  > 1. c` gave `- a\n- b\n> 1. c`, which
    left `c` outside the item. Adopted siblings are now gutter items only, and an item inside an
    inner quote is never moved on its own: `-\n\t> |- ` writes nothing.

  Measured against base `357d2335` on 59,952 generated notes: 1,706,325 `↩` cases, and 1,766,277
  each for `⇥` and `⇧⇥`. A break is text whose quotes change.

  - `↩`, a refusal → an edit that holds: 17,275. `>>|a\na` gives `>>\n>> |a\na`.
  - `↩`, an edit → another that holds: 80,712. `>>a|` gives `>>a\n>> |`, where base wrote `> > `.
  - `↩`, a break → an edit that holds: 1,292. `> \n\t>|   ```` gives `> \n\t>\n\t>|   ````,
    where base's `\t> ` broke it.
  - `↩`, a break → a refusal: 83. `a\n \t>1. |` takes the plain key, where base deleted the quote.
  - `↩`, an edit that holds → a refusal: 3,736. Known limits, the tab before the last `>`.
  - `↩`, an edit that holds or a refusal → a break: 588. Known limits: 281 D8 headings, 211 fences
    a split opens from indented code, 96 where the written prefix's width moves the tail or a line
    below it.
  - `↩`, a break → another break: 655. `>>* a|\n \t-` writes `>> ` where base wrote `> > `.
  - `⇥`, no hunks → a refusal: 360. `a\n \t>1. |` types the plain tab.
  - `⇥`, no hunks → an edit: 110, of which 9 break (Known limits, J2).
  - `⇥`, an edit → another: 314. Blanks only (305), or a break that now holds (9).
  - `⇥`, an edit that holds → no hunks: 1.
  - `⇧⇥`, no hunks → a refusal: 360. `a\n \t>1. |`.
  - `⇧⇥`, an edit that holds → no hunks: 2,248. `-\n\t> |- `, an item inside an inner quote.
  - `⇧⇥`, a break → no hunks: 1,194. `> - a\n>\t\t>|-`.
  - `⇧⇥`, no hunks → an edit that holds: 19.
  - `⇧⇥`, an edit → another: 1,822. 77 breaks now hold, 9 edits that held now break (Known
    limits, J2), and 589 breaks stay.
- 2026-12-04: the spec realigned on the code as built (audit MD-02), with no change to a decision.
  The status line names what is built. D4, D9 and D10 state the types as they stand, `opened` in
  the plan and an edit with no hunks for `⇥` and `⇧⇥`, and mark what J2, L3' and L4 add. Open
  question 13 records that the join commits unnamed since the simplification. Amendments carry
  their slice, and decisions other than 2026-11-19's their date (Citations).
- 2026-12-05: J2, `⇥` and `⇧⇥` through the judge (design audit 2026-12-05). The 1,481 `⇧⇥` breaks
  P0a found on 60,000 varied notes were the oracle's: it read a D8 fallback line as no item. With
  the fallback meaning, a lazy `>` read as text, an absent item's children one level up, every
  quote opener kept and every kept line's holder checked, the oracle finds none. On those notes,
  every caret: `⇥` 34,015 → 34,194 edits, 6,572 → 6,393 refusals; `⇧⇥` 141,844 → 143,574 edits,
  18,239 → 17,990 refusals, 1,481 → 0 breaks. Of 2,094 refusals no known limit named on 20,000
  `fallback_case` notes, three causes were rules (each moved empty item is transient, condition 4
  starts past a transient item's lines, R1's join stops at a block between) and four are Known
  limits with a P0b predicate each; none is left. S-E's harness: no `↩` row changes, and 554
  `⇧⇥` rows go from no hunks to an edit, 176 of which it flags, all a transient item its oracle
  reads without D8. On 105 of the 108 docs, 312 of 6,744 item lines sampled, both ends, both
  keys: 336 presses apply, none refuses, none breaks. Bench at 500 KB, the quietest run:
  `⇥` 5.24 → 5.29 ms with a 5.50 ms parse, so the check stays under 0.5 ms.
- 2026-12-06: J2's review fixes. The 2026-12-05 count of refusals no known limit names held only
  on notes without block forms, and P0b's predicates were broader than their spec text. P0b now
  runs on `fallback_case` and on `fallback_case_with_code` (HTML blocks, fences, indented code,
  tables), and each refusal it finds is a `Limit` variant whose cause `known_limit` checks; the
  three keys share it (Known limits). The new block forms named `OpenBlockAbove`,
  `LineBelowJoins` and `MarkerNarrows`. With them, 50,000 notes per seed, every caret, both keys:
  0 unknown refusals on seeds 1–8 of `fallback_case` and 1–14 of `fallback_case_with_code`.
  `proptest`'s `with_cases(2000)` ignores `PROPTEST_CASES`, so the soak ran each P0b 110 times:
  220,000 cases for `⇥` and `⇧⇥` and 220,000 for `↩`, none failing. An adopted run that joins a
  list takes its next numbers (D4). `ByItem` sorts a plan's lists, `↩`'s exit marks no transient
  item (J2's harness: 0 rows change), and amendment 7's overturn is Open question 17. `BLOCKS`
  now writes `ça é` with no task box, so the 60,000 varied notes changed: every caret, `⇥`
  33,926 edits and 6,381 refusals, `⇧⇥` 142,234 edits and 17,938 refusals, 0 breaks.
- 2026-12-06: J2's second review fixes. `⇥` and `⇧⇥` refused every item whose text opens a
  quote: condition 3 read the quote as holding the item, so the marker line's leaf changed. A
  line's quotes now count inside its innermost item. P0b's `fallback_case` and
  `fallback_case_with_code` write a quote as an item's text, nested ones included. P0b does not
  run on `case_with_blocks`: its thematic breaks, setext underlines and held HTML lines refuse
  rightly, with causes no Known limit names (287 `⇧⇥` refusals on 5,000 notes, each a wrong
  result by P0a). Each `Limit` now reads its Known-limits sentence. On 20,000 notes per case,
  every caret, a limit named an edit the judge commits 16,313 times before, 7,490 after:
  `EmptyAboveBlank` 4,879 → 15 and `EmptyUnderParagraph` 3,711 → 0. The 15 have a line past
  the blank line in another quote depth. The other variants still name commits, since P0b reads
  a cause's precondition in the old text and builds no moved result. A soak of 110 runs per
  property, 220,000 cases each, found no failure, but the review's 320 runs found 8: right
  refusals `EmptyUnderParagraph` misses, since it reads down to the first line no item opens on
  (the next entry).
- 2026-12-06: J2's third review fixes. P0b's limit predicates failed both ways: too broad, then
  too narrow. P0b now accepts a refusal where P0a rejects the judge's candidate, or where a known
  limit names it (Tests, P0b). On 100,000 notes per generator, seed 11, `EmptyAboveBlank` named
  6,034 refusals, each P0a-rejected, and `MarkerNarrows` none; under `↩` neither limit was needed.
  Their predicates went. The other five each named a refusal P0a accepts, or one on a blank caret
  line: `OpenBlockAbove` 184 and 1,438, `QuoteAboveQuote` 0 and 1,830, `EmptyUnderParagraph` 44,
  `ParagraphBelowFallback` 10, `LineBelowJoins` 0 and 13. P0a rejects none of 1,303,125 commits
  on a line with text and 24 of 114,656 on a blank line, so it judges no blank caret line. On
  seed 12, after the change, 6,884 refusals no limit names, each P0a-rejected. Planted bugs each
  fail P0b on its first run: condition 3 without `text_quotes`, condition 3 failing every quoted
  line, every `⇧⇥` on an ordered item refused, D3's exit refused. A mover that writes ordered
  markers two columns short fails ten pinned `⇥` and `⇧⇥` tests, and P0b only on a blank caret
  line, which P0a did not read then. Since the fourth review fixes P0b no longer sees it: P0a
  rejects the wrong candidate the judge refuses (Open question 20). The lazy `>` hole is recorded (Known limits, Open question 18). A soak then found a right
  refusal P0a accepted: `⇥` at 15 in `1. a\n1. \n   - \n    x\n- a` turns the caret's own line to
  indented code, and P0a's leaf-kind check skipped the caret's line. It now reads it, as condition
  3 does; on seed 11 the census above does not move and P0a still rejects no commit with text.
- 2026-12-06: J2's fourth review fixes. P0a now reads a blank caret line by D1's holder. The
  oracle's `caret_item` kept a blank line past an item's last line in that item, where D1 ends
  the block before its range's last line ending. The 24 blank-line commits P0a rejected now pass:
  it rejects none of 1,417,781 commits on seed 11. The two `⇥` and `⇧⇥` soak failures were right
  refusals, since P0a rejects their candidate for a kept line's leaf kind:
  ``* <div>\n* \n  - ```\n    x\n    ```\n\n  - a`` at 33, and
  `- a\n  1) > q\n     >\n     > r\n  123) a\n\n      x` at 13. With P0a on every line,
  `QuoteAboveQuote` named 15,349 refusals and `LineBelowJoins` 219, each P0a-rejected, so their
  predicates went. `OpenBlockAbove` names 191 refusals P0a accepts, `EmptyUnderParagraph` 44 and
  `ParagraphBelowFallback` 10.
- 2026-12-06: J2's fifth review fixes. Spike S-Q on the `↩` hole was killed, so J2 records it: P0a
  judges no line the edit splits, neither its head nor its tail, as on the lane base, and judges
  every line kept whole, the caret's included. The seven `↩` soak inputs are pinned as the known
  hole (Known limits, Open question 19). The oracle's `caret_item` no longer counts the `\n` it
  appends to parse, so a blank line at the note's end is no item's, as D1 reads it. P0b's blind
  spot to a wrong candidate the judge refuses is recorded (Open question 20), and so are
  irregular quote prefixes (Open question 21).
- 2026-12-06: L3', `⌫` on the judge. Two of L3's Known limits commit now. `uninterruptible_below`
  with an empty item below commits through D8's exemption: the text reads as a setext heading over
  the bare marker until that item gets text. `lazy_under_deeper` takes rule 1's second candidate,
  which keeps the line blank. Condition 4 now starts past the lines of removed items
  (`bounds.rs`, `.chain(removed)`). That reaches `↩` too: D3's exit names its item in
  `Plan::removed` (`plans::removed`). The xdiff of shape A covered both changes together: 2 `↩` rows
  changed, both now commits P0a accepts.
- 2026-12-06: L3', P1 for `⌫`. The wording "each moved lazy line's prefix stripped" went, since two
  selections of moved lazy lines failed: one missed partly indented lazy lines, and one took
  children re-indented under a wider marker. P1 now compares each line past its lead, and asks a
  second round trip to be a fixed point.
- 2026-12-06: L3', the judge's rule and P0b for `⌫`. P0a reads a kept line's holders from its old
  containers, each removed item replaced by its previous sibling or dropped with its list; the
  owner approved that pick. Condition 3 reads a line's intended holder the same way, in its own
  terms: the old chain, each removed item read as its heir or dropped. So `⌫` commits on a first
  item whose text quote holds items, as `- |a\n  > - b\n  >   c`, which condition 3 refused. P0a's
  caret text takes the same reading, and a container holds a line only past the line's lead,
  since pulldown-cmark can end a list inside the next line's lead (`> * a\n> 10. |> - b`). Against
  `0c1b640e`, 76 xdiff rows go from a refusal to a commit P0a accepts, and no `↩`, `⇥` or `⇧⇥` row
  changes. P0b takes J2's shape for `⌫`, with four `Limit` variants from a census (Tests, P0b).
  The red team's older gap, a line that leaves an item in a nested quote, is pinned as a known
  hole (Open question 25).
- 2026-12-06: L3', the re-check's fixes. The soak of 1,000 runs of 2,000 cases per property found
  two refusal classes on `⌫`. An empty fallback item's line now marks one item transient, the
  empty item whose marker line is right below it (D5, D8), so the judge commits where that item
  turns into the underline. A first version marked every empty item below up to the holder's block
  end; condition 4 starts past each transient item, so a far empty item hid a join under the line,
  as in `z\n- |\na\n\n- `. Indented code that joins indented code
  past the item is a new cause, `Limit::IndentedCodeJoins`. `UnjudgedLine`, `OpenBlockAbove` and
  `TextAroundFallback` read narrower causes, each with a negative pin, and P0b for `⌫` runs P0a on
  its commits. The no-heir and parent-heir forms of Open question 25 are pinned.

## Deviations

- **From Zed, the source of truth.** Zed matches a line prefix with fixed strings and a regex
  (`input.rs:2678-2796`). Inkra reads the parse. So a code block never continues a list, a lazy
  number is no item, and `* [ ]` and `1. [ ]` continue as tasks. Zed continues every task as
  `- [ ] ` (`config.toml:27`); Inkra keeps the task's own marker.
- **From Zed, the indent.** Zed indents a list line by `tab_size`, 2 spaces
  (`editor.rs:5575-5605`). Inkra shifts a block to its previous sibling's content column, so
  `10. a` nests its next item by 4, and a child always lands where `CommonMark` reads it. Zed also
  indents a first item; Inkra does not, since the result would not nest.
- **From Zed, the empty nested item.** Zed outdents by one tab stop and keeps the marker, `1.` for a
  number (`input.rs:2739-2741`). Inkra outdents to the parent's level and takes the parent's marker
  kind, as CodeMirror does.
- **From Zed, `↩` at a text start.** Zed continues there and leaves an empty item above
  (`input.rs:2731`). Inkra writes a sibling above only where it parses, else a blank line (D2,
  rule 7).
- **From Zed, `⌫`, renumbering and the width shift.** Zed has none of them. Inkra follows
  CodeMirror's renumbering rule, and adds the width shift.
- **From CodeMirror, `⌫` after a marker.** CodeMirror replaces the marker with as many spaces as it
  is wide. Inkra writes spaces up to the previous sibling's content column (decision 3 of
  2026-11-27), so the text lands where that sibling's own lines sit, whatever the blanks after its
  marker. On a first item both delete the marker.
- **From CodeMirror and Zed, the check.** CodeMirror computes its edits from its Lezer tree and never
  re-parses; where it has no model, as in fenced code, the command returns false and the default
  key runs. Zed's autoindent applies its edit, then reads the new syntax snapshot and corrects it
  (`vendor/zed-reference/crates/language/src/buffer.rs:2097-2160`). Inkra parses a copy of the
  result before it commits, and refuses when the parse disagrees (D10). It reads the new parse, as
  Zed does, but before the edit lands, so no wrong edit is ever applied. CodeMirror's way needs a
  tree whose readings the commands can trust; Inkra's predictions were that tree, and they missed.
- **From CodeMirror, `nonTightLists`.** Not followed: an empty second item leaves the list as any
  empty item does.
- **From Obsidian, the indent byte.** Obsidian indents with a tab by default (unsure). Inkra writes
  spaces, whose columns are exact in a quote and after a wide number.

## Known limits

With the judge (D10), a case that breaks the structure no longer commits. So most limits the
reviews accepted are now **refusals**: the key takes its refusal there, and a test pins it. P0b
accepts a refusal whose candidate P0a rejects; the entries that name refusals P0a cannot justify
keep a P0b predicate (Tests), and for `⇥` and `⇧⇥` those are the variants of `Limit`.

**Now refusals.**

- From L1: a blank line written right under an empty marker line, by rule 7's blank-line candidate
  or rule 2 at a text start, would end that item before the lines it held: `> - \n>   1. |a`. Rule
  7 tries an empty sibling above first, which may hold (`blank_under_empty_marker`).
- From L1's property skips: `↩` that splits a line before text that opens an item or a quote, or
  inside its code indent, opens a block the plan does not name, so it takes the plain `\n`
  (`splits_opener`). Before any other opener (`#`, `***`, `---`) the judge commits the block the
  writer typed: `- a|# h` gives `- a\n- |# h`. The judge does not check the tail a `↩` splits
  off: the tail is the block its text opens under the written prefix.
- From J1's review: a split inside a fence's run of backticks or tildes breaks the fence, and a
  rest that opens a fence takes the lines below into it: `- a\n  `|``\n  x\n  ````, `- a|```\n  x`
  (`splits_fence`).
- From L1: a sibling of `999999999.` would be numbered `1000000000.`, which `CommonMark` (9 digits
  at most) reads as text (D6).
- From L1's held-heading split: `"10. a\n\t# h\n\t9. a"` with `↩` at 8 (D2).
- From L2: an empty item above a blank line holds nothing past it, since the parse ends it there.
  So `⇧⇥` that would make it take the lines past the blank line in its parent, and D3's nested
  `↩` on it, refuse. `⇥` under it writes nothing by the owner's rule (D4). From J2, `⇥` on one
  moves the line past the blank line into the new parent, and refuses: `- b\n- |\n\n  c`. D3's
  `↩` on a top-level one ends it, so the line past the blank line goes into the item above:
  `- a\n- a\n- |\n\n  ```\n  x\n  ````. P0a rejects each of these candidates, so the entry has no
  predicate (`each_known_limit_without_a_predicate_refuses`). With nothing past the blank line,
  each key commits: `- a\n- |\n\n` with `⇥`, `- a\n  - |\n\n` with `⇧⇥`.
- From L2, unjudged until J2: `⇥` committed these, and the varied forms reach them. The judge
  now refuses each (`indent/refusals.rs`):
  - a marker narrowed from `10.` to `1.` moves the item's content column left, so a quote below
    joins the item: `1. a\n10. a\n   >    > - a` at 5. From J2's census, `⇧⇥` reaches the same
    cause through an adopted sibling it renumbers: in `1. p\n   - a|\n   123)     x\n       x`,
    `1)` takes the last `x` out of code into its text. P0a rejects it, and the generator never
    reached it, so it has no predicate;
  - spaces inserted before a tab widen it, so a nested quote becomes code: `- a\n- a\n \t>  \t>`
    at 4;
  - the shift moves lazy fence lines from four columns past the quote's content to two past the
    new parent's, so they open a fence that ends the inner item:
    ``> 1) a\n> 123) a\n>     ```\n>     x\n>     ```\n>      - a`` at 7;
  - `⇧⇥` at 31 in `  > - - a\n  > 2. a\n\t>    - > q\n>\t\t>  \t-` breaks a quote.
- From J2: `⇧⇥` on a nested fallback marker whose outer marker would open an item too, as
  `- a\n  2. - |`, refuses as `↩` does (D8).
- From J2's refusal census, each a cause no candidate of the key's meaning holds; P0b reads each
  as a `Limit` variant where P0a accepts a candidate it refuses (`oracle/limits.rs`; the refusals
  in `indent/refusals.rs`):
  - An empty item a move leaves right under a paragraph reads as its text (D8), so the line below
    goes on with that paragraph, or turns into text when it cannot interrupt one: `1. a\n2. |\nz`
    and `1. a\n2. |\n   9. b` with `⇥`, `1. a\n   - b|\n   1) \n      123) c` with `⇧⇥`
    (`Limit::EmptyUnderParagraph`). Where the item lands as a sibling in a child list, it opens:
    `- a\n  - b\n- |\nz` commits. So does an item with a box, and one whose lines below stay what
    they were: `1. [ ] b c\n99. [x] |\n    123) [ ] a\n99. a` and `9. b c\n99. |\n    >q\n    >r`
    with `⇥`.
  - A quote the outdented block ends with merges with a quote that opens right below it, once the
    siblings below become its children: `- a\n  - b|\n    > q\n  > r`. P0a rejects each such
    candidate, so the entry has no predicate (`each_known_limit_without_a_predicate_refuses`).
  - A block that runs to its item's end takes the lines a move lands below it: an HTML block right
    above them, a table right above a line that opens no item, or an open fence.
    `- a\n- <div>\n- |`, `- a\n- ```\n- |` and `- <div>\n- |\n  - c` with `⇥`;
    `- p\n  - a|\n    ~~~\n  b` with `⇧⇥` (`Limit::OpenBlockAbove`). An item ends a table, so `⇥`
    lands one below a table: `- a\n  | x |\n  | - |\n- |` commits.
  - A line right past the moved block keeps its column, which the block reaches once moved. Under
    `⇥` the new parent stays open past the block, so a line at its content column goes into it:
    `1) a\n123) |b\n\n    x`, where `x` turns from code into the parent's text. Under `⇧⇥` a line
    past its parent's content column lands in the block's last item or its indented code:
    `* p\n  1. |a\n     *     x\n    x`. P0a rejects each such candidate, so the entry has no
    predicate.
- From L3: the lines below a deleted empty marker line would continue the paragraph above lazily,
  as `- a\n- |\nz` does. Rule 1's second candidate keeps the line blank instead (D5).
- From L3: an empty sibling above a blank line neither gives nor takes held lines, so
  `- \n\n- |\n  c` would leave `c` a paragraph (`empty_sibling_above_blank`).
- From L3, gone on L3': D5's rule 3 leaves text that an empty item below cannot interrupt, as
  `- |b\n  - \n  - c`, which gives `|b\n- \n- c`. The parse reads `b` over the bare `- ` as a
  setext heading, as D8's first reading says, until the item gets text; the judge's one exemption
  accepts it, and so does P0a (`text_over_an_empty_item_commits_through_the_d8_exemption`). That
  holds for an empty child only. An empty next sibling still refuses: only the removed item's
  descendants are transient, so `- |b\n- ` and `> 9. |a\n> 1. ` take the plain key, and P0a accepts
  the candidates refused there (`Limit::EmptyUnderParagraph`). It is the most frequent `⌫` limit
  on the generators, 30 of 44 refusals of a candidate P0a accepts (Tests, P0b).
- From L3': `⌫` on a fallback line under text joins that text with the line right below, a
  paragraph line or a setext heading's text in its quotes that no item opens on:
  `- p\n  - |\n    c` and `>\t- a\n>\t  - |\n>\t    c` would give `- p\n    c`, and
  `z\n- |\n  a\n- ` would put `a` in `z`'s heading (`Limit::TextAroundFallback`). An empty item
  further down does not change that: `z\n- |\na\n\n- `, `- p\n  - |\n    c\n\n  - ` and
  `z\n- |\na\n\nb\n\nc\n\n- ` refuse too (D5).
- From L3', a commit: a transient item is read by its marker line alone. So an item whose first
  line is blank but that holds text below can vanish, and its text joins the paragraph above or
  leaves the item. The judge does not compare the lines inside a transient item's own block, and
  P0a accepts each of these commits (round 15 probe, against pulldown-cmark's reading):
  - `⌫` on a fallback line: `z\n- |\n* \n  a` gives `z|\n* \n  a`, one paragraph `z * a`, where
    `*` held `a`. `z\n- |\n- \n      x` gives `z|\n- \n      x`: the `- ` turns into `z`'s
    underline, and the code it held turns into top-level code `  x`.
  - `⌫` that removes an item: `- a\n- |\n  * \n    b` gives `- a|\n  * \n    b`, one paragraph
    `a * b`.
  - `⇥`, already on the lane's base `fa747d04`: `- a\n- |\n  c` gives `- a\n  - |\n    c`, where
    `a` turns into a heading and `c` into its item's text. `+ a\n+ |\n  c` and `1. a\n2. |\n   c`
    give one paragraph each, `a + c` and `a 1. c`. In the shapes run, `⇧⇥` commits no such
    change: `- p\n  - a\n  - |\n    c` keeps `c` in an item.

  D8 allows these as written: an item that begins with a blank line cannot interrupt a paragraph.
  Pinned by `known_hole_backspace_lets_an_item_holding_text_below_a_blank_marker_line_go` and
  `known_hole_tab_lets_an_item_holding_text_below_a_blank_marker_line_go`. Open question 27.
- From L3': a block the removed item ends would take the lines below once the item goes, where no
  previous sibling takes the block and ends where the item did: an open fence, as
  `- |~~~\n```\nx\n````, or an HTML block, as `- |a\n  <div>\n<div>` (`Limit::OpenBlockAbove`).
  Code or HTML stays code or HTML, so P0a accepts these candidates; condition 4 sees the blocks
  merge.
- From L3': indented code the removed item ends with joins indented code past its block, as
  `123) |    x\n    x` would give one block (`Limit::IndentedCodeJoins`). Condition 4 sees the
  second block go. The limit reads the old text alone, so it is not exact. On
  `> 123) |    x\n    y` the judge commits `> |    x\n    y`: the quoted code and the code past
  the quote stay two blocks, and the limit still names the input. On
  `123) |a\n     - b\n\n           x\n\n    y` at 5 the judge refuses, since `y` turns into `b`'s
  paragraph, and the limit names it for a join that does not happen. P0a rejects that candidate,
  so P0b's verdict holds either way.
- From L3': nothing above the removed item is judged, so a line that keeps its kind may join a
  block above it. Condition 4 starts past the removed item, and P0a compares no block identity.
  The judge commits each of these joins: indented code into indented code, `    x\n-     |x`
  gives `    x\n|    x`; code into an open fence above, `- ```\n  x\n-     |y` gives
  `- ```\n  x\n  |    y`, where `y` becomes a line of the fence; HTML into HTML,
  `- <div>\n- |<p>` gives `- <div>\n  |<p>`, one HTML block; an item's text into a paragraph,
  `p\n- |a` gives `p\n|a`. A change of kind refuses: `p\n- |=` would turn `p` into a heading, and
  `- ```\n- |a` would turn `a` into code. P0a rejects both candidates, each with "its leaf kind
  changed" (round 15 probe). Open question 26.
- From L3': on a line of blanks and `>`s alone, with a tab among them, the removal's shift reads
  the tab anew, so the line can change its quotes or its kind, as `> - |a\n>   >\t  >` would. P0a
  judges no such line, and none that turns into a fallback line, as `  >     - ` below
  `>123) |b c\n>      > r` does (`Limit::UnjudgedLine`). Only the lines the shift moves, and those
  up to the first non-blank line past the item's block that its moved lines can take in, count; a
  shift of no column reads none anew.
- From L3': P0a and condition 3 count gutter items alone, so a line that leaves an item inside a
  nested quote goes unseen. The judge can commit it whatever takes the removed item's lines: a
  sibling heir, a parent heir, or none. In `> \t1. \n \t> 2. |a\n>   \t> - c\n>\t\t> \t> q`, `q`
  leaves `c` as the tabs before its `>`s shift (`known_hole_backspace_takes_a_line_out_of_an_item_in_a_nested_quote`).
  With no heir, `- |a\n  > - b\n  >   > - c\n  >   >   - d\n  >   >\n  >   >\t  x` moves `x` from `c`
  to `d`; with a parent heir, `- p\n  - |a\n    > - b\n    >   > - c\n    >   >   - d\n    >   >\n    >   >\t  x`
  moves it from `d` to `c`
  (`known_hole_backspace_with_no_sibling_heir_takes_a_line_out_of_an_item_in_a_nested_quote`).
  The no-heir case came with the old-chain rule (`89017a85`), which refused it before; the parent
  heir committed it before L3'. Open question 25.
  The red team's `- a\n- |b\n  > - c\n  >\n  >   x` keeps `x` in `c`: `a` and `b` share a
  content column, so no line moves. Over every `⌫` commit P0a accepts at each line's text start,
  2,000 notes per generator and the 60,000 xdiff notes, that input is the one commit that keeps
  the line count and ends a non-gutter item on an earlier line.
- From L3, gone on L3': a held line D5's rule 1 moves under a deeper paragraph would continue it
  lazily. Rule 1's second candidate keeps the line blank, so `- a\n  - b\n- |\n  c` gives
  `- a\n  - b\n|\n  c` (`a_held_line_under_a_deeper_paragraph_takes_the_blank_line`).
- From L3, until L4: a removal that leaves the next sibling starting past `1` under text, as
  `1. |a\n2. b` (`starts_past_one`). L4 renumbers it, and the limit goes.
- From J1's review, on fallback lines (D8):
  - `↩` that leaves a fallback line right below no paragraph to continue opens it, which R2
    allows: `- a\n  b|\n  - ` gives `- a\n  b\n  |\n  - `, and `1. a|\n   1. \n   1. ` joins the
    items below to the list it opens. Where the opened item changes the lines below it, condition 3
    refuses: a lazy line that continued the paragraph leaves its holder, or a line past the marker's
    column goes into the item, as in `- a|\n  * \nz` and `- a|\n  - \n    x`
    (`fallback_opens_above_held`). A held line that continued it starts a paragraph of its own in
    the same holder, with its leaf kind and its containers kept, so `- a\n  b|\n  * \n  c` commits.
  - P0b does not measure prefixes the generator never writes, so their refusals are no measured
    dead keys: continuation text that looks like a marker, `1. a|\n   10. a`. It refuses; it never
    commits a wrong structure.
  - `↩` or `⇧⇥` on a fallback item whose paragraph goes on below its line ends that paragraph, so a
    line below can turn into code, leave its holder, or open as an item: `para\n* |\n    x`,
    `- a\n  * |\nlazy` with `↩`; `9. a\n   1) |\nz`, and `- a\n  * |\n  - \n    a`, where the
    `-` underlines the heading until `⇧⇥` makes it an item that holds `a`
    (`Limit::ParagraphBelowFallback`, for `⇧⇥`; P0a rejects every such `↩`). For `⇧⇥`, landing the lazy line on the new item's content
    column is an open question (Open questions); a lazy line that lacks its quotes, as
    `> - a\n>   * |\nz`, has no candidate: the key writes no `>`.
  - A split that leaves no text on its new line above a line that continued the paragraph at four
    columns or more past its holder's content column turns that line into indented code:
    `- a\n  b|\n      c` (`code_below`). The plain `\n` does the same.
  - A fallback item above a blank line is an empty item above one.
  - A task box before a heading's text is no box to the parse, so a split inside it leaves `[`
    alone: `- [| ] b c\n  - ` (`splits_unread_box`).
- From L3: an HTML block runs to a blank line, so text left as an HTML block takes the lines below:
  `- |<div>\n- b` would give `<div>\n- b`. `⌫` takes the plain key there (decision 2 of 2026-11-27).
- The tab before the last `>`: a copied quote part keeps the columns that tab leaves past it, and
  no copy of the line's bytes removes them. Where a kept line would then change, the judge
  refuses: `>>a\n>\t\t>    |   a` with `↩` takes the plain key, where base wrote `> \t>` and kept
  the paragraph. A caret in the blanks a continuation line has past its content indent refuses
  for the same reason: `>2. a\n  >  |     code`. `>>- a\n>\t\t>- b|` with `⇧⇥` writes nothing, as
  on base. Against base, 3,736 of 1,706,325 generated `↩` cases edit on base and refuse here.
- After a refusal the plain `\n` goes in, and it writes no container prefix, so the text after the
  caret can leave its quotes or its code: `>>     -|\t> a` gives `>>     -\n\t> a`, where `a` was
  code in two quotes and becomes a paragraph in one.
- So the refusal guards what a command claims, not the note. The 80 docs refuse `↩` 123 times at
  line ends and 123 times at text starts. At each position 120 are table rows inside an item and
  three are held lines (History, 2026-11-29, the simplification). At those line ends the plain
  `\n` and the refused candidate parse alike: the new line holds only blanks, a blank line either
  way. At a text start the plain `\n` can do more harm than the candidate: it leaves the indent
  above and puts the text at column 0. In `- a\n\n  | x |\n  | - |\n  | 1 |` with the caret before `| 1 |`, the
  candidate keeps the row in the item; the plain `\n` moves it out and ends the list. Whether the
  plain key stays the fallback at a text start is open (Open questions).

**Remaining.** The judge passes these, since the structure holds.

- **The known hole: a lazy `>`.** The judge commits an edit that turns a lazy `>` between text
  and quote marker. Conditions 2 and 3 count a line's quotes by range, and P0a's `containers` does
  too. A lazy line stays inside the range either way, so neither sees it.
  `> - a\n>   - > |q\n    > r` with `⇧⇥` gives `> - a\n> - > |q\n  > r`: the lazy text `> r`
  becomes quoted `r`, its `>` now the outer quote's marker. `↩` breaks the same way, on the lane base too:
  `2. > q\n   >    - > - x\n         - |> q` gives `2. > q\n   >    - > - x\n         -\n   |> q`.
  Both pinned (`known_hole_shift_tab_turns_a_lazy_gt_into_a_quote_marker`,
  `known_hole_enter_turns_a_lazy_gt_between_text_and_marker`). J2 commits fewer of these than the
  lane base, which breaks on every one J2 breaks on and 552 more (Open question 18).
- **The known hole: a tail out of quoted code.** In a quote no item holds, `↩` takes a `>` that
  the parse reads as code text for a quote marker. Its candidate takes the lead from the quote's
  end (`newline.rs:36-38`, the `in_code` branch, D11), so the split's tail leaves the code:
  `> 10. \nz\n>     > q\n>     >\n>     >| r` gives `…>     >\n> | r`, where ` r` turns from
  code into a paragraph. Condition 3 checks only a split line's head, and P0a judges neither the
  head nor the tail of a line the edit splits, so neither sees it. Seven such inputs are pinned
  (`known_hole_enter_takes_a_tail_out_of_quoted_code`). On the xdiff corpus at J2's fourth review
  head, the judge commits 5,188 rows that P0a at that head rejects: `↩` 4,438, and `⇥` 13 and
  `⇧⇥` 737 on irregular quote prefixes (spike S-Q; Open questions 19 and 21).

- `⇥` then `⇧⇥` does not give back an empty item that holds lines: in `- a\n- a\n- |\n  - a`,
  `⇥` leaves the item transient and its child under `a`, and `⇧⇥` then moves the fallback item
  alone. P2 skips the case (Open questions).

- The transient heading (D8): the judge's one exemption, accepted by decision 3 of 2026-11-19
  (Risks). `↩` can make one from a lazy line it moves under the new item: `- a|\nb\n  -` gives
  `- a\n- \n  b\n  -`, where `b` and the fallback line read as a heading until the item gets text.
  Base does the same; the input already reads as a heading. A lazy `-` that a split
  leaves under a paragraph is an underline too: `> a\n>\t\t>|- ` gives `> a\n>\t\t>\n> - `,
  where `a` and `>` read as a heading. Base refuses that one; 281 of 1,706,325 generated `↩`
  cases commit such a heading where base refused.
- One that breaks the structure: the judge reads indented and fenced code as one leaf kind, so a
  split in the blanks before indented code that leaves its rest under four columns opens a fence:
  `>     |  ```` gives `>\n>   ````. Where a line below would change kind, the judge refuses.
  Base commits it too. The written quote part reaches it on 211 of 1,706,325 generated `↩`
  cases where base refused, as `>>   |   ```\n* a`. Splitting `Code` into two kinds in the parse
  closes it (roadmap).
- Quoted indented code that no item holds loses its code indent under rule 2: the parse records a
  leaf text start only while a list is open (task boxes spec, D11), so `>     x|` gives
  `>     x\n> |`, a paragraph line after the code. P5 skips it (`unheld_quoted_code`). At the
  code's text start the split moves the text out of the code, and the judge refuses it (J1
  amendment 6).
- D2's rule 3 fires on an indented code block that opens on a marker line. Its new line is blank.
- The written prefix's width decides the kind of a split's tail where a tab follows the caret, or
  stands before a `>` of the copied quote part: a tab's stop is absolute. `>>  \t-|\tb` gives
  `>>  \t-\n>> |\tb`, where `b` turns from code into a paragraph. Base wrote `> > \tb` and kept it
  code, as `> > ` happens to be four columns wide. Against base, on the 1,706,325 generated `↩`
  cases, 979 tails differ in kind where both edit. In 620 the tail's kind changes here and not on
  base: 601 from code (523 into a paragraph, 75 into a fence, 3 into tight item text past the
  code), and 19 from tight item text (9 into a fence, 5 into a heading, 5 into a paragraph). The
  tail can also turn into a rule: ` > - -\n   > a\n>   x\n>>      1.|\t-\t- -` writes `\n>> `
  at the caret, and `\t-\t- -` turns from code into a thematic break. 89 of the 620 break quotes
  too; 7 more splits break them where the tail keeps its kind and a line below it changes, 6 of
  them under a fence. In the other 359, base changes the kind and the tail keeps it here:
  `>>  - \n>>  \t    co|de` gives `>>  - \n>>  \t    co\n>>        de`, where `de` stays code. A
  split inside indented code that keeps the code's indent waits (roadmap).
- An item inside an inner quote gets no item part, and the judge checks gutter holders only:
  `- a\n  > - b\n  >   - c\n  >  |   d` takes `d` out of `c`, while `d` stays in `b`, as on base.
- A tab right after a moved descendant's marker can count fewer columns once its block shifts:
  only the markers a command rewrites read their blanks anew (L2 amendment 6). Where that changes
  the structure, the judge refuses the edit; elsewhere the text only moves.
- `⌫` rule 2 can bring a box back: `- [x] |[ ] b` gives `- [ ] b`, where the literal `[ ] ` turns
  into a box. The judge does not compare boxes. The edit is the one rule 2 specifies.

## Deferred

| Item | Trigger |
|---|---|
| Reveal-rule changes for list markers (chantier B) | Chantier B is scheduled. |
| An empty marker under a paragraph shown as an item, not a heading or text (D8) | Chantier B. |
| The history stores and restores the selection with every edit, as Zed does, so `⌘Z` after a command puts the caret back (Open question 8) | Its own spec, decided by the owner on 2026-11-19 as later work. |
| `Delete` at a marker line's end joins the next item's text without its markup | The owner asks; it mirrors D5. |
| `⌫` at a quote line's text start removes its `>` | The owner asks. |
| `↩` keeps a code line's own indent past its leaf text start | Code editing gets auto-indent. |
| `⇥` and `⇧⇥` in the name field | A file name with a tab is reported. |
| Moving an item up or down with its children | The owner asks. |
| The judge parses the edited top-level blocks alone, not the whole copy | The parse becomes incremental. |
| `⇥` and `⇧⇥` drop a refused run from a selection and move the rest, as `⌘L` drops a line | P0b shows dead selections. |

## Risks

- **The transient heading.** Between `⇥` on an empty item and the first letter, the parent's text
  shows as a level-2 heading (`-`) or gains the marker as text (`*`, `+`, `1.`). Decision 3 accepts
  it.
- **Tabs in a quote.** Columns count from the line's start, as `Blanks::scan` counts them
  (`gutters.rs:229-263`). A tab right after a `>` splits its columns between the quote and the
  item, so D4 and D7 rewrite such a line's leading blanks as spaces before they cut.
- **A long batch.** `⇧⇥` on an item high in a long list adopts every sibling below it, so one key
  can rewrite many lines. Each is one hunk of one undo step.
- **An incomplete judge.** The four conditions are the one place that must be complete: a reading
  they do not compare commits unchecked. Blank lines and paragraph merges under one holder are left
  out by design (D10). P0a, against the independent oracle, is the guard.
- **A too strict judge** makes keys feel dead. P0b measures it on the generator without the block
  forms, with HTML blocks, fences, indented code and tables for `⇥` and `⇧⇥`, and fails on any
  refusal there whose candidate P0a accepts and no Known limit names.
- **A refused `⌫` deletes a grapheme**, so `- b` becomes `-b`: the defect this spec set out to
  remove (Why). Decision 2 of 2026-11-27 accepts it in the rare refused case.
- **An unsound window.** A window that ends too early lets a reading below it commit unchecked.
  The differential property against the whole-note judge is the guard (D10, the narrowing).

## Open questions

1. **An empty first child reads as a heading or text.** Decided by the owner on 2026-11-19: the
   parse stays `CommonMark`, and the commands read the marker through the fallback (D8). The display
   may change in chantier B.
2. **Renumber the siblings below?** Decided on 2026-11-19: CodeMirror's rule, while the old numbers
   ran in sequence (D6).
3. **`↩` at the end of an item that has children.** Decided on 2026-11-19: a new sibling right after
   the marker line's text, which takes the children, as in Obsidian (D2, rule 6).
4. **`⌫` on an empty item.** Decided on 2026-11-19, as recommended: it deletes the line and the
   `\n` before it (D5).
5. **`⇧⇥` on an item with siblings below.** Decided on 2026-11-19, as recommended: in place; the
   siblings below become its children, renumbered from `1` when ordered (D4).
6. **`⌫` at a bullet's or a number's text start.** Decided on 2026-11-19, as recommended: delete the
   marker and its blanks (D5).
7. **`⇥` on an item with no previous sibling.** Decided on 2026-11-19, as recommended: nothing (D4).
8. **The caret after `⌘Z` on a command of several hunks** (D9). It lands at the end of the hunk
   furthest down the note, as after `⌘L` today: after `⇥` on an item with held lines, on its last
   line; after a renumbering `↩`, on the last renumbered number. Decided by the owner on 2026-11-19:
   accept it (option a). A later, separate spec makes the history store and restore the selection
   with every edit, as Zed does (Deferred). The rejected option b did it here, which changes
   `inkra-text`'s history for every edit.
9. **A marker that changes width.** Decided by the owner on 2026-11-19: the same batch shifts the
   item's other lines by the width difference (D7).

10. **`↩` at a first item's text start where an empty sibling parses.** At a note's start, after a
    blank line or after a heading, `- |abc` gives `- \n- |abc`, an empty sibling above; before D10
    it gave a blank line. Decided by the owner on 2026-11-27, as recommended: the empty sibling
    above (D2, rule 7), as Zed does.
11. **A selection over several runs under `⇥` or `⇧⇥`.** Decided by the owner on 2026-11-27, as
    recommended: all-or-nothing, one candidate for the batch (D4). `⌘L`'s per-line drop is Deferred.
12. **`⌫` rule 3 on a first item.** Decision 3 of 2026-11-27 names the previous sibling's column,
    which a first item lacks. Decided by the owner on 2026-11-27, as recommended: the marker is
    deleted, as CodeMirror does (D5).
13. **`↩` on the one item of a list between two lists of one kind.** At the top level, D3 removes
    the item, and the two lists around it join, as `1. a\n- |\n1. a` gives `1. a\n\n1. a`. J1
    refused it (J1 amendment 6). Decided by the owner on 2026-11-28, as recommended: commit the
    join, with a plan that names it, as typing the blank line by hand gives it (D3). Since the
    simplification (History, 2026-11-29), the join commits with a plan that names no join: no
    hunk writes a number there, so R1 reads neither list (D3; D10, R1).
14. **A refused `↩` at a text start.** The plain `\n` sends the text to column 0, which can do more
    harm than the refused candidate (Known limits; design audit 2026-12-05, MD-LIST-4). Keep the
    plain key there, or a fallback that keeps the line's indentation? And tables inside items,
    which make 120 of the 123 refusals on the 80 docs? Open: the owner's.
15. **A lazy line below a fallback item under `⇧⇥`.** `9. a\n   1) |\nz` refuses, since an empty
    item holds no lazy line (Known limits). Landing each lazy line the new item takes on its
    content column gives `9. a\n10. |\n    z`, which holds. `↩`'s exit shares that plan (D3), so
    the rule would also turn `↩`'s refusal on `- a\n  * |\nlazy` into `- a\n- |\n  lazy`. Land the
    line for both keys, for `⇧⇥` alone, or keep the refusal? Open: the owner's.
16. **`⇥` then `⇧⇥` on an empty item that holds lines.** In `- a\n- a\n- |\n  - a`, `⇥` makes the
    item transient, so its child goes to `a`; `⇧⇥` then moves the fallback item alone, and the
    child stays under `a`. P2 skips the case (Known limits). Accept it? Open: the owner's.
17. **`⇧⇥` adopting an empty sibling (J1 amendment 7).** J1 amendment 7 lets only `⇥` on an empty
    item mark it transient; J2 marks every empty item a `⇥` or `⇧⇥` batch moves, siblings `⇧⇥`
    adopts included (D10, condition 1). The builder made that change, not the owner. Two inputs:
    - `- p\n  - a|\n  - ` with `⇧⇥` gives `- p\n- a|\n  - `. This is the ordinary case the
      change is for. Inkra shows `a` as an item with an empty child below it. Another
      `CommonMark` tool reads the empty marker as a setext underline, so it shows `a` as a level-2
      heading inside the item, and no child. The next letter typed after the marker makes it a
      child in both. Under amendment 7 the judge refused it, and `⇧⇥` wrote nothing.
    - `- p\n  - a|\n  - \n    b` with `⇧⇥` gives `- p\n- a|\n  - \n    b`. Inkra, by D8, shows
      the empty item as `a`'s child holding `b`. Another `CommonMark` tool shows `a` as a level-2
      heading and `b` as a paragraph of `a`'s item, with no empty item, until text follows the
      marker. Under amendment 7 the judge refused it too.
    Keep J2's marking for both, keep it for the first only, or restore amendment 7? Open: the
    owner's. The tests
    `shift_tab_adopts_an_empty_sibling_that_reads_as_a_heading_until_it_gets_text` and
    `shift_tab_adopts_an_empty_sibling_holding_a_line_that_commonmark_reads_as_a_headings_text`
    pin today's results.
18. **The known hole: a lazy `>`** (Known limits, Remaining). Condition 3 and P0a's `containers`
    would compare each kept line's parsed text start, mapped through the edit, instead of the
    quotes whose range holds the line. That changes `↩` too, whose base breaks the same way. Open:
    the next lane's.
19. **`↩` in quoted code** (Known limits, Remaining). Spike S-Q judged kept lines and split tails by
    their parsed text start, with a tail of code staying code. It closed the lazy `>` inputs, but
    left 1,187 of the 5,188 rows and refused 44,040 `↩` splits whose tail lies in quoted code. Most
    of those are breaks no P0a sees, since none checks a tail's kind. The cause is in the candidate:
    `newline.rs:36-38` takes the lead from the quote's end for quoted code no item holds. Open: the
    `↩` lane's, with the owner's word; P0a then judges a split line's head and tail.
20. **P0b's blind spot.** P0b accepts a refusal whose candidate P0a rejects, so it does not see a
    wrong candidate the judge refuses: a planted `shift_item` that leaves held lines behind under
    `⇥` passed P0b 20 of 20 times at J2's fourth review head, and failed 19 of 20 at J2's second review head.
    The guards today are the pinned refusals (`indent/refusals.rs`, one of which catches that
    plant) and the xdiff comparison per lane. No hand-written predicate comes back. A refusal that
    judged no candidate is not checked either (`Some(Nothing) | None => {}` in `commits`). `↩` at 5
    in `- > q\n  >\n  > r` builds no candidate, so P0b passes it and P1 rejects the case. Open.
    The refusal generators write no headings, `===`/`---` texts, `***`, link definitions, `> q`
    as item text or `<span>`; no multi-byte text, escapes or irregular quote prefixes; no tab or
    two blanks after a marker, nor a bare marker with no blank; no `+`, `0.` or zero-padded
    marker; no tab indents inside quotes; no nested quote that holds items; and no lazy lines but
    `z` and `y x`.
21. **Irregular quote prefixes** (for the owner). On a quote prefix with a tab, or uneven spaces
    before or between `>`s, a form P0b's generators do not write, the judge refuses sound edits: 310 rows
    over 12 notes in the fourth review's sample (`j2/rev4/accept-prev.tsv`). It also commits
    breaking ones: the 750 `⇥` and `⇧⇥` rows in Known limits, Remaining. Open: whether J2's successor
    lanes generate these forms, and which way the judge reads them.
22. **`⌫` on an empty item past blank lines** (for the owner). After `↩` wrote an item past blank
    lines, `⌫` on it leaves the caret at the end of the last blank line, not at the text `↩` was
    pressed after. The default is no travel across blank lines: a second `⌫` removes the blank
    line. Open: whether `⌫` should bring the caret back to that text.
23. **`⌫` renumbers a child list under text that is no paragraph** (for L4). The list right below
    the removed marker line restarts at `1` under any text the edit leaves: `- a\n- |# h\n  3. c`
    gives `- a\n  # h\n  1. c`, though `3.` could stay under the heading (D5). L4 owns the numbers
    and decides. The behaviour stays until then.
24. **`⌫` on a bare marker** (for the owner). On `para\n-|` and `- a\n-|`, the text start is the
    line's end, so the line goes with the `\n` before it (D5 rule 1, D8). A user who just typed `-`
    may expect one byte to go. Recommendation: keep D5 as written, the same as for `- |`. The plain
    key would leave `para\n|`, the blank line rule 1's second candidate leaves, and rule 1 tries
    its first candidate before it.
25. **A line that leaves an item inside a nested quote** (the red team's older gap). P0a and
    condition 3 count gutter items alone, so they do not see it, and `⌫` commits it where tabs
    shift columns, with a sibling heir, a parent heir or none (Known limits, both `known_hole_`
    pins in `backspace/tests.rs`). Counting every item that
    holds a kept line, gutter or not, would probably close it in both. Open: the next lane's,
    "judge reach": non-gutter holders in condition 3 and P0a, block identity above the removed
    item (Open question 26), and P0b's generators and mechanisms (Tests, P0b).
26. **Same-kind joins of code** (for the owner). `⌫` refuses the forward join, where the removed
    item's indented code would join indented code below, as `123) |    x\n    x`
    (`Limit::IndentedCodeJoins`). It commits the upward join, where its code joins indented code
    above, as `    x\n-     |x` gives `    x\n|    x` (Known limits). Recommendation: keep both
    until the next lane gives same-kind joins one rule.
27. **Transient means empty** (for the next lane). A transient item is read by its marker line, so
    an item that holds text below a blank marker line can vanish into the paragraph above (Known
    limits, both `known_hole_` pins). Proposed: `mark_empty` marks only an item that ends on its
    marker line. The change reaches `⇥`, `⇧⇥` and `⌫`'s item branch, not only the fallback line,
    so the next lane measures the base first: the soak and the xdiff rows of the four keys against
    `fa747d04`.
