//! One `↩` through the judge: the copy, its parse and the check (list editing spec, D10,
//! Performance). Compare each figure with `markdown_parse` at the same size.

use std::hint::black_box;

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use inkra_markdown::{continue_list, parse};
use inkra_text::ByteOffset;

/// The parse bench's note, so the two benches compare.
const SECTION: &str = "## A section heading\n\
\n\
Plain prose with **strong**, *emphasis*, ~~struck~~ and `code`, then a\n\
[link](https://example.com/path), a [[Wiki Page|wikilink]] and a [[Bare Link]].\n\
A second line of the same paragraph, long enough to wrap once at seventy columns.\n\
\n\
> A quote with *emphasis* that runs onto\n\
> a second line.\n\
\n\
- a bullet with **bold**\n\
- [ ] a task\n\
  - a nested bullet\n\
1. a numbered item\n\
\n\
```rust\n\
let x = 1;\n\
```\n\
\n";

fn build_note(bytes: usize) -> String {
    let mut text = String::from("---\ntitle: Bench\n---\n# Title\n\n");
    while text.len() < bytes {
        text.push_str(SECTION);
    }
    text
}

/// A note that is one list, every line an item's.
fn one_list(bytes: usize) -> String {
    let mut text = String::new();
    while text.len() < bytes {
        text.push_str("- an item with **bold** text\n");
    }
    text
}

/// `↩` at `caret` in `note`, about `bytes` long, from its cached parse.
fn bench_key(c: &mut Criterion, (name, bytes): (&str, usize), note: &str, caret: usize) {
    let markdown = parse(note);
    let caret = ByteOffset::new(caret);
    let mut group = c.benchmark_group(format!("list_edit/{name}"));
    group.throughput(Throughput::Bytes(note.len() as u64));
    group.bench_with_input(BenchmarkId::from_parameter(bytes), note, |b, note| {
        b.iter(|| continue_list(black_box(note), &markdown, caret));
    });
    group.finish();
}

/// The end of the middle line that starts with `line`.
fn middle_end(note: &str, line: &str) -> usize {
    let starts: Vec<usize> = note.match_indices(line).map(|(at, _)| at).collect();
    let start = starts[starts.len() / 2];
    start + note[start..].find('\n').unwrap_or(note.len() - start)
}

fn bench_list_edit(c: &mut Criterion) {
    for bytes in [5_000, 50_000, 500_000] {
        let note = build_note(bytes);
        let caret = middle_end(&note, "- a bullet with");
        bench_key(c, ("continue", bytes), &note, caret);
    }
    let note = one_list(500_000);
    bench_key(
        c,
        ("one_list", 500_000),
        &note,
        middle_end(&note, "- an item"),
    );
    // J1's held-heading regression: one candidate, judged and refused.
    let mut note = build_note(500_000);
    note.push_str("10. a\n\t# h\n\t9. a\n");
    let caret = note.len() - "\t9. a\n".len() - " h\n".len();
    bench_key(c, ("refused", 500_000), &note, caret);
}

criterion_group!(benches, bench_list_edit);
criterion_main!(benches);
