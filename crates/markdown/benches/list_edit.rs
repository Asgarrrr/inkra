//! One `↩` or `⇥` through the judge: the copy, its parse and the check (list editing spec, D10,
//! Performance). Compare each figure with the parse of its note: `markdown_parse` at the same size
//! for `continue`, `refused` and `tab`, `one_list_parse` for `one_list`.

#[path = "parse/note.rs"]
mod note;

use std::hint::black_box;

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use inkra_markdown::{Markdown, continue_list, indent_items, parse};
use inkra_text::ByteOffset;
use note::build_note;

/// A note that is one list, every line an item's.
fn one_list(bytes: usize) -> String {
    let mut text = String::new();
    while text.len() < bytes {
        text.push_str("- an item with **bold** text\n");
    }
    text
}

/// `key` in `note`, about `bytes` long, from its cached parse.
fn bench_key<T>(
    c: &mut Criterion,
    (name, bytes): (&str, usize),
    note: &str,
    key: impl Fn(&str, &Markdown) -> T,
) {
    let markdown = parse(note);
    let mut group = c.benchmark_group(format!("list_edit/{name}"));
    group.throughput(Throughput::Bytes(note.len() as u64));
    group.bench_with_input(BenchmarkId::from_parameter(bytes), note, |b, note| {
        b.iter(|| key(black_box(note), &markdown));
    });
    group.finish();
}

/// `↩` at `caret`.
fn enter(caret: usize) -> impl Fn(&str, &Markdown) -> Option<inkra_markdown::ListEdit> {
    let caret = ByteOffset::new(caret);
    move |note, markdown| continue_list(note, markdown, caret)
}

/// The parse of `note` alone, the part of a key the check adds to.
fn bench_parse(c: &mut Criterion, (name, bytes): (&str, usize), note: &str) {
    let mut group = c.benchmark_group(format!("list_edit/{name}"));
    group.throughput(Throughput::Bytes(note.len() as u64));
    group.bench_with_input(BenchmarkId::from_parameter(bytes), note, |b, note| {
        b.iter(|| parse(black_box(note)));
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
        bench_key(c, ("continue", bytes), &note, enter(caret));
        // A task with a child, nested under the bullet above it.
        let caret = ByteOffset::new(middle_end(&note, "- [ ] a task"));
        bench_key(c, ("tab", bytes), &note, |note, markdown| {
            indent_items(note, markdown, caret..caret)
        });
        let note = one_list(bytes);
        bench_key(
            c,
            ("one_list", bytes),
            &note,
            enter(middle_end(&note, "- an item")),
        );
        bench_parse(c, ("one_list_parse", bytes), &note);
        // J1's held-heading regression: one candidate, judged and refused.
        let mut note = build_note(bytes);
        note.push_str("10. a\n\t# h\n\t9. a\n");
        let caret = note.len() - "\t9. a\n".len() - " h\n".len();
        bench_key(c, ("refused", bytes), &note, enter(caret));
    }
}

criterion_group!(benches, bench_list_edit);
criterion_main!(benches);
