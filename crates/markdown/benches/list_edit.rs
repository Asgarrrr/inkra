//! One `↩`, `⇥`, `⇧⇥` or `⌫` through the judge: the copy, its parse and the check (list editing
//! spec, D10, Performance). Compare each figure with the parse of its note: `markdown_parse` at the
//! same size for `continue`, `refused`, `tab`, `shift_tab` and `backspace`, `one_list_parse` for
//! `one_list`.

#[path = "parse/note.rs"]
mod note;

use std::hint::black_box;

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use inkra_markdown::{
    ItemEdit, Markdown, continue_list, indent_items, outdent_items, parse, remove_markup,
};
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

/// A note that is one ordered list under `head`, its items at `indent`, numbered from 1.
fn ordered_list(bytes: usize, head: &str, indent: &str) -> String {
    let mut text = head.to_owned();
    let mut number = 1;
    while text.len() < bytes {
        text.push_str(indent);
        text.push_str(&number.to_string());
        text.push_str(". an item\n");
        number += 1;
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
        // A nested item: `⇧⇥` at its end, `⌫` at its text start, each a committed key.
        let mut note = build_note(bytes);
        note.push_str("- a\n  - b\n");
        let markdown = parse(&note);
        let end = note.len() - "\n".len();
        let caret = ByteOffset::new(end);
        let outdent = outdent_items(&note, &markdown, caret..caret);
        assert!(matches!(outdent, Some(ItemEdit::Edit(_))), "⇧⇥ commits");
        bench_key(c, ("shift_tab", bytes), &note, |note, markdown| {
            outdent_items(note, markdown, caret..caret)
        });
        let caret = ByteOffset::new(end - "b".len());
        assert!(
            remove_markup(&note, &markdown, caret).is_some(),
            "⌫ commits"
        );
        bench_key(c, ("backspace", bytes), &note, |note, markdown| {
            remove_markup(note, markdown, caret)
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
        bench_renumber(c, bytes);
    }
}

/// A key that renumbers a note-long ordered list: `⇥` on its second item, which closes the list up
/// below; `⇧⇥` on a child item, which adopts the list below it. Compare with `renumber/parse`.
fn bench_renumber(c: &mut Criterion, bytes: usize) {
    let note = ordered_list(bytes, "", "");
    let caret = ByteOffset::new(
        note.find('\n')
            .map_or(0, |line| line + "\n2. an item".len()),
    );
    let tab = indent_items(&note, &parse(&note), caret..caret);
    assert!(matches!(tab, Some(ItemEdit::Edit(_))), "⇥ commits");
    bench_key(c, ("renumber/tab", bytes), &note, |note, markdown| {
        indent_items(note, markdown, caret..caret)
    });
    bench_parse(c, ("renumber/parse", bytes), &note);
    let note = ordered_list(bytes, "- a\n", "  ");
    let caret = ByteOffset::new("- a\n  1. an item".len());
    let shift_tab = outdent_items(&note, &parse(&note), caret..caret);
    assert!(matches!(shift_tab, Some(ItemEdit::Edit(_))), "⇧⇥ commits");
    bench_key(c, ("renumber/shift_tab", bytes), &note, |note, markdown| {
        outdent_items(note, markdown, caret..caret)
    });
}

criterion_group!(benches, bench_list_edit);
criterion_main!(benches);
