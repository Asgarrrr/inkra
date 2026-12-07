#[path = "parse/note.rs"]
mod note;

use std::hint::black_box;

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use inkra_markdown::{cycle_tasks, parse};
use inkra_text::ByteOffset;
use note::build_note;

/// Bytes: the live-preview spec's X1 table, then a note open's parse up to 4 MB.
const SIZES: [usize; 6] = [5_000, 50_000, 500_000, 1_000_000, 2_000_000, 4_000_000];

fn bench_parse(c: &mut Criterion) {
    let mut group = c.benchmark_group("markdown_parse");
    for bytes in SIZES {
        let note = build_note(bytes);
        group.throughput(Throughput::Bytes(note.len() as u64));
        group.bench_with_input(BenchmarkId::from_parameter(bytes), &note, |b, note| {
            b.iter(|| parse(black_box(note)));
        });
    }
    group.finish();
}

/// `⌘A ⌘L`: the batch over every line, from the cached parse (task boxes spec, D6).
fn bench_cycle_all(c: &mut Criterion) {
    let mut group = c.benchmark_group("cycle_tasks_all");
    for bytes in [50_000, 500_000] {
        let note = build_note(bytes);
        let markdown = parse(&note);
        let all = ByteOffset::new(0)..ByteOffset::new(note.len());
        group.throughput(Throughput::Bytes(note.len() as u64));
        group.bench_with_input(BenchmarkId::from_parameter(bytes), &note, |b, note| {
            b.iter(|| cycle_tasks(black_box(note), &markdown, all.clone()));
        });
    }
    group.finish();
}

/// `⌘L` on the first task line: one flip, from the cached parse (task boxes spec, D6).
fn bench_cycle_flip(c: &mut Criterion) {
    let mut group = c.benchmark_group("cycle_tasks_flip");
    for bytes in [50_000, 500_000] {
        let note = build_note(bytes);
        let markdown = parse(&note);
        let task = note
            .find("- [ ] ")
            .unwrap_or_else(|| panic!("no task in the {bytes} B note"));
        let task = ByteOffset::new(task);
        group.throughput(Throughput::Bytes(note.len() as u64));
        group.bench_with_input(BenchmarkId::from_parameter(bytes), &note, |b, note| {
            b.iter(|| cycle_tasks(black_box(note), &markdown, task..task));
        });
    }
    group.finish();
}

criterion_group!(benches, bench_parse, bench_cycle_all, bench_cycle_flip);
criterion_main!(benches);
