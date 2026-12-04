use std::time::{Duration, Instant};

use inkra_text::{Buffer, ByteOffset, GROUP_INTERVAL, Splice, Utf16Offset, Version, diff};
use proptest::prelude::*;

#[derive(Debug, Clone)]
enum Op {
    Insert(usize, String),
    Delete(usize, usize),
    ReplaceInTransaction(usize, usize, String),
    InsertTwiceInTransaction(usize, usize, String, String),
    Undo,
    Redo,
}

#[derive(Debug, Clone)]
enum Utf16Op {
    Edit(usize, usize, &'static str),
    Undo,
    Redo,
    To(usize),
    From(usize),
}

fn text_strategy() -> impl Strategy<Value = String> {
    prop_oneof![
        "[a-zA-Z]{1,3}",
        Just("é".to_string()),
        Just("ñ".to_string()),
        Just("日".to_string()),
        Just("🎉".to_string()),
        Just("café".to_string()),
        Just("e\u{301}".to_string()),
        Just("👨\u{200d}👩\u{200d}👧".to_string()),
        // Newlines live here, not a line-index-only strategy: undo and UTF-16 conversion must survive them too.
        Just("\n".to_string()),
        Just("\n\n".to_string()),
        Just("a\nb".to_string()),
    ]
}

fn op_strategy() -> impl Strategy<Value = Op> {
    prop_oneof![
        3 => (any::<usize>(), text_strategy()).prop_map(|(at, text)| Op::Insert(at, text)),
        3 => (any::<usize>(), any::<usize>()).prop_map(|(a, b)| Op::Delete(a, b)),
        2 => (any::<usize>(), any::<usize>(), text_strategy())
            .prop_map(|(a, b, text)| Op::ReplaceInTransaction(a, b, text)),
        2 => (any::<usize>(), any::<usize>(), text_strategy(), text_strategy())
            .prop_map(|(a, b, first, second)| Op::InsertTwiceInTransaction(a, b, first, second)),
        1 => Just(Op::Undo),
        1 => Just(Op::Redo),
    ]
}

#[derive(Debug, Clone)]
enum GroupOp {
    Timed(u64, usize, String),
    Untimed(usize, String),
    Finalize,
    Undo,
    Redo,
    EmptyTimed(u64),
}

/// Delays straddle `GROUP_INTERVAL` so a timed edit both merges and starts a step.
fn group_op_strategy() -> impl Strategy<Value = GroupOp> {
    prop_oneof![
        4 => (0u64..600, any::<usize>(), text_strategy())
            .prop_map(|(delay, at, text)| GroupOp::Timed(delay, at, text)),
        1 => (any::<usize>(), text_strategy()).prop_map(|(at, text)| GroupOp::Untimed(at, text)),
        1 => Just(GroupOp::Finalize),
        2 => Just(GroupOp::Undo),
        1 => Just(GroupOp::Redo),
        1 => (0u64..600).prop_map(GroupOp::EmptyTimed),
    ]
}

fn utf16_text() -> impl Strategy<Value = &'static str> {
    prop::sample::select(vec!["a", "é", "😀", "\n", "ab"])
}

fn utf16_op_strategy() -> impl Strategy<Value = Utf16Op> {
    prop_oneof![
        3 => (any::<usize>(), 0usize..4, utf16_text())
            .prop_map(|(at, len, text)| Utf16Op::Edit(at, len, text)),
        1 => Just(Utf16Op::Undo),
        1 => Just(Utf16Op::Redo),
        3 => any::<usize>().prop_map(Utf16Op::To),
        3 => any::<usize>().prop_map(Utf16Op::From),
    ]
}

/// The linear walk from byte 0 that `from_utf16` replaced.
fn from_utf16_from_start(text: &str, target: usize) -> usize {
    let mut utf16 = 0;
    for (byte, ch) in text.char_indices() {
        if utf16 >= target {
            return byte;
        }
        utf16 += ch.len_utf16();
    }
    text.len()
}

fn boundary(text: &str, index: usize) -> usize {
    let boundaries: Vec<usize> = text
        .char_indices()
        .map(|(byte, _)| byte)
        .chain(std::iter::once(text.len()))
        .collect();
    boundaries[index % boundaries.len()]
}

fn ordered_boundaries(text: &str, a: usize, b: usize) -> (usize, usize) {
    let (a, b) = (boundary(text, a), boundary(text, b));
    (a.min(b), a.max(b))
}

fn apply(buf: &mut Buffer, op: Op) {
    match op {
        Op::Insert(at, text) => {
            let at = boundary(buf.text(), at);
            buf.transact(|buf| buf.insert(ByteOffset::new(at), &text));
        }
        Op::Delete(start, end) => {
            let (start, end) = ordered_boundaries(buf.text(), start, end);
            buf.transact(|buf| buf.delete(ByteOffset::new(start)..ByteOffset::new(end)));
        }
        Op::ReplaceInTransaction(start, end, text) => {
            let (start, end) = ordered_boundaries(buf.text(), start, end);
            buf.transact(|buf| buf.replace(ByteOffset::new(start)..ByteOffset::new(end), &text));
        }
        Op::InsertTwiceInTransaction(first_at, second_at, first, second) => {
            let first_at = boundary(buf.text(), first_at);
            buf.transact(|buf| {
                buf.insert(ByteOffset::new(first_at), &first);
                let second_at = boundary(buf.text(), second_at);
                buf.insert(ByteOffset::new(second_at), &second);
            });
        }
        Op::Undo => {
            buf.undo();
        }
        Op::Redo => {
            buf.redo();
        }
    }
}

fn check_line_index(buf: &Buffer) -> Result<(), TestCaseError> {
    let count = buf.line_count();
    prop_assert_eq!(buf.lines().count(), count);

    let mut expected_start = ByteOffset::new(0);
    for line in 0..count {
        let range = buf.line_range(line);

        prop_assert_eq!(range.start, expected_start, "line {} starts late", line);
        prop_assert!(range.start <= range.end, "line {} is inverted", line);
        prop_assert!(
            !buf.slice(range.start..range.end).contains('\n'),
            "line {} holds a newline",
            line
        );
        prop_assert_eq!(buf.line_for_offset(range.start), line);
        prop_assert_eq!(buf.line_for_offset(range.end), line);
        prop_assert_eq!(buf.line_at(range.start), range.clone());
        prop_assert_eq!(buf.line_at(range.end), range.clone());
        if range.start < range.end {
            let inside = ByteOffset::new(usize::midpoint(range.start.get(), range.end.get()));
            prop_assert_eq!(buf.line_at(inside), range.clone());
        }

        expected_start = range.end + 1;
    }
    prop_assert_eq!(buf.line_range(count - 1).end, buf.len());

    let (offsets, texts): (Vec<_>, Vec<_>) = buf.lines().unzip();
    prop_assert_eq!(texts.join("\n"), buf.text());
    for (line, start) in offsets.into_iter().enumerate() {
        prop_assert_eq!(start, buf.line_range(line).start);
    }
    Ok(())
}

proptest! {
    #[test]
    fn buffer_matches_reference_model(ops in prop::collection::vec(op_strategy(), 0..30)) {
        let mut buf = Buffer::new("");
        let mut model = String::new();
        let mut model_undo: Vec<String> = Vec::new();
        let mut model_redo: Vec<String> = Vec::new();
        let mut observations: Vec<(Version, String)> = Vec::new();

        for op in ops {
            match op {
                Op::Insert(at, text) => {
                    let at = boundary(&model, at);
                    model_undo.push(model.clone());
                    model_redo.clear();
                    buf.transact(|buf| buf.insert(ByteOffset::new(at), &text));
                    model.insert_str(at, &text);
                }
                Op::Delete(start, end) => {
                    let (start, end) = ordered_boundaries(&model, start, end);
                    if start == end {
                        continue;
                    }
                    model_undo.push(model.clone());
                    model_redo.clear();
                    buf.transact(|buf| buf.delete(ByteOffset::new(start)..ByteOffset::new(end)));
                    model.replace_range(start..end, "");
                }
                Op::ReplaceInTransaction(start, end, text) => {
                    let (start, end) = ordered_boundaries(&model, start, end);
                    model_undo.push(model.clone());
                    model_redo.clear();
                    buf.transact(|buf| {
                        buf.delete(ByteOffset::new(start)..ByteOffset::new(end));
                        buf.insert(ByteOffset::new(start), &text);
                    });
                    model.replace_range(start..end, &text);
                }
                Op::InsertTwiceInTransaction(first_at, second_at, first, second) => {
                    let first_at = boundary(&model, first_at);
                    model_undo.push(model.clone());
                    model_redo.clear();

                    let mut expected = model.clone();
                    expected.insert_str(first_at, &first);
                    let second_at = boundary(&expected, second_at);
                    expected.insert_str(second_at, &second);

                    buf.transact(|buf| {
                        buf.insert(ByteOffset::new(first_at), &first);
                        buf.insert(ByteOffset::new(second_at), &second);
                    });
                    model = expected;
                }
                Op::Undo => {
                    let undone = buf.undo().is_some();
                    match model_undo.pop() {
                        Some(previous) => {
                            prop_assert!(undone, "model had undo history but Buffer::undo() returned None");
                            model_redo.push(std::mem::replace(&mut model, previous));
                        }
                        None => {
                            prop_assert!(!undone, "model had no undo history but Buffer::undo() returned Some");
                        }
                    }
                }
                Op::Redo => {
                    let redone = buf.redo().is_some();
                    match model_redo.pop() {
                        Some(next) => {
                            prop_assert!(redone, "model had redo history but Buffer::redo() returned None");
                            model_undo.push(std::mem::replace(&mut model, next));
                        }
                        None => {
                            prop_assert!(!redone, "model had no redo history but Buffer::redo() returned Some");
                        }
                    }
                }
            }

            prop_assert_eq!(buf.text(), model.as_str());
            observations.push((buf.version(), buf.text().to_owned()));
        }

        // Equal versions imply equal text; the converse doesn't hold — undo then retype reaches
        // the same text at a new version. The merge case is covered separately, below.
        for (i, (version_i, text_i)) in observations.iter().enumerate() {
            for (version_j, text_j) in observations.iter().skip(i + 1) {
                if version_i == version_j {
                    prop_assert_eq!(text_i, text_j);
                }
            }
        }
    }

    /// Delays straddle `GROUP_INTERVAL` so both the merging and non-merging branch of `close` run.
    #[test]
    fn version_moves_whenever_a_timed_edit_changes_the_text(
        edits in prop::collection::vec((any::<usize>(), text_strategy(), 0u64..600), 1..20)
    ) {
        let mut buf = Buffer::new("");
        let mut now = Instant::now();
        let mut seen = vec![buf.version()];

        for (at, text, delay) in edits {
            let at = boundary(buf.text(), at);
            now += Duration::from_millis(delay);

            // Every generated string is non-empty, so every insert moves the text and owes a new version.
            buf.transact_at(now, |buf| buf.insert(ByteOffset::new(at), &text));

            prop_assert!(
                !seen.contains(&buf.version()),
                "version {:?} repeats one of {:?}",
                buf.version(),
                seen
            );
            seen.push(buf.version());
        }
    }

    /// The rule restated: a timed edit merges only into the step the last history change was
    /// a timed edit to, within `GROUP_INTERVAL`; anything else that touches the history closes it.
    #[test]
    fn undo_steps_follow_the_grouping_rule(ops in prop::collection::vec(group_op_strategy(), 0..40)) {
        let mut buf = Buffer::new("");
        let mut model = String::new();
        let mut model_undo: Vec<String> = Vec::new();
        let mut model_redo: Vec<String> = Vec::new();
        let mut open_at: Option<Instant> = None;
        let mut now = Instant::now();

        for op in ops {
            match op {
                GroupOp::Timed(delay, at, text) => {
                    now += Duration::from_millis(delay);
                    let at = boundary(&model, at);
                    if open_at.is_none_or(|open_at| now.duration_since(open_at) >= GROUP_INTERVAL) {
                        model_undo.push(model.clone());
                    }
                    model_redo.clear();
                    open_at = Some(now);
                    buf.transact_at(now, |buf| buf.insert(ByteOffset::new(at), &text));
                    model.insert_str(at, &text);
                }
                GroupOp::Untimed(at, text) => {
                    let at = boundary(&model, at);
                    model_undo.push(model.clone());
                    model_redo.clear();
                    open_at = None;
                    buf.transact(|buf| buf.insert(ByteOffset::new(at), &text));
                    model.insert_str(at, &text);
                }
                GroupOp::Finalize => {
                    open_at = None;
                    buf.finalize_transaction();
                }
                GroupOp::Undo => {
                    prop_assert_eq!(buf.undo().is_some(), !model_undo.is_empty());
                    if let Some(previous) = model_undo.pop() {
                        model_redo.push(std::mem::replace(&mut model, previous));
                        open_at = None;
                    }
                }
                GroupOp::Redo => {
                    prop_assert_eq!(buf.redo().is_some(), !model_redo.is_empty());
                    if let Some(next) = model_redo.pop() {
                        model_undo.push(std::mem::replace(&mut model, next));
                        open_at = None;
                    }
                }
                GroupOp::EmptyTimed(delay) => {
                    now += Duration::from_millis(delay);
                    buf.transact_at(now, |_| {});
                }
            }
            prop_assert_eq!(buf.text(), model.as_str());
        }
    }

    #[test]
    fn utf16_offsets_round_trip_on_every_char_boundary(
        parts in prop::collection::vec(text_strategy(), 0..10)
    ) {
        let buf = Buffer::new(parts.concat());
        for (byte, _) in buf.text().char_indices().chain(std::iter::once((buf.text().len(), ' '))) {
            let offset = ByteOffset::new(byte);
            prop_assert_eq!(buf.from_utf16(buf.to_utf16(offset)), offset);
        }
        prop_assert_eq!(
            buf.to_utf16(buf.len()),
            Utf16Offset::new(buf.text().encode_utf16().count())
        );
    }

    #[test]
    fn utf16_conversions_match_a_fresh_count_through_edits_and_undo(
        parts in prop::collection::vec(utf16_text(), 0..8),
        ops in prop::collection::vec(utf16_op_strategy(), 0..24),
    ) {
        let mut buf = Buffer::new(parts.concat());
        for op in ops {
            match op {
                Utf16Op::Edit(at, len, text) => {
                    let count = buf.text().char_indices().count() + 1;
                    let start = at % count;
                    let (start, end) = ordered_boundaries(buf.text(), start, (start + len).min(count - 1));
                    buf.transact(|buf| buf.replace(ByteOffset::new(start)..ByteOffset::new(end), text));
                }
                Utf16Op::Undo => {
                    buf.undo();
                }
                Utf16Op::Redo => {
                    buf.redo();
                }
                Utf16Op::To(n) => {
                    let byte = boundary(buf.text(), n);
                    let expected = buf.text()[..byte].encode_utf16().count();
                    prop_assert_eq!(buf.to_utf16(ByteOffset::new(byte)), Utf16Offset::new(expected));
                }
                Utf16Op::From(n) => {
                    let target = n % (buf.text().encode_utf16().count() + 3);
                    let expected = from_utf16_from_start(buf.text(), target);
                    prop_assert_eq!(buf.from_utf16(Utf16Offset::new(target)), ByteOffset::new(expected));
                }
            }
        }
    }

    #[test]
    fn utf16_within_lands_inside_the_span_on_char_boundaries(
        parts in prop::collection::vec(utf16_text(), 0..8),
        (a, b) in (any::<usize>(), any::<usize>()),
        (from, to) in (any::<usize>(), any::<usize>()),
    ) {
        let buf = Buffer::new(parts.concat());
        let (start, end) = ordered_boundaries(buf.text(), a, b);
        let span = ByteOffset::new(start)..ByteOffset::new(end);
        let inside = &buf.text()[start..end];
        let len = inside.encode_utf16().count();
        let (from, to) = (from % (len + 4), to % (len + 4));
        let relative = from.min(to)..from.max(to);

        let result = buf.from_utf16_within(&span, &relative);

        prop_assert!(span.start <= result.start && result.start <= result.end && result.end <= span.end);
        prop_assert!(buf.text().is_char_boundary(result.start.get()));
        prop_assert!(buf.text().is_char_boundary(result.end.get()));
        let units: Vec<usize> = inside
            .char_indices()
            .map(|(byte, _)| inside[..byte].encode_utf16().count())
            .chain(std::iter::once(len))
            .collect();
        if units.contains(&relative.start) && units.contains(&relative.end) {
            let origin = buf.to_utf16(span.start);
            prop_assert_eq!(buf.to_utf16_range(&result), origin + relative.start..origin + relative.end);
        }
    }

    #[test]
    fn the_line_index_stays_consistent_across_edits(
        parts in prop::collection::vec(text_strategy(), 0..8),
        edits in prop::collection::vec((any::<usize>(), text_strategy()), 0..8),
    ) {
        let mut buf = Buffer::new(parts.concat());
        check_line_index(&buf)?;

        for (at, text) in edits {
            let at = boundary(buf.text(), at);
            buf.transact(|buf| buf.insert(ByteOffset::new(at), &text));
            check_line_index(&buf)?;
        }

        while buf.undo().is_some() {
            check_line_index(&buf)?;
        }
    }

    #[test]
    fn edits_since_replays_onto_the_new_text(
        parts in prop::collection::vec(text_strategy(), 0..8),
        ops in prop::collection::vec(op_strategy(), 0..20),
        rewrite in prop::collection::vec(text_strategy(), 0..8),
    ) {
        let mut buf = Buffer::new(parts.concat());
        let old = buf.text().to_owned();
        let mark = buf.edit_mark();
        for op in ops {
            apply(&mut buf, op);
        }
        prop_assert!(buf.apply_diff(&diff(buf.version(), buf.text(), &rewrite.concat())));

        let mut provenance: Vec<Option<usize>> = (0..old.len()).map(Some).collect();
        for splice in buf.edits_since(mark).unwrap() {
            let at = splice.at.get();
            provenance.splice(at..at + splice.removed_len, std::iter::repeat_n(None, splice.inserted_len));
        }
        prop_assert_eq!(provenance.len(), buf.text().len());
        for (new, old_index) in provenance.iter().enumerate() {
            if let Some(old_index) = old_index {
                prop_assert_eq!(buf.text().as_bytes()[new], old.as_bytes()[*old_index]);
            }
        }
    }

    #[test]
    fn composed_splices_replay_onto_the_new_text(
        parts in prop::collection::vec(text_strategy(), 0..8),
        ops in prop::collection::vec(op_strategy(), 0..20),
        rewrite in prop::collection::vec(text_strategy(), 0..8),
    ) {
        let mut buf = Buffer::new(parts.concat());
        let old = buf.text().to_owned();
        let mark = buf.edit_mark();
        for op in ops {
            apply(&mut buf, op);
        }
        prop_assert!(buf.apply_diff(&diff(buf.version(), buf.text(), &rewrite.concat())));
        let (old, new) = (old.as_bytes(), buf.text().as_bytes());

        match Splice::compose(buf.edits_since(mark).unwrap()) {
            None => prop_assert_eq!(new, old),
            Some(Splice { at, removed_len, inserted_len }) => {
                let at = at.get();
                prop_assert!(at + removed_len <= old.len());
                prop_assert!(at + inserted_len <= new.len());
                let replayed = [&old[..at], &new[at..at + inserted_len], &old[at + removed_len..]].concat();
                prop_assert_eq!(replayed.as_slice(), new);
            }
        }
    }

    #[test]
    fn grapheme_steps_walk_the_whole_buffer_and_stay_on_boundaries(
        parts in prop::collection::vec(text_strategy(), 0..10)
    ) {
        let buf = Buffer::new(parts.concat());

        let mut offset = ByteOffset::new(0);
        let mut steps = 0;
        while offset < buf.len() {
            let next = buf.next_grapheme(offset);
            prop_assert!(next > offset, "next_grapheme must advance");
            prop_assert!(buf.text().is_char_boundary(next.get()));
            prop_assert_eq!(buf.previous_grapheme(next), offset);
            offset = next;
            steps += 1;
            prop_assert!(steps <= buf.len().get(), "grapheme walk failed to terminate");
        }
        prop_assert_eq!(offset, buf.len());
    }
}
