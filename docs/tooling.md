# Tooling — why the scripts and manifests look the way they do

Rationale that used to sit in comments in `scripts/` and the manifests.
Rationale already in a spec is not repeated here: the `shot` feature is in the
off-screen shots spec, the `trash` crate in the create-rename-delete spec.

## `check.sh`

- **`cargo fmt`, without `--all`.** From the root, it formats every workspace
  member and nothing else. `--all` also formats path dependencies; gpui was one
  until it became a git dependency, and a new path dependency would be again.
- **The gpui isolation check.** It must catch gpui below `app` by any route.
  One `cargo tree --workspace --exclude inkra-app` covers every member but
  `app`, so a new crate is checked without an edit to the script:
  - `-e normal,build,dev`: a gpui dev-dependency defeats headless tests as much
    as a normal one.
  - `--target=all`: `cargo tree` otherwise omits dependencies gated on another
    platform.
  - `--all-features`: an optional gpui behind a feature resolves out of the
    tree otherwise.
  - The tree goes into a variable, so a `cargo tree` failure trips `set -e`
    instead of being masked by grep.
  - The match uses a here-string, not `echo … | grep -q`. `grep -q` exits on
    its first match and closes the pipe. `echo` then gets SIGPIPE (141), which
    `pipefail` reports over grep's success, and a real match passes silently.
  - On a match the script prints `cargo tree -i gpui`, the path that brings
    gpui in.

- **`typos`.** It spell-checks code, comments and docs, hidden directories included, and skips gitignored
  paths such as `vendor/`. Fix a real misspelling. Allow a deliberate word, such
  as a French test fixture, in `typos.toml` at the root, with the narrowest scope.

- **The colour and text size rule.** `.ast-grep/rules/no-theme-literal.yml` fails `rgb`, `rgba`,
  `hsla`, gpui's named colours, an `Hsla` or `Rgba` literal, `.text_sm()` and its siblings, and
  `.text_size(px(13.))` outside `theme/`, `shot/` and test files, whatever the arguments: a constant is
  a literal too. A struct update from a token (`Hsla { a: 0.4, ..accent }`) passes. A text size
  through a `Pixels` constant or a `font_size:` field passes too: review catches those. `scripts/shot-diff.sh` renders every scene and diffs two renders byte for byte.
- **The crate graph check.** The edges CLAUDE.md's Architecture allows are listed
  in the script as (crate, dependency, kind), a crate's dependency on itself excepted
  (the `test-support` pattern below). The kind is `normal`, `dev` or `build`, so an
  allowed dev edge, such as `inkra-highlight → inkra-editor`, never licenses a normal
  one. A crate that takes a dependency both ways, `MemFs` through a dev entry, lists
  both. The `jq` filter keeps dependencies with a
  `path`, so registry and git crates never match. A new crate with no
  workspace dependency passes; its first edge fails until it is listed.
- **The lint inheritance check.** Every member's manifest needs `[lints] workspace = true`; without it
  the crate escapes every workspace lint. `rustflags` in a tracked `.cargo/` config or the workflow fail too:
  `-A` there silences a lint for every crate, locally and in CI.
- **ast-grep.** The rules live in `.ast-grep/rules/`, one file each, and cite
  the CLAUDE.md rule they enforce. `ast-grep scan` fails `check.sh` on any match.
  Test code is exempt in two ways. Each rule's `ignores` skips `tests.rs`,
  `*_tests.rs`, `test_support.rs`, `tests/`, `benches/` and `examples/`. The shared utility in
  `.ast-grep/utils/cfg-test-item.yml` skips items under `#[test]`, `#[cfg(test)]` or
  `#[cfg(any(test, ...))]`.
  Macro arguments are unparsed tokens, so the fs and clock rules also match the innermost token
  tree's text. ast-grep reads syntax, not names or types: what needs them is clippy's, below.
  `check.sh` fails any `ast-grep-ignore` comment: a rule that is wrong for a
  site gets a narrower `ignores`, which review sees.
- **Clippy's `disallowed-methods`, for what needs a type.** Clippy resolves names, so an alias
  (`use std::time::Instant as Clock`) cannot hide a call, and `Path::is_dir` is told from
  `Kind::is_dir`. `crates/app/clippy.toml` bans disk access through `Path` and `image::open`
  in `app`; it replaces the root `clippy.toml` for that crate, so it repeats its settings. The
  clock check runs clippy a second time on library code below `app`, with
  `scripts/clippy/below-app/clippy.toml` as `CLIPPY_CONF_DIR`: `--lib --bins` leaves tests and
  benches out, so they may time themselves. A disk read through a crate neither config lists still passes.
  In `app`, `no-wall-clock-for-input` fails `Instant::now`, `SystemTime::now` and `.elapsed()` outside
  the files it lists, which bound or measure CPU work; input reads the executor clock. It is ast-grep's,
  not clippy's: an `#[expect]` at a listed site would go unfulfilled in the main clippy pass, and
  `app`'s tests read the wall clock. It sees macro arguments, but an alias of `Instant`, a new read in a
  listed file, an uncalled `Instant::now` and `<Instant>::now()` still pass.
  `file-wide-expect` fails a `#![expect]`, or a `#[expect]` on a `mod`, `impl` or `trait`, of a
  denied lint: either covers every later line. `no-print-below-app` bans `print!`, `eprint!` and their `ln` forms and `process::exit`
  outside `app` and build scripts; `app` prints on purpose (`timeline`, `vault_search`) and exits at launch.
  `no-eprint-in-app` bans `eprint!` and `eprintln!` in `app`: they panic on a closed stderr, so
  `app` writes each stderr line through `logger::stderr`.
  `shortcut-comment` fails the markers `TODO`, `XXX`, `todo:` and `fixme`, not words such as
  "workaround": banning honest words only teaches rewording.
- **The hook waits on cargo's lock.** When another cargo process holds it past the hook's
  30 s timeout, the edit gets no diagnostics; run `./scripts/check.sh`.
- **Test files.** `scripts/test-files.sh` lists them, for the line ceilings and the duplication
  ratchet alike. A test file is what the code compiles only under test: the file of a
  `#[cfg(test)] mod name;`, every file below that module, and a crate's `tests/` directory. For
  these two scripts a file name decides nothing: `feature/fakes.rs` is a test file, and a
  `*_tests.rs` declared without `#[cfg(test)]` is source. The ast-grep rules still skip test
  files by name, since `ignores` takes globs and cannot call the script. ast-grep finds the declarations, so a `#[cfg(test)]` in a
  comment or a string does not count. A `#[cfg(any(test, ...))]` module is source, since a
  feature builds it outside tests. A declaration the script cannot resolve to a file fails it.
  So does any `#[path]` mod under a crate's `src/`, since the script resolves modules by the default layout only.
- **The line ceilings.** `scripts/line-ceilings.tsv` lists every source file past 400
  lines with its length as a ceiling. Test files are
  exempt: adding a test must not force a split first. The hook still warns on them past 400. A listed file fails when
  it grows past its ceiling; an unlisted file fails past 400. The ceilings only
  go down, so a split is never undone by later growth. A file that shrinks fails
  too, until `scripts/line-ceilings.sh --lower` locks the gain in. `--lower`
  never raises a ceiling or adds a file. A hand edit that does shows in the diff, where review
  refuses it: a source file that must grow is split first. Growth from rustfmt
  (a multi-line `#[expect]`) counts like any other growth.
- **The duplication ratchet.** `scripts/duplication.sh` fails when a run of 6 source lines
  holding 3 statements appears more often than at the branch base (the merge base with
  `origin/main`): copied logic is extracted, not pasted. Blank lines, comments, `use` lines and
  lone braces do not count; test files and benches are exempt. The base's test files are read
  from the base's own `mod` lines. A duplicate already at the base
  passes, so the rule only stops new copies. Replayed on the 205 commits of the repo past
  10 000 lines, it fails 6, each a real copy. `scripts/verify` runs it before `check.sh`; CI's
  shallow checkout has no base, so CI does not.
- **The ~400-line warning stays in the hook.** The PostToolUse hook warns on the
  file just edited, when the split is cheap; the ceilings only stop growth.

## Toolchain

`rust-toolchain.toml` pins 1.100.0, the version `check.sh` is green on; it
matches Zed's pin at the gpui rev, which needs it. Bump by re-running `check.sh`.
`rust-version` in `Cargo.toml` names the same minor version; bump the two together.

CI pins `cargo-deny`, `ast-grep` and `typos` in `ci.yml`'s install step. `check.sh` reads
those pins and fails on another local version, with the install command. Bump a pin and
the local install together, after `check.sh` is green.

## Build profiles

`[profile.dev.package."*"] opt-level = 1` compiles every dependency, gpui included,
with optimizations; the workspace crates stay at `opt-level = 0`. The test profile
inherits it. Measured on 2026-12-06, each config on a fresh target dir, machine loaded:

| config | cold `cargo test --no-run` (s) | touch, rebuild (s) | `cargo test --workspace` run (s) |
|---|---|---|---|
| default | 42 | 4–5 | 88, 89 |
| dependencies `opt-level = 1` | 59 | 3–5 | 22, 29 |
| dependencies `opt-level = 2` | 71 | 3–5 | 21 |
| dependencies `debug = false` | 51 | 4–5 | 86 |

- The suite's time was in one test, `only_the_first_thousand_sources_are_read`: 54 s of
  the 88. It draws the backlinks panel's 1001 rows once per landed batch, and the
  profile shows unoptimized taffy and gpui layout. Optimizing the dependencies cuts
  that work, not the tests' logic: overflow checks and debug assertions are unchanged.
- The cold build pays ~17 s once per target dir; an edit cycle rebuilds no dependency.
  `opt-level = 2` adds 12 s more for no gain.
- Backtraces into gpui may lose inlined frames; our own frames are unoptimized.

Earlier, on 2026-11-10, neither candidate below made `check.sh` faster. Each config
got 3 timed runs, cache warm. "no-op" changes
nothing; "touch" touches `crates/text/src/lib.rs` first, an edit cycle.

| config | no-op (s) | touch (s) |
|---|---|---|
| default | 32.6–34.0 | 88.6–91.8 |
| `[profile.dev] debug = "line-tables-only"` | 29.4–32.5 | 101.9–104.4 |
| `[profile.dev.package.proptest] opt-level = 3` | 35.9–39.0* | 82.0–91.7 |

\* A third run, 72.5 s, spiked outside the test step and is left out.

- `line-tables-only` slows the edit cycle by ~12 s, ~9 of them in `cargo test`. The
  release steps, which no dev profile reaches, moved ~1 s, so it is not noise.
- proptest at `opt-level = 3` stays within the spread; the tests' time is probably in
  the code under test, which stays unoptimized.

## Vendored gpui

`crates/app/Cargo.toml` takes gpui and `gpui_platform` from Zed's repository,
pinned by `rev`, never by branch. Cargo fetches it, so a fresh clone builds
with no setup step. `scripts/vendor-gpui.sh` checks out the same rev, read from
`Cargo.lock`, into `vendor/zed-reference`: the source we read is the source we
compile. To bump: edit the three `rev`s, build, re-run the script, re-run
`check.sh`, and re-check every `file:line` citation in `docs/`.

The sparse checkout includes `tooling/` and `extensions/`. They are members of
Zed's workspace, and one missing member fails resolution for the whole build.

## `test-names.sh`

Moving tests between files changes their module path but not their leaf name.
`#[gpui::test]` keeps the outer identifier
(`vendor/zed-reference/crates/gpui_macros/src/test.rs`). A diff of two runs
therefore shows exactly the tests added or dropped. A forgotten `mod` line
drops a whole file's tests and still compiles green.

## Benchmarks

- `criterion` runs without its default `rayon` and `plotters`: no baseline is
  committed and no HTML report is opened. `cargo_bench_support` stays, because
  `cargo bench` refuses a `harness = false` binary without it.
- `inkra-app --features bench` is the exception. gpui's `bench-support` turns
  on criterion's `default` and `html_reports` through Zed's workspace entry.
  Cargo features only add, so we cannot turn them off. The rest of the
  workspace keeps the reduced set.
- Every crate with benches sets `bench = false` on its lib. Otherwise `cargo bench` runs
  the lib as a bench harness and passes it criterion flags like `--quick`,
  which it rejects.

## `deny.toml`

- **MPL-2.0** is file-level copyleft. It enters only through two gpui
  dependencies: `cbindgen` (build-time, via `gpui_apple`) and `option-ext`
  (via `dirs` and `zed-font-kit`).
- **`wildcards = "warn"`.** `allow-wildcard-paths` exempts path dependencies of
  private crates only. gpui's manifest is not `publish = false`, so its
  `workspace = true` dependencies would fail `deny` from a file we cannot edit.
- **Weekly run.** CI runs the gate every Monday on `main`, so an advisory
  published against `Cargo.lock` fails a run within a week. The fix is a bump,
  or an `ignore` entry with its reason.

## `inkra-vault`'s `test-support`

The feature keeps `MemFs` out of release binaries. `check.sh` runs
`cargo test --workspace` without `--all-features`, so the crate enables it on
itself through a self dev-dependency. `app` uses the same pattern for gpui.
The self dev-dependency is not redundant: in `cargo test --workspace` another
member could enable the feature, but `cargo test -p inkra-vault` alone needs it.

## Mutants on `inkra-vault`

The default run leaves the vault out: `examine_globs` filters its files, and its
suite uses a real disk and a watcher. Run it on its own:

```sh
cargo mutants -j 4 -p inkra-vault --test-package inkra-vault -f 'crates/vault/src/**/*.rs'
```

A plain `-p inkra-vault` lists no mutant. Without `--test-package`, the config's
six suites run instead and miss every mutant. Do not set `CARGO_TARGET_DIR`.

First full run, 2026-11-11, cargo-mutants 27.1.0 at `-j 2`: 528 mutants in 17 minutes.
The baseline took 7 s to build and 2 s to test. 413 were caught, 88 unviable,
8 timed out, and 19 missed. Six of the missed are equivalent or unobservable and
now sit in `exclude_re`; the other 13 were test gaps, since closed by tests. The eight
timeouts are infinite loops in `conflict_path`, `MemFs::read_dir` and the walk's queue.

Second full run, 2026-11-11, same settings: 521 mutants in 16 minutes. 425 were
caught, 88 unviable, 8 timed out, and none missed.

Third full run, 2026-11-11, `-j 4`: 555 mutants in 10 minutes. 447 were caught, 95
unviable, 13 timed out, and none missed. The count rose because the exclusive creates,
the fitted names, the load cap and the create gate landed after the second run. The
five new timeouts are infinite loops too: `preserve` and `replace` retrying forever, two
mutants each, and `State::exists` answering `true`, which leaves `conflict_path` no free
name. The `!=` mutants of the two retry guards read as caught in some runs and as timed
out in others; both count.

## Lints in tests

`clippy.toml` sets `allow-unwrap-in-tests` and `allow-expect-in-tests`. Clippy
applies them inside `#[test]` functions and `#[cfg(test)]` modules, so test
code carries no `#[allow]`. The deny on `unwrap_used` and `expect_used` stays
for every other line. Integration tests and benches are not `#[cfg(test)]`
modules: a helper there outside a `#[test]` needs a file-level
`#![expect(clippy::expect_used, reason = "...")]`. Elsewhere ast-grep fails a file-level expectation of
a denied lint, an empty `reason`, and `cfg(not(clippy))`.
