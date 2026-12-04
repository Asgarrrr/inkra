#!/usr/bin/env bash
# The test-only files under crates/, as the code marks them: a `#[cfg(test)] mod name;`, every module below it,
# and each crate's tests/ directory (docs/tooling.md).
# usage: scripts/test-files.sh [root]   (default: this repo; prints paths relative to the root)
set -euo pipefail
cd "${1:-$(dirname "$0")/..}"

if ! command -v ast-grep >/dev/null 2>&1; then
  echo "ERROR: ast-grep is not installed — run: cargo install --locked ast-grep" >&2
  exit 1
fi

# A declaration inside an inline `mod { }` would resolve to another path; `inside: source_file` leaves it as source.
rule='id: test-module
language: Rust
rule:
  kind: mod_item
  inside:
    kind: source_file
  not:
    has:
      field: body
      kind: declaration_list
  has:
    field: name
    pattern: $NAME
  follows:
    stopBy:
      not:
        any:
          - kind: attribute_item
          - kind: line_comment
          - kind: block_comment
    kind: attribute_item
    regex: ^#\[cfg\(test\)\]$'

# Modules are resolved by the default layout, so a `#[path]` mod under src/ would be read at the wrong file.
path_rule='id: path-module
language: Rust
rule:
  kind: mod_item
  follows:
    stopBy:
      not:
        any:
          - kind: attribute_item
          - kind: line_comment
          - kind: block_comment
    kind: attribute_item
    regex: ^#\[path\b'

pathed=$(ast-grep scan --inline-rules "$path_rule" --json=stream crates |
  jq -r 'select(.file | test("^crates/[^/]+/src/")) | "\(.file):\(.range.start.line + 1)"')
if [ -n "$pathed" ]; then
  echo "ERROR: a #[path] mod under src/, which this script cannot resolve; use the default module layout:" >&2
  echo "$pathed" >&2
  exit 1
fi

declared=$(ast-grep scan --inline-rules "$rule" --json=stream crates |
  jq -r '"\(.file)\t\(.metaVariables.single.NAME.text)"')

{
  while IFS=$'\t' read -r file name; do
    [ -n "$file" ] || continue
    case "${file##*/}" in
      lib.rs | main.rs | mod.rs) dir=${file%/*} ;;
      *) dir=${file%.rs} ;;
    esac
    if [ -f "$dir/$name.rs" ]; then
      echo "$dir/$name.rs"
    elif [ -f "$dir/$name/mod.rs" ]; then
      echo "$dir/$name/mod.rs"
    else
      echo "ERROR: $file declares test module $name, found at neither $dir/$name.rs nor $dir/$name/mod.rs" >&2
      exit 1
    fi
    if [ -d "$dir/$name" ]; then
      find "$dir/$name" -name '*.rs' -type f
    fi
  done <<< "$declared"
  find crates -mindepth 2 -maxdepth 2 -type d -name tests -exec find {} -name '*.rs' -type f \;
} | sort -u
