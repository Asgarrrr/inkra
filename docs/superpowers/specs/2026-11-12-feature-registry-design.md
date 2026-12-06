# Feature registry: one base for built-in and external features

Status: **implemented**, slices 0 to 2 merged 2026-11-13 as PR #41 (`6a932d54`).
Revision 4 closes O1 and O5 and aligns D3 and D6 with the code.
Revision 5: slice 3 moves vault search onto the registry.
Revision 6 splits the feature's context in two: `Activation` wires, `FeatureCx` reads and acts (D3).
Revision 1 was attacked by three reviews, revision 2 by a second red team (see
Review). Revision 3 applied their fixes and four owner verdicts: decorations
leave this spec, the host surface is built now, switches are per vault, and
built-ins reach the index through a floor-2 accessor. Read D1, D3, D4 and D9 first.

## Context

The owner wants features on a shared base. Four properties are required:

- add as many features as wanted;
- no effect on launch time;
- every feature can be switched on or off; a core item (D2) is not a feature;
- users can add their own, and those can have their own panes and change how
  the editor renders text.

Inkra has no such base today. Every feature is wired by hand:

| Seam | Today | Ref |
|---|---|---|
| Dock views | closed enum `View { Files, Backlinks }`; `View::ALL` iterated by the workspace invariant and the session restore | `crates/layout/src/lib.rs:14-45,215-231`, `shell/workspace.rs:114-117` |
| View bodies and headers | one `match` per view in the shell | `shell/dock_chrome.rs:135-180` |
| Key bindings | one `Vec<KeyBinding>`, bound once at launch | `crates/app/src/keymap.rs`, `bootstrap.rs:265` |
| Palette | lists the dispatch path's rendered `on_action` listeners; hide list is an array checked with `.contains` | `command_palette/commands.rs`, gpui `key_dispatch.rs:363-379` |
| Quick open | an `on_action` handler on the shell reading `panes.links`, `showing`, `recent` | `shell.rs:297-308`, `shell/render.rs:79` |
| Backlinks | built eagerly with the vault; called directly on activation; rebuilds on every index change, shown or not | `shell/panes.rs:38-47`, `shell/activation.rs:226`, `backlinks/mod.rs:66-90` |
| Settings | `.inkra/settings.json` owned by `settings.rs`; hot reload through `ConfigChanged` | `settings.rs:131`, `vault/events.rs:74`, `shell/settings.rs:64` |
| Registry | none; `lib.rs` is a flat module list | `crates/app/src/lib.rs` |

Two audits back this spec, both in `.superpowers/explorations/2026-11-12-extensions/`
(gitignored): `audit-impact.md` (what the design changes, file by file) and
`audit-neutral.md` (an independent opinion, written without our choices).

The four engine demos (`.superpowers/explorations/2026-11-12-engine/`) are engine
features. This spec does not build them. They feed the list of future hooks (D12).

## Decisions taken in the brainstorm

These are settled. A change goes back to the owner.

- **B1. One feature API**, used by Inkra's own features too. It covers what a
  feature declares (its manifest) and what it asks of the host (D4). Zed's
  built-ins do not use its extension API; this is a deliberate deviation.
  Owner verdicts 2026-11-13: the host surface is built now, not later; built-in
  features reach the index and the vault through floor-2 entity accessors, and the
  index's value API is designed in the WASM spec against a real guest (D4).
- **B2. Two deliveries of one Rust crate**: compiled into the binary, or compiled to
  WASM (`wasm32-wasip2`) behind a versioned WIT. Extensions are Rust only.
- **B3. No native dylibs.** Rust has no stable ABI; Bevy deprecated dynamic plugins
  in 0.14 and removed them in 0.15.
- **B4. Two tiers sharing one switch**, as Obsidian's core and community plugins:
  built-in features (on by default) and external features (off by default).
- **B5. Two floors.** Floor 1 serves both deliveries: data contributions and a
  declarative UI (a component tree the host renders with `app/src/ui/`, the Raycast
  model). Floor 2 is native only: direct gpui access.
- **B6. Every feature computation is measured against a budget** (D11).

## Decisions of this spec

### D1. Scope

In scope:

1. the registry: manifest, `FeatureCx`, triggers, handle (D3, D6);
2. the host surface a feature calls (D4) and the pane contract (D5);
3. per-vault switches and the settings module (D7);
4. commands and keys gated by the key context (D8);
5. the disable transaction (D9);
6. dock views by id (D10);
7. quick open and backlinks moved onto the registry; Files moved onto the pane
   contract; a fake feature in tests.

Out of scope, each for a later spec:

- **editor decorations.** Owner verdict 2026-11-13. The three reviews found the
  revision-1 seam unbuildable: `Version` is not ordered, markdown structure cannot
  be shifted through an edit, and it contradicted the highlighting spec. It becomes
  a revision of `2026-11-11-code-highlighting-design.md`: the `edit_mark` log, then
  additive style layers with highlighting and a test fake as the two implementers;
- the WASM tier: runtime, WIT, capabilities, the precompiled cache;
- the declarative UI host (floor 1's component set);
- the line and block fold layer, and Télescope on top of it;
- the user tier's language (Rust/WASM against Luau, O4).

Why these implementers: CLAUDE.md allows an abstraction only at a real seam. Quick
open (a command and a modal) and backlinks (a pane) are the registry's two real
features; the fake feature exercises the edges neither reaches (a conflicting key,
a pane holding an input field). Files and backlinks are the pane contract's two
implementers.

### D2. What has a switch

A feature has a switch when Inkra stays a complete note app without it and nothing
else depends on it. Otherwise it is core.

| Core, no switch | Built-in, switch, on by default |
|---|---|
| editor, live preview, code blocks | backlinks |
| vault, `Fs`, watcher | quick open (`⌘P`) |
| file tree | vault search (`⌘⇧F`) |
| tabs, splits, docks | code highlighting |
| index and link resolution | |
| following a link | |
| settings, themes, command palette | |

Each core item fails the test on the code. The file tree is the only surface for
new folder, rename and trash (`keymap.rs:74,77`). The palette is the only way to run a
command with no key (`SelectTheme`, `RebuildIndex`). Following a link resolves
through the index (`shell/activation.rs:278-301`). A core item uses a registry contract
where one exists (Files implements `Pane`) and has no manifest. The tree gets a
switch when its operations have a second surface; the palette when a second
surface lists every command.

Prior art agrees. Neovim's `gx` lived in netrw, so switching netrw off broke it;
0.10 moved `gx` into core. Zed always loads its project panel and switches only
its AI panel (`zed.rs:778-855`). Obsidian can switch its file explorer and palette
off because a menu and the Hotkeys page offer the same operations; Inkra has
neither.

### D3. A feature is a const manifest plus an activation function

```rust
// sketch, names not final
pub(crate) struct Manifest {
    id: FeatureId,                    // "backlinks"; also its key context identifier
    name: &'static str,
    default_on: bool,
    commands: &'static [CommandDecl], // action name, label, default keys, hidden
    panes: &'static [PaneDecl],       // ViewId, title, icon, default dock
    buttons: &'static [PaneButton],   // buttons added to other panes' headers (as built, on the command: D5)
    triggers: &'static [Trigger],     // PaneShown, CommandRun, AfterFirstFrame
    activate: fn(&mut FeatureCx) -> FeatureHandle,
}
```

`CommandDecl`, not `Command`: `command_palette::commands::Command` already exists.

`activate` is a function pointer in the manifest, so the registry stores
`&'static Manifest` values and needs no trait object.

A feature's state lives in its own `Entity`, created in `activate` and owned by the
handle. It never lives in the registry: a handler then needs the shell, its
context, the `Window` and the feature state at once, and the borrow checker
refuses that. `activate` registers one boxed handler per command on the handle:

```rust
// sketch, names not final
pub(crate) struct FeatureHandle {
    handlers: Vec<(TypeId, Box<dyn FnMut(&dyn Action, &mut FeatureCx)>)>,
    _owned: Vec<AnyEntity>, _subscriptions: Vec<Subscription>, _tasks: Vec<Task<()>>,
}
```

Superseded by the "As built" paragraph below: an action adapter (D8) takes the handle out of
the registry, calls the handler, and puts the handle back. The handler reaches its state through
the entity it captured. `FeatureCx` holds an `Option<&mut Window>`: an action brings a window, an
event subscription does not.

As built (`feature/mod.rs`, `feature/catalog.rs`, `feature/command.rs`, `feature/registry.rs`, `shell/features/`):
`activate` is `fn(&mut Activation)` and returns nothing. The manifest has no `name`, and `after_first_frame: bool` replaces
`triggers` (D6). A catalog is `Catalog::new(&[...])`, a `const fn` evaluated in a `static`, and
`FeatureId::new` is a `const fn` too. A broken rule fails the build: the id form `[a-z_]+`,
distinct ids, distinct pane ids, a pane id that is not a core pane's, a button's pane that is a
core or catalog pane (D5), distinct layer names, a layer that is its manifest's, and layers that
imply `after_first_frame`. `TypeId ==` is not
const, so `Registry::new` asserts in every build that no two commands or move actions share an
action type, and that a feature's namespace holds exactly its manifest's actions (D8). Every shell
test builds a registry, so each test catalog meets both asserts. A command is its
action type: `CommandDecl` stores `UnitAction::of::<A>()`, and `A` has no data. `CommandDecl` has
no `label`: the palette names a command by its action's name (`humanize`). A handler is
`Rc<dyn Fn(&mut FeatureCx)>`. The registry addresses a feature by `FeatureIx`, its position in
the catalog, and only the registry makes one. `Registry::begin` gives a `Begun` for a dormant
feature only, and `Registry::finish` takes it with the handle: it is the one writer of an active
slot. A `Begun` carries its manifest, so the shell activates a feature without a second registry
lookup. `Activation` fills its own handle and pane list, and the shell stores them once `activate`
returns, so the slot stays dormant while `activate` runs. An activation wires exactly what its
manifest declares, each item once: `on_command`, `register_pane` and `on_text_change` assert in
every build that the item is declared and not yet wired, and `Activation::wired`, where the
activation ends, asserts that no command, pane or layer is missing. A layer is in the rule because
its listener is the one way its marks follow an edit (decoration layer spec, D4). An ast-grep rule
bans `debug_assert!` under `feature/` and `shell/features/`. The handle
holds handlers, entities and subscriptions, and no tasks: a feature's tasks live in its own
entity, or in its layer listener, and end with it.
`FeatureCx` holds a `&mut Window`, not an `Option`, since every activation and handler runs
with a window.

The registry is owned by the shell's `VaultPanes`, one per shell with a vault: `⌘O` builds
a fresh shell by `replace_root` (`shell/open_vault.rs`), and a feature holds vault-specific
entities. The shell keeps the `Catalog`, so `⌘O` from the empty state builds the next shell's
registry from it. `AppShell::new` builds `VaultPanes` first, then installs the layers and restores
the layout from the registry it holds, so no second value says whether a registry exists. Zed's
features register per workspace through `observe_new::<Workspace>`; see "What Zed does" for where
we differ. The wiring lives in `shell/features/mod.rs`, and switching in
`shell/features/switch.rs`. Known limit: the registry is per vault, but decoration layers are
keyed by the `App` (decoration layer spec, deviation 18). With two live vault shells in one
`App`, the listener assert in `decorations/listen.rs` panics when the second shell activates a
feature whose layer the first shell's feature already listens to. `⌘O` does not reach it:
`replace_root` drops the old shell first. Trigger: several windows (open-a-vault spec, D2).

A feature gets two contexts, one per phase. `Activation` (`shell/features/activation.rs`) is
what `activate` receives: commands, owned entities, subscriptions to host events and pane
registration (D5), everything the handle tracks. `FeatureCx` (`shell/features/cx.rs`) is what
a command handler, a pick or an event receives: host calls (D4), `update` and owned modals. It
registers nothing, so a handler cannot grow the handle on each call; the compiler, not review,
enforces the split. `Activation` does not deref to `FeatureCx`: it repeats the reads and leaves
out the calls that act (D4). Neither hides gpui: `Activation::new` and `FeatureCx::update` hand
the feature its entity's `Context`, which derefs to `App`. Neither hands out the `AppShell` or the
handle. The ast-grep rule below is the real guard. Dropping the `FeatureHandle` drops every subscription and entity, and
with them the tasks those entities hold, since a dropped gpui `Task` is cancelled.

An ast-grep rule in `.ast-grep/rules/` checks every module of `app` but those it lists as not
features: `bootstrap`, `shot`, `settings` and `theme`. A new feature is checked by default. It also
skips test files, by name (`tests.rs`, `*_tests.rs`, `test_support.rs`, `tests/`). The rule
bans the registrations that outlive
every entity: `cx.on_action(`, `set_global(`, `bind_keys(`, `observe_global(`,
`observe_new(`, `observe_keystrokes(`. `App::on_action` returns no `Subscription`
(gpui `app.rs:2750-2763`), so a feature that called it could never be switched off.
The rule is syntactic: it matches a receiver named `cx`, so a renamed context slips
through, and the element builder `.on_action` on a `div` stays allowed. Review
covers the gap. Subscriptions taken in the feature entity's own `Context` die with
that entity and need no ban. A detached task must end when its entity is released,
as quick open's excerpt reads do (`quick_open/list.rs:170`, the loop breaks when
`picker.update` fails). `check.sh` already runs the rules.

The registry lives in `crates/app/src/feature/`. It moves to a gpui-free crate when
the WASM host needs to read manifests without gpui. Built-in features stay inside
`app`, so views stay `pub(crate)` and the no-gpui-below-app rule holds.

### D4. The host surface

A feature reaches the shell, the index and the vault only through `Activation` and `FeatureCx`.
The surface has two parts.

**Shell calls, floor 1.** They take and return plain values, so the WIT can mirror
them later:

| Call | Returns or does | Replaces |
|---|---|---|
| `shown()` | the note shown: a note, an image, or nothing | the `set_file` push from `activation.rs:226` |
| `NoteShown` event | the new value of `shown()`, once per change, never a repeat | |
| `recent()` | the recent-files order | `shell.recent` |
| `open(file, Open)` | opens a file in the place `Open` says | `shell.open(...)`; backlink rows' `FileActivated` |

A feature reads `shown()` when it activates, then subscribes to `NoteShown`, so a
feature activated late starts from the current state. Revision 1 relied on the
event alone, and a panel shown after the note opened stayed empty.

**Index and modal access, floor 2.** Owner verdict 2026-11-13:

| Call | Returns | Used by |
|---|---|---|
| `index()` | `Entity<IndexSync>` | quick open's `IndexDelegate` and `Runs`; backlinks' `backlinks`, `cached`, `reader`, `forget`, `stale` |
| `vault()` | `Entity<Vault>` | display names |
| `toggle_picker(delegate, on_pick)` | opens a modal owned by the feature (`Modal.owner`), or closes one of the same kind; closed on disable | `AppShell::toggle_picker(owner, …)` |

Quick open and backlinks lean on the whole index machinery: `Runs` and its
`Ledger` (the deferred re-run), excerpts streamed through `reader(cx)`
(`quick_open/list.rs:145`), and backlinks writing back to the index
(`backlinks/job.rs:114-121`). A value API in front of that would be a rewrite of a
tuned path for a tier not yet designed. The WASM spec designs the index's value
API against a real guest. Floor-2 features may also import the row helpers
`row_text`, `LitText` and `ui::ListItem`.

With no vault open, no feature activates and no adapter renders: the shell holds no registry
(see "As built" below).

Revision 2 listed `follow(spot)`. It is dropped: `Spot` and `LinkActivated` come
from the link-landing spec, which is not implemented. The call joins this table
when that spec lands.

As built (registry audit 2026-12-03): with no vault open, the shell holds no registry, so no
feature exists, activates or switches on. `index()` and `vault()` return entities: `FeatureCx`
exists only with a vault, and it holds clones of both. Quick open's most-recent order is the
shell's `recent`, read through `recent()`; the feature keeps no list of its own.

Deviation (slice 3): `open` takes the range to select, `open(file, at, Open)` with
`at: Option<Range<ByteOffset>>`. A vault-search hit lands selected; quick open and
backlinks pass `None`. The range is a plain value, so floor 1 can still mirror it.

`Activation` gives three reads, `shown()`, `index()` and `vault()`, and the calls that add to the
handle: `on_command`, `new`, `subscribe`, `on_note_shown`, `on_text_change` and `register_pane`
(D5). The calls that act, `open` and `toggle_picker`, are on `FeatureCx` only. So a call to
`activate` opens nothing, by type: a picker opens from a command's handler, once the activation is
stored. A closure that `new`'s `Context` defers is outside the type's reach: it runs later with the
`App`, which reaches every window and the shell, so after a defer "`activate` opens nothing" is a
convention.

`Activation` and `FeatureCx` are concrete structs with one implementation each. Tests drive it through a
real `AppShell` on `MemFs`, as every app test does, so it needs no trait.

### D5. The pane contract

```rust
// sketch, names not final
pub(crate) trait Pane: Render {
    fn header(&self, cx: &App) -> PaneHeader;
    fn focus(&self, _cx: &App) -> Option<FocusHandle> { None }
    fn hidden(&mut self, _cx: &mut Context<Self>) {}
}
pub(crate) struct PaneHeader {
    count: Option<usize>,
    buttons: Vec<HeaderButton>, // icon, tooltip, action to dispatch
}
// what the shell stores: the trait is not dyn-compatible, since `Render::render`
// returns `impl IntoElement`
pub(crate) struct PaneEntry {
    view: AnyView,
    header: Box<dyn Fn(&App) -> PaneHeader>,
    focus: Box<dyn Fn(&App) -> Option<FocusHandle>>,
    hidden: Box<dyn Fn(&mut App)>,
}
```

`Activation::register_pane::<T: Pane>(entity)` builds the `PaneEntry`, as Zed's
`PanelHandle` wraps a `Panel`. The shell renders every pane through it: body,
header, focus. The `match view` arms in `render_view_body` and `render_view_header`
(`dock_chrome.rs:135-180`) go away. Files implements `Pane` as a core pane;
backlinks as a feature pane. That makes two implementers, plus a fake pane with an
input field in tests. This follows Zed's `Panel` trait (`workspace/src/dock.rs:36`),
reduced to what a note app's docks use.

As built, `Activation::register_pane(&'static PaneDecl, entity)` takes the pane's declaration and
asserts in every build that the manifest declares it. The shell inserts the entry once
`activate` returns, then calls `hidden`, timed (D11), if the pane does not show.

Focus is optional: backlinks has no `FocusHandle` today, and this spec does not
give it one. `hidden` replaces Files' special case in `change_layout`
(`shell/workspace.rs:54-69`): when a pane stops being visible, the shell calls `hidden`,
then lands focus if the pane held it. Files cancels its name edit there.
The fake pane's test checks that its input loses keyboard focus when hidden. Pane
navigation's special case for Files (`shell/split.rs:113`) moves behind `focus`.

Header buttons dispatch actions; they no longer call shell methods through
`cx.listener` (`dock_chrome.rs:144-179`). `NewNote` and `NewFolder` are core
actions. `SearchVault` becomes a feature action, so vault search adds its button
to the Files header through its manifest, and core names no feature action.

As built, `PaneHeader` is an enum: `Title { count }` for a titled header, or
`Buttons(&'static [HeaderButton])` for a bar of buttons, as Files draws today. A
feature adds a header button to any pane through the command it runs:
`CommandDecl::with_buttons(&[PaneButton { pane, id, icon, tooltip }])`. The shell draws a
pane's own buttons, then those of every enabled feature's commands, in catalog order. Every
pane's header does so, core and feature alike, in `render_view_header`: a core header never names a
feature action, so a feature's button reaches Files only this way. `Catalog::new` refuses a
button whose pane is neither a core pane nor a pane of the catalog, since no header would draw
it. A button runs its own command by construction. Owner verdict 2026-12-05: a feature
declares a header button on its command, not on `Manifest`. Deviation: not
`window.is_action_available`. A core header that names a feature action is a
core-to-feature dependency, and the call reads the previous frame's dispatch tree,
so the button would lag a switch by one frame and the first frame would hit the
dispatch tree's empty-root `debug_assert`. Prior art: VS Code's `view/title` menu
contributions. `Pane` also has `shown`, the pair of `hidden`, which the shell calls
when a registered pane starts showing.

`PaneDecl` also carries the pane's move action, which `open_dock_menu` built by
`match view` before this spec. The move action activates nothing: it
moves the pane, and the pane activates when shown. A pane's debug selectors,
`dock-icon-<id>` and `panel-header-<id>`, which tests use, are formed from its `id`
inside their `debug_selector` closures, so no declaration can spell one apart from
its `id`, and a release build, where `debug_selector` is a no-op, forms neither. The
dock icon's element id is the `id` itself, a static name: a view sits in one tab.

Panes are singletons: a `ViewId` names both the pane type and its one instance. A
second instance of one pane is not on the roadmap.

### D6. Activation and the launch

The property: **a feature adds no main-thread time before the first frame, and does
no work while hidden.** `Timeline` gets one mark for the registry and one per
activation, so a regression shows in `scripts/bench-compare.sh`.

Revision 1 asserted "no feature entity before the first trigger". That target was
wrong. Both docks show by default (`crates/layout/src/lib.rs:94-104`), so backlinks
would activate on the first frame anyway. Its real cost is `rebuild()` on every
index change while hidden (`backlinks/mod.rs:73-74`).

Triggers:

- `PaneShown`: the pane becomes visible. A pane visible at launch activates from the task
  `AppShell::new` spawns (`start_launch`), as an `AfterFirstFrame` feature does (deviation
  below), so it runs after the first frame is drawn; for one frame the pane draws its empty
  state. Not `on_next_frame`: its
  callbacks run only inside the platform frame callback (gpui `window.rs:2008-2023`),
  and `TestWindow` never calls it unless a test simulates a frame request, so every
  `#[gpui::test]` would see an inert pane. The shot stage must drain that task before
  it captures, or the scenes with backlinks rows (`shot/scenes.rs:189,243-245,637`)
  change; slice 2 checks it.
- `CommandRun`: the first run of one of its commands (D8).
- `AfterFirstFrame`: VS Code's `onStartupFinished`, for features with no pane or
  command to wait for.

Deviation (slice 1a): `AfterFirstFrame` is `Manifest.after_first_frame: bool`, not a
`triggers` list, and it activates from a task spawned in `AppShell::new` with
`cx.spawn_in`, not from a `window.defer` queued by the first render. `open_window`
draws once before it returns, and a foreground task cannot run before that turn ends.
The property becomes: no activation inside `AppShell::new` or inside the first draw;
activation runs after `open_window`'s first draw, possibly before AppKit presents it
(`docs/startup-floor.md:63-65`: AppKit shows the window about 23 ms after the first draw). A
`window.defer` has the same limit, so this loses nothing. Truly after the present
needs `window.on_next_frame` and then a spawn, which costs a `simulate_next_frame` in
every window-opening test helper and in the shot stage's settle; that is an owner
question. Tests drain the task with `run_until_parked`; the shot stage drains it in
`settle`. A feature switched on after the launch activates in the turn its settings
reload lands. `Timeline` marks `registry` when the task runs and `activated` per
feature; the launch line prints once, so an activation after it is not in it.

The task runs the launch in one foreground turn: every visible pane's wake, then every due
activation, with no yield between them. `start_launch` runs that turn through `timeline::timed`,
so it counts in the launch line's `longest turn`, as the index's and the scan's turns do.
Known limit: a present cannot slip in between two activations, so the turn grows with the
features due at launch. The 2026-11-13 run measured it under 0.1 ms, before highlighting landed
(`docs/benchmarks.md`, "Feature registry and switches"). Of the 4 features today, 2 can be due
at launch: backlinks, when its pane shows, and highlighting. Trigger: the feature count grows;
then one due activation per foreground turn.

A feature that owns a pane stops work when the pane is hidden. Backlinks marks
itself stale on `NotesChanged` and on a build applying while hidden, and rebuilds once when shown.

Activation states, as built: off, dormant, or active (`Slot`, `feature/registry.rs`).
`activate` is infallible, so there is no failed state. With no vault open no feature
exists (D4), so none waits for one.

In the running app, a panic in `activate` aborts the process, in every build. No build profile
sets `panic`, so the panic unwinds, but every activation runs under one of gpui's `extern "C"`
entry points: the dispatcher's task trampoline, or an AppKit key, mouse or draw handler. None of
them catches the unwind, and an unwind out of an `extern "C"` function aborts with "panic in a
function that cannot unwind". The shell stores the handle and the panes only once `activate`
returns. The panic test pins this invariant, nothing is stored before `finish`: under its
`catch_unwind`, what the activation wired drops as the panic unwinds. It pins no recovery, since
the running app never reaches one.

### D7. The switch, per vault

Owner verdict 2026-11-13: switches are per vault.

`.inkra/settings.json` gets one key:

```json
{ "features": { "backlinks": false } }
```

A missing entry means the manifest's `default_on`.

A new `app/src/settings.rs` reads `settings.json` once per vault adoption and
hands the result to both the themes and the registry. The read moves out of the
theme store (`theme/store.rs:151-153`), which parses only `theme` and
`code_block_wrap` today; `features` joins them. `write_choice` already keeps keys
it does not know (`theme/store.rs:249-268`). The resolved settings are already
loaded before the shell is built, at launch (`bootstrap.rs:284-289`) and on `⌘O`
(`open_vault.rs:146`). The switches ride along, and reach the shell **before** it
restores views or arms triggers:

- at launch, as an argument of `AppShell::new`;
- on `⌘O`, as an argument of the new shell, not after it (`open_vault.rs:125-129`);
- on `ConfigChanged` (`shell.rs:175`), as a diff applied on the turn its async
  reload lands: off runs D9, on registers and re-arms.

A shell never builds a disabled feature, even for one frame.

As built (audit 2026-12-03): `settings.rs` owns the file: the read, the rule, the
write, the merge and the reload. `theme::store` no longer imports `settings`.

An entry that no manifest of the catalog declares, a typo or a core item such as
`files`, switches nothing and gets a notice:
`.inkra/settings.json: "features.backlink" names no feature`. `settings` does not
see the catalog, so the shell adds the notice to the read's notices
(`Loaded::tell_undeclared`) before `SettingsStore::adopt`. It then follows the
themes spec's rule for a setting's faults: told once, and told again after a fix
and a new typo. Owner verdict 2026-12-05.

As built 2026-12-06: a top-level key of `settings.json` that no setting declares gets a
notice by the same rule, `.inkra/settings.json: "code_wrap" names no setting`, and changes
nothing (themes spec, Errors). The verdict above covered `features` only: O7.

### D8. Commands and keys

Keys: `key_bindings()` lists every built-in feature's bindings once, at launch, in
the context `AppShell && <feature id>`. The shell root's key context adds one
identifier per enabled feature. Zed sets runtime identifiers the same way
(`workspace/src/workspace.rs:8354-8376`, `debugger_running`). A disabled feature's
keys stop matching in that shell, and the keymap is never rebuilt. Two windows on
two vaults then need no second keymap. Decoration layers do not follow: they are per
App (decoration layer spec, deviation 18). Revision 1's `clear_key_bindings` rebuild is
dropped. Binding before the settings load (`bootstrap.rs:265`) becomes harmless.

Verified in gpui: an `And` predicate tests both identifiers on the same context
(`keymap/context.rs:275-322`), `_` is legal in an identifier (`context.rs:498-499`),
and `bindings_for_action` respects the context (`key_dispatch.rs:401-433`), so the
palette's key hints follow the switch.

Dispatch and the palette: the palette lists the listeners rendered on the dispatch
path, not the bindings. `AppShell::render` (`shell/render.rs`) therefore renders one
`on_boxed_action` adapter per command of each **enabled** feature. The first run activates the
feature; the adapter then calls the handle's handler (D3). A disabled feature renders no adapter, so it
has no palette entry and no dispatch. Listeners are rebuilt every frame, so the
switch takes effect on the next frame. A palette already open dispatches a stale
entry into nothing.

Actions stay real gpui types, owned by their feature. `MoveBacklinksToOtherDock`
moves into the backlinks feature (`shell/docks.rs:9-17,69-76,100-101`). Each pane
keeps its own action type: a single action parameterized by `ViewId` would fail
gpui's `available_actions`, which builds actions by type with default data and
skips the rest. Core keeps its hide array; a feature command carries `hidden`.

As built, `CommandDecl` carries no `hidden`: it waits for a command that needs it. A
command's action is a unit action (`UnitAction::of`, checked at compile time), since
`on_boxed_action` hands its listener the registered default, never the dispatched value.
`CommandDecl` keeps its fields private behind `const fn` getters, so the keys bind the action
type the adapter listens to.

Owner verdict 2026-12-05: a command's identity is its gpui action type, not its name. The pinned
gpui fills its action registry at startup only, so a name adds no runtime extensibility ("What
Zed does"). The question reopens with the WASM tier.

A feature's actions are its own. A feature's namespace, `<feature id>::` (the first argument of
gpui's `actions!`), holds exactly its manifest's actions: each command's action and each feature
pane's move action lies in it, and no other action gpui registered does. `Registry::new` asserts
both directions in every build, against gpui's list of registered actions, and names the action
that breaks the rule. Owner verdict 2026-12-05 confirms this namespace rule.
Without the first direction, quick open's command could be
`sidebar::Rename`: the sidebar's listener runs first while the sidebar has focus, and the command
dies there. Without the second, a feature named `sidebar` could take the same action. A core pane
is not a feature, so its move action keeps its core namespace (`docks::MoveFilesToOtherDock`); no
manifest can take it, since `docks::` also holds `SplitView`, which carries data. The rule renamed
`docks::MoveBacklinksToOtherDock` to `backlinks::MoveBacklinksToOtherDock`. The palette drops
the namespace, so its label stays "Move backlinks to other dock"; no session or settings file
holds an action name. Core names no feature action: this is a convention, which
`no_feature_action_is_a_core_action` pins on the editor's dispatch path with every feature off.
One case passes the assert: a feature that declared every action of a core namespace would share
that core's listeners.

Tests: a cross-feature test that no two commands share a key in one context, with
the list checked before deduplication. `simulate_keystrokes` for `⌘P` with quick
open on, off, and on again. The existing `no_key_is_bound_both_shared_and_per_host`
(`keymap/tests.rs`) stays.

### D9. The disable transaction

Dropping the handle is not the whole of it. Three facts make that necessary:

- the modal holds a strong clone of the picker (`shell/modal.rs:62`);
- the layout, inactive tabs' parked slots and the closed stack keep the pane's
  `ViewId`;
- `tab_of` panics when a view is missing (`shell/workspace.rs:18-26`), and
  `reveal`, `is_visible` and `side_of` call it.

Switching a feature off runs, in order:

1. mark it disabled: its key context identifier and its action adapters are gone
   from the next frame (D8);
2. close its modal if open (`dismiss_modal` drops the strong clone and restores
   the saved focus, `shell/modal.rs:145-157`);
3. remove its panes in one `change_layout`, before anything else can call
   `tab_of`: choose the surviving active view in each group, drop a group left
   empty, close a centre `Shown::View` tab, land focus if a removed pane held it;
4. drop its `Place::View` entries from inactive tabs' `Parked::View` slots
   (`crates/tabs/src/parked.rs:18`) and from the closed stack
   (`crates/tabs/src/closed.rs:28-31,120-128`), through a predicate API added to
   `inkra-tabs`. The back and forward history never holds a view:
   `Stack::push` skips a place with no file (`crates/tabs/src/history.rs:59-60`);
5. drop the handle: subscriptions end, tasks are cancelled, entities are released;
6. save the session.

`tab_of` returns an `Option`, and so do its three callers. The workspace invariant
and the restore defaults iterate the enabled catalog, not `View::ALL`. Switching a
feature back on puts its panes in their manifest's default dock, last, inactive.

As built, step 3 calls `detach` on each of the feature's tabs, and step 4 needs no
`inkra-tabs` API. Four facts make this enough:

- `close_tab` is wrong here: it sends a view tab to its dock before `tabs.close`
  runs, so the pane would survive in its dock;
- `remember` skips a blank entry, so the closed stack never holds a view;
- an inactive `Parked::View` slot is the pane's own tab, which `detach` removes;
- `Tabs::take`, which `detach` calls, leaves the closed stack alone.

`Parked` lives at `crates/app/src/shell/parked.rs:14`, not
`crates/tabs/src/parked.rs:18` as step 4 says. Switching a feature back on appends
each pane last and inactive to its side's first dock group, or to one new dock
group. The dock stays shown or hidden as it was.

As built, step 2 closes only the modal the feature opened. `toggle_picker` takes the modal's
owner and builds the `Modal` with it, its dismissal and its pick in one call, so no caller sets
the owner afterwards. The palette and the theme picker have no owner.

As built, step 5 comes first, and its place is free. The modal holds its own clone of the picker,
and each pane entry holds its own clone of its pane, so steps 2 to 4 read nothing the handle held.
gpui releases an entity and delivers an event only when the update's effects flush, after every
step.

Tests, each a `#[gpui::test]` on `MemFs`:

- disable quick open with its picker open and a query outstanding: no modal, focus
  restored, the query's late result goes nowhere;
- disable backlinks while it is focused and the only tab of its group;
- close a tab showing backlinks, disable backlinks, then `⌘⇧T`: nothing reopens a
  disabled pane;
- restart with backlinks disabled: the session restores without it, no panic;
- re-enable: the pane returns to its default dock;
- after disable, `run_until_parked`, then the feature's `WeakEntity` no longer
  upgrades.

### D10. Dock views by id

`View { Files, Backlinks }` becomes `ViewId(&'static str)`. `inkra-layout` stays
gpui-free: it stores ids and never asks what a view draws. Layout functions that
iterated `View::ALL` or called `default_side` take the catalog as an argument.

The session needs no format change. It is already name-based (v3,
`StoredDock.views: Vec<Option<String>>`, `crates/layout/src/lib.rs:204-207`), and
restore already drops a name it does not know. A disabled feature's pane is
dropped the same way.

This is slice 0: about 151 sites in 31 files, 12 of them shell test files, no
behaviour change.

### D11. The budget

Native code cannot be preempted, so for built-ins the budget is measured, not
enforced. Benches are "before/after comparison, not a gate" (CLAUDE.md), so the
gates are deterministic count tests, in the style of `shape_count`.

**The rule.** The door (`shell/features/`) times every call it makes into a
feature, against one budget, and a call past it logs one line naming the feature
and the call. Timing is for diagnosis: it stops nothing.

**What is timed.** Seven kinds of call, one variant each of the closed enum
`Call` (`shell/features/mod.rs`):

| `Call` | The feature code it runs |
|---|---|
| `activate` | the manifest's `activate`, through `Activation` |
| `on_command` | a command's handler, wired by `Activation::on_command` |
| `subscribe` | a callback wired by `Activation::subscribe` |
| `on_note_shown` | a callback wired by `Activation::on_note_shown` |
| `on_pick` | a picker's pick, wired by `FeatureCx::toggle_picker` |
| `shown` | a feature pane's `Pane::shown` |
| `hidden` | a feature pane's `Pane::hidden` |

Each runs inside `AppShell::timed`, which measures the wall time from the call's
start to its return.

**What enforces it.** The door's two contexts are `FeatureCx` and `Activation`,
which holds a `FeatureCx`. The first five callbacks take one of them. The fields
of `FeatureCx` are private to `shell::features`, and `timed` is its one builder.
So a callback that takes a context cannot run untimed. A pane hook is
`PaneEntry::shown` or `PaneEntry::hidden`. It takes a `Door` instead: the token
that proves a call came through the door. Only `call_pane` makes one. `call_pane`
runs a feature's pane through `timed`; a core pane, Files, is no feature's call
and runs untimed. The module boundary is the guard. Inside `shell::features`, a
second `FeatureCx` literal or `Door(())` would compile. Nothing makes a new
`PaneEntry` method take a `Door`: its author must add one.

**The budget.** 2 ms, the one constant `BUDGET` (`feature/mod.rs`), checked by
`over_budget`. The decoration layer times its listener and open functions against
the same function. Both lines format `BUDGET` itself, and the budget tests build
the text they expect from it, so the line cannot state another budget.

**The line.** One `log::warn!` per call past the budget, formatted in `timed`
only:

```text
feature {id} {call} took {took:.1?}, over its {BUDGET:?} budget
```

`{id}` is the manifest's `FeatureId`, and `{call}` is the `Call`'s name from the
table. The app's logger writes it to stderr as, for example,
`WARN inkra_app::shell::features: feature backlinks shown took 3.1ms, over its 2ms budget`.

**What the budget does not cover, and why.**

- A pane's `render` and `header`. gpui's frame calls them, and no bench measures
  them: the layout bench shapes a note and renders no pane.
- A pane's `focus`. It is a read, as `header` is, and two of its callers
  (`active_group`, `pane_focus`) hold only `&self`, where no `FeatureCx` can be
  built. Owner verdict 2026-12-05: it stays untimed, since timing it needs a timer
  that builds no `FeatureCx`.
- A feature's own subscriptions and tasks. The feature takes them in its entity's
  `Context`, which the door does not see. Backlinks rebuilds from two of them
  (`backlinks/mod.rs:127-128`), and highlighting lands its lexes from a task.
  Owner verdict 2026-12-05 (O6): they stay outside the door. Construction cannot
  enforce the routing, and it would rewire the tuned `Runs` path (D4).
- A feature's `PickerDelegate` methods (`update_matches`, `apply_matches`,
  `confirm`, `render_row`, …). The `Picker` calls them in its own entity's
  `Context`, untimed, and the door makes none of those calls. Only the delegate's
  build is timed: `toggle_picker` runs it inside the call that opens the picker.
- A layer's listener and its open function. The decoration layer times them in
  `decorations/listen.rs` (`listen::timed`), and its line names the layer and its
  feature (decoration layer spec, D11).

**The gates.**

| Gate | Test |
|---|---|
| launch with every feature on: no feature activates before the first frame | `no_built_in_feature_activates_before_the_first_frame` on `BUILTIN`, `eager_feature_activates_after_the_first_draw` on a fake (`shell/tests/feature_launch.rs`) |
| hidden backlinks: zero rebuilds across `NotesChanged` and build applies; one rebuild when shown | `hidden_backlinks_rebuild_zero_times_then_once_on_show` (`shell/tests/backlinks_feature.rs`) |
| a feature without layers adds no work to the keystroke path (decoration layer spec, D4); a layer's listener hears each edit and is timed by the decoration layer | `a_feature_without_layers_tracks_no_buffer` (`shell/tests/decorations.rs`) pins the first half; the decoration layer spec's D11 gates the second |
| a call past the budget logs one line naming its call | `an_activation_and_a_command_past_the_budget_each_log_a_line_naming_it`, `a_subscription_a_pick_and_a_note_shown_past_the_budget_each_log_a_line_naming_it`, `a_pane_hidden_then_shown_past_the_budget_logs_a_line_naming_each` (`shell/tests/feature_budget.rs`) |
| a call under the budget logs nothing | `a_call_under_the_budget_logs_nothing` (same file) |
| the launch turn counts in `longest turn` (D6) | `the_launch_turn_counts_in_the_longest_turn` (`shell/tests/feature_launch.rs`) |

The budget tests read the line through a test logger. The logger keeps each line
on the thread that logged it. The tests fail with a message when another logger
was installed first. The `Timeline` marks of D6 show in `bench-compare.sh`.

The launch turn is timed whole, around the calls it makes (D6). Its time goes only to
`longest turn`, and each call inside it is still timed on its own against `BUDGET`, so no line
counts a call twice.

**Deviation from Zed.** Zed runs a WASM extension's call under wasmtime's epoch
interruption, with a deadline every 100 ms
(`vendor/zed-reference/crates/extension_host/src/wasm_host.rs:570-598`, `:685-687`).
At each deadline the call yields to the executor and resumes with a new deadline.
The deadline does not end the call, and Zed logs no slow call. We found no timer on its panels' calls
(`vendor/zed-reference/crates/workspace/src/dock.rs` reads no clock). We time
native built-ins because they cannot be preempted. Auto-disable after repeated
overruns, and preemption by epoch deadline, belong to the external tier.

### D12. Known future hooks

From the engine demos. Listed so D3 and D4 leave room; none is built here.

| Hook | Needed by | Blocked on |
|---|---|---|
| decoration layer (styles, conceals) | highlighting, then external features | the `edit_mark` log; the highlighting spec revision |
| fold-range producer (hide whole lines or blocks) | Télescope | the decoration layer, then the fold layer |
| line breaker | Knuth–Plass (typographie) | a seam at `editor/layout/shape.rs:56` |
| transaction observer | Genèse | the `edit_mark` log, exposed as an event |
| list-row hover preview | Feuilleter | a hover contribution on `ui::ListItem` |
| floor-2 inline element (a widget in place of a range) | formulas, diagrams, task boxes | the decoration layer plus a layout slot |

### D13. Constraints that keep the WASM tier possible

Owner verdict 2026-12-05: the WASM tier stays (B2).

- A manifest's floor-1 fields (the list below) are plain data with no gpui type. A
  contributed header button (`PaneButton`) is data too. A command, a pane's move
  action and `activate` hold gpui types, so they are floor 2 ("As built" below).
- Shell calls (D4) take and return values; events carry ids and values.
- A feature never holds a host borrow across a call.
- The WIT spec must replace every floor-2 item: everything outside the floor-1 list
  below. Among them are commands, pane move actions and `activate` ("As built" below),
  `index()`, `vault()`, `toggle_picker` and `Pane`. It replaces the index by a value
  API with revisions and cancellation, the picker and panes by declarative equivalents.

As built (plugin audit 2026-12-03), commands, pane move actions and `activate` are native, at
floor 2:

- a command is its gpui action type: `CommandDecl` holds a `UnitAction` (a `TypeId` and a
  function that boxes the action) and a function that builds its `KeyBinding`;
- a pane's move action, `PaneDecl.move_action`, is a `UnitAction` too;
- `activate` takes an `Activation`, whose `new`, `subscribe`, `on_text_change` and
  `register_pane` take or hand out gpui entities and contexts.

Floor 1 is this closed list:

- the manifest's plain fields: `id`, `default_on`, `after_first_frame`, a command's keys, a
  `PaneDecl`'s `id`, `title`, `icon` and `side`, a `PaneButton` (data
  that runs a floor-2 command), a `LayerDecl`'s `id`;
- the calls `shown()`, `recent()` and `open(file, at, Open)`;
- the value `on_note_shown` delivers, an `Option<EntryId>`;
- the value `on_text_change` delivers, a `TextChange` (`inkra_editor::TextChange`);
- `LayerDecl.open`, a pure `fn(&ParsedText, Instant) -> Vec<Chunk>`.

Everything else a feature reaches is floor 2: the other methods of `Activation` and
`FeatureCx`, and the free functions it calls, such as `decorations::publish`.

### D14. Not built

Native dylibs, an out-of-process host, webviews, a hook-everything event bus, a
stable API promise, a marketplace, multiple instances of one pane.

## What Zed does, and where we deviate

- Zed reads one `index.json` at startup and registers contributions from it as data
  (`vendor/zed-reference/crates/extension_host/src/extension_host.rs:416-453`).
  Built-in manifests here are `const`, so there is no file at all.
- Zed registers features per workspace (`observe_new::<Workspace>`), and a workspace
  exists with no worktree. We deviate: one registry per vault, held by the shell's
  `VaultPanes`, so a shell with no vault holds none and no feature can need a vault it lacks.
- Zed loads its panels from a task spawned while the workspace is set up
  (`vendor/zed-reference/crates/zed/src/zed.rs:778-818`). We follow it for
  `AfterFirstFrame` (D6), in place of a `window.defer` from the first render.
- Zed adds runtime identifiers to the workspace key context. We follow it for the
  switches (D8).
- Zed's docks render through the `Panel` trait. We follow it with a smaller `Pane`
  (D5): no zoom, no position menu, no multiple instances.
- Zed compiles every WASM extension at each launch, cache in RAM only
  (`wasm_host.rs:1003-1022`). The WASM spec will instantiate on first use from a
  disk cache.
- Zed's extensions have no disabled state: disable means uninstall
  (`extension_host.rs:198-204`). Its built-ins do switch off: `disable_ai` hides their
  namespaces from the palette (`CommandPaletteFilter::hide_namespace`, `agent_ui.rs:916-921`),
  and a panel reports itself off through `Panel::enabled`, which its dock reads
  (`workspace/src/dock.rs:134`); their action handlers stay registered. We deviate: our switch removes the feature's dispatch, its keys and
  its handle, through the disable transaction (D9).
- Zed's `ModalLayer::toggle_modal` (`workspace/src/modal_layer.rs:152`) knows no owner: it
  closes a modal of the same type, and nothing closes a modal when a feature goes off. We
  deviate: `toggle_picker` records the feature that opened the modal, so its switch-off closes
  it (D9).
- Zed panics, in debug builds only, when two panels share an activation priority
  (`vendor/zed-reference/crates/workspace/src/dock.rs:788-794`). We deviate: `Catalog::new`
  refuses a shared feature id, a shared pane id, or two layers of one feature with one name
  when the crate compiles, and `Registry::new`
  refuses a shared action type in every build (D3). Reason: the registry, the dock and gpui's
  dispatch each take the first match, so a clash would compile and fail silently.
- Zed's extension manifest lists each contribution as data, by a string name or a path, and an
  extension adds no action, key binding or panel (`vendor/zed-reference/crates/extension/src/extension_manifest.rs:88-126`).
  We deviate: a feature adds commands, keys and panes, and a command is its gpui action type
  (D8). Reason: the palette lists the action listeners rendered on the dispatch path, and gpui
  knows only the action types the binary links (`gpui/src/action.rs:282`). So a name would add
  no runtime extensibility.
- Zed reads settings in layers: its defaults, the user's file, then each worktree's
  `.zed/settings.json` (`vendor/zed-reference/crates/settings/src/settings_store.rs:154-169`),
  and a project's file can set `disable_ai` (`project/src/project.rs:1236-1252`). We deviate: a
  switch lives only in the vault's `.inkra/settings.json`, over the manifest's `default_on`; no
  app-wide file sets a default. Reason: the owner's verdict, switches are per vault (D7).
- Zed's built-ins do not use the extension API; only the sinks are shared
  (`crates/extension/src/extension_host_proxy.rs:26-35`). We dogfood (B1).
- Zed's extensions draw no UI. We plan a declarative UI (B5), in a later spec.

## Slices

Each slice is vertical: data, behaviour and test, and adds its own `Timeline` marks
and count tests.

0. **`ViewId`.** `View` becomes `ViewId(&'static str)`; layout takes the catalog;
   `tab_of` returns an `Option`. No behaviour change. `./scripts/test-names.sh`
   before and after: no test lost.
1a. **Registry and switches.** `feature/`, `Manifest`, `FeatureCx`,
   `FeatureHandle` with its handlers, the `settings.rs` module, per-vault switches
   threaded through `AppShell::new` and the `⌘O` build (every test harness call
   site), key context gating, rendered action adapters, the `CommandRun` and
   `AfterFirstFrame` triggers, the ast-grep rule, and one fake feature with a
   command and a conflicting key. Tests: the fake command on, off, on again by
   `simulate_keystrokes`; its palette entry gone when off; vault A then vault B with
   opposite switches, B never builds a disabled feature; the cross-feature key test.
1b. **Quick open on the registry.** Its state in its own entity, `QuickOpen` owned
   by the feature, `recent`, `open`, `index()`, `toggle_picker`, the disable
   transaction's modal steps. Tests: `⌘P` on, off, on again; disable with the picker
   open and a query outstanding.
2. **Pane contract and backlinks.** `Pane`, `PaneEntry`, `PaneHeader`, Files and
   backlinks through them, header buttons as actions, the `PaneShown` trigger (as built, run by
   the `start_launch` task for a pane visible at launch, then by `change_layout`: D6),
   `shown()` and `NoteShown` replacing `activation.rs:226`, `vault()`,
   no work while hidden, the disable transaction's pane steps and the `inkra-tabs`
   predicate API (as built, none: D9), a fake pane with an input field. Tests: D9's list; the hidden-dock
   case (hide the right dock, open a note, show the dock, the rows are right); zero
   rebuilds while hidden; the fake pane's input loses focus when hidden; the shots
   unchanged. As built, `inkra-tabs` does not change (D9).
3. **Vault search on the registry.** Its manifest, `⌘⇧F` gated by its switch, the
   picker owned by the feature through `toggle_picker`, a hit opened selected through
   `open(file, at, Open)`; the core action and binding go. Tests: `⌘⇧F` on, off, on
   again; disable with the picker open and a query outstanding. The shots unchanged;
   `./scripts/test-names.sh` before and after shows only the added tests. Vault
   search adds its Files header button through `Manifest.buttons` (as built,
   `CommandDecl::with_buttons`: D5); tests: the
   button follows the switch, every contributed button runs a command of its
   feature.

## Open questions

- **O4.** User tier: Rust compiled to WASM, or an embedded script runtime (Luau)
  for save-and-reload? The neutral audit found no trustworthy numbers; a short
  spike of each would settle it. Next spec.
- **O7.** Unknown top-level keys of `settings.json` notify, by the rule of D7's owner verdict
  (audit decision 10): confirm or revert. Built 2026-12-06.

O2 (highlighting as the second decoration producer) left with D9 of revision 1.
O3 (switch scope) is settled: per vault.
O1 (the core list) is settled in revision 4: as in D2, file tree included.
O6 (a feature's own subscriptions and tasks through the door) is settled 2026-12-05
by owner verdict: they stay outside it, untimed (D11).
The launch turn (plugin audit 2026-12-03, PLG-FWD-01) is settled by the owner on 2026-12-05: it
is timed now, and one due activation per turn waits for its trigger (D6).

O5 (floor 2) is settled in revision 4. Floor 2 is not a contract. Built-in
features live in `app`, `pub(crate)`, and use gpui through `FeatureCx` and their
own entities' `Context`. It follows gpui's pinned rev, and gpui is pre-1.0, so it
promises nothing (D14). A floor-2 call becomes public when a compiled-in feature
outside `app` needs it. That change cuts a feature crate and passes the catalog
from `main`. `Registry::new` already takes the catalog; outside tests and shots, only
`bootstrap.rs` and `keymap.rs` name `BUILTIN` today. The
WIT mirrors floor 1 only (D13).

## Review

Revision 1 was reviewed on 2026-11-12/13 by three reviewers working separately:
an opus red team against the code, the advisor (opus) on prior art and failure
modes, and Codex (gpt-6-astra). Reports:
`.superpowers/explorations/2026-11-12-extensions/review-codex.md`; the two opus
reports were returned in session. All three said "revise before implementation".

Where they agreed, and what this revision does:

| Finding | Revision 2 |
|---|---|
| The decoration seam is unbuildable (unordered `Version`, markdown structure, no merge contract, no layout revision, conflicts with the highlighting spec) | out of scope (D1); goes to a highlighting spec revision |
| The registry must be per shell; settings load in the wrong order | D3, D7 |
| Dropping the handle revokes nothing (modal, layout, history, `on_action`) | `Activation`, ast-grep rule (D3); disable transaction (D9) |
| The palette lists rendered handlers, not bindings; a parameterized action vanishes | rendered adapters, one action type per pane (D8) |
| Lazy activation saves nothing for backlinks; a late panel misses `NoteShown` | the D6 property; `shown()` snapshot plus event (D4) |
| The budget gates nothing | count tests as gates, timing as diagnosis (D11) |
| Features need a host surface and a pane contract | D4, D5 (owner verdict on B1) |
| Slicing found the hardest parts last | slice 0; quick open first with a fake feature |

Where they diverged:

- **Decorations.** The red team wanted them split out; the advisor wanted a complete
  contract before slice 3; Codex wanted them last, behind the mutation log. Split
  out, by owner verdict. The advisor's contract items (priority, bias, staleness
  rules, "no answer" distinct from "empty", per-line lazy merge, an open step) and
  Codex's (validation, revisions, out-of-order completion) are inputs to the
  decorations spec.
- **Keys.** The red team and Codex accepted the rebuild; the advisor proposed key
  context gating. Gating is adopted: no rebuild, per-shell switches; keys are
  multi-window ready, decoration layers are not.
- **Activation timing.** The red team: no work while hidden. The advisor and Codex:
  no main-thread time before the first frame, plus an after-first-frame trigger.
  Both are adopted (D6).

Wrong references in revision 1, corrected: the hide list is an array, not a
`match`; `ConfigChanged` is defined in `vault/events.rs:74` and subscribed in
`shell.rs:175`; the session needs no version bump.

### Round 2, on revision 2

An opus red team against the code, 2026-11-13. Codex was briefed too but hit its
usage limit before writing a report. Verdict: not buildable as written, two
blockers.

| Finding | Revision 3 |
|---|---|
| A command has no path to feature state (shell, context, `Window` and state borrowed at once) | state in its own entity, handlers on the handle, optional `Window` (D3) |
| `find_notes` by value cannot carry quick open; revision-1 Codex #13 renamed, not resolved | floor-2 `index()` and `vault()` accessors, owner verdict (B1, D4) |
| Backlinks writes back to the index (`forget`, `stale`, `cached`) | covered by `index()` (D4) |
| `follow(spot)` targets an unimplemented API | dropped until link landing lands (D4) |
| `Pane: Render + Focusable` is not dyn-compatible; backlinks is not focusable | `PaneEntry` erasure, optional focus (D5) |
| Files' special case in `change_layout` not generalized | `Pane::hidden`, focus landing (D5) |
| "Activate on the frame after the first" never fires under `TestWindow` or shots | `window.defer` from the first render (D6) |
| D9 step 4 targeted history, which never holds a view | parked slots and the closed stack, `⌘⇧T` test (D9) |
| Slice 1 underestimated; slice 0 is 31 files, not 23 | slice 1 split into 1a and 1b |
| Minors: ast-grep patterns, header buttons call shell methods, `PaneDecl` lacks the move action and selector, `tab_of` callers, no-vault mode, settings parse | D3, D5, D7, D9, D4 |

Verified correct by round 2: key context gating and the palette's key hints, the
adapters as the palette source, the settings order at launch and on `⌘O`, no
session format change, the modal close dropping its strong clone.

Wrong references in revision 2, corrected: `shell/tabs.rs:51,69,339` are `Place`,
`capture` and `display`, not history; slice 0's size; `follow(spot)`.
