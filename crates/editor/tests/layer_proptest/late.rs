//! A publish computed before edits, delivered after them or out of order.

use std::ops::Range;

use inkra_editor::Layer;
use inkra_text::{Buffer, ByteOffset};
use proptest::prelude::*;

use crate::support::{
    Edits, Publish, boundary, chunk_strategy, edit_all, edits_strategy, marks, marks_in, ordered,
    publish, span, styles, tags, text_strategy,
};

proptest! {
    #[test]
    fn a_late_publish_equals_an_early_publish_shifted_or_lands_nothing_once_reached(
        parts in prop::collection::vec(text_strategy(), 1..12),
        chunk in chunk_strategy(),
        edits in prop::collection::vec(edits_strategy(), 0..8),
    ) {
        let mut buffer = Buffer::new(parts.concat());
        let mut early = Layer::new(buffer.edit_mark());
        let mut late = Layer::new(buffer.edit_mark());
        let range = publish(&mut early, &buffer, &chunk)?;
        let computed = Publish::new(&buffer, range, &chunk);

        for edits in &edits {
            edit_all(&mut buffer, edits);
            prop_assert_eq!(early.catch_up(&buffer), Ok(()));
            prop_assert_eq!(late.catch_up(&buffer), Ok(()));
        }
        let published = computed.deliver(&mut late, &buffer);

        prop_assert!(published.is_ok(), "{:?}", published);
        // An edit that reached the chunk dropped its tag, and skips its late publish (code
        // highlighting spec, S2b deviation 1).
        let reached = tags(&early).iter().all(|(_, tag)| tag.is_none());
        let expected = if reached { Vec::new() } else { marks(&early, &buffer) };
        prop_assert_eq!(marks(&late, &buffer), expected);
    }

    /// Byte by byte, the newer publish wins inside its chunk and the older one fills the rest.
    #[test]
    fn an_older_publish_fills_only_around_a_newer_chunk(
        parts in prop::collection::vec(text_strategy(), 1..12),
        older in chunk_strategy(),
        newer in chunk_strategy(),
        edits in prop::collection::vec(edits_strategy(), 1..8),
    ) {
        let mut buffer = Buffer::new(parts.concat());
        let text = buffer.text();
        let p1 = Publish::new(&buffer, ordered(text, 0..text.len(), older.bounds), &older);
        for edits in &edits {
            edit_all(&mut buffer, edits);
        }
        prop_assume!(p1.at < buffer.edit_mark());
        let mut older_alone = Layer::new(buffer.edit_mark());
        prop_assert!(p1.clone().deliver(&mut older_alone, &buffer).is_ok());
        let mut layer = Layer::new(buffer.edit_mark());
        let range = publish(&mut layer, &buffer, &newer)?;
        let newer_alone = styles(&layer, &buffer);

        prop_assert!(p1.deliver(&mut layer, &buffer).is_ok());

        let expected: Vec<_> = styles(&older_alone, &buffer)
            .into_iter()
            .zip(newer_alone)
            .enumerate()
            .map(|(byte, (older, newer))| if range.contains(&byte) { newer } else { older })
            .collect();
        prop_assert_eq!(styles(&layer, &buffer), expected);
    }

    #[test]
    fn out_of_order_publishes_keep_the_newer_marks(
        parts in prop::collection::vec(text_strategy(), 1..12),
        older in chunk_strategy(),
        newer in chunk_strategy(),
        edits in prop::collection::vec(edits_strategy(), 1..8),
        newer_first in any::<bool>(),
    ) {
        let mut buffer = Buffer::new(parts.concat());
        let p1 = Publish::whole(&buffer, &older);
        for edits in &edits {
            edit_all(&mut buffer, edits);
        }
        prop_assume!(p1.at < buffer.edit_mark());
        let p2 = Publish::whole(&buffer, &newer);
        let mut alone = Layer::new(buffer.edit_mark());
        prop_assert!(p2.clone().deliver(&mut alone, &buffer).is_ok());

        let mut layer = Layer::new(p1.at);
        let order = if newer_first { [p2, p1] } else { [p1, p2] };
        for computed in order {
            let published = computed.deliver(&mut layer, &buffer);
            prop_assert!(published.is_ok(), "{:?}", published);
        }

        prop_assert_eq!(marks(&layer, &buffer), marks(&alone, &buffer));
    }
}

/// One more splice than the buffer's log keeps.
const PAST_THE_LOG: usize = 257;

/// What a publisher meets between two of its publishes, an overflow of the log included.
#[derive(Debug, Clone)]
enum Turn {
    Edit(Edits),
    /// `PAST_THE_LOG` one-byte inserts at one picked boundary, in one transaction.
    Overflow(usize),
    /// A chunk of the text at an edit mark picked among those seen, published now: its runs of
    /// `a` and of `b`, or with `removal`, its range emptied.
    Publish {
        seen: usize,
        bounds: (usize, usize),
        removal: bool,
    },
}

fn runs_text() -> impl Strategy<Value = String> {
    prop_oneof![
        "[ab]{1,3}",
        Just("x".to_string()),
        Just("é".to_string()),
        Just("日".to_string()),
    ]
}

fn turn_strategy() -> impl Strategy<Value = Turn> {
    let edits = prop::collection::vec(
        (any::<usize>(), 0usize..4, prop::option::of(runs_text()))
            .prop_map(|(at, len, text)| (at, len, text.unwrap_or_default())),
        1..4,
    );
    let publish = (
        any::<usize>(),
        (any::<usize>(), any::<usize>()),
        any::<bool>(),
    )
        .prop_map(|(seen, bounds, removal)| Turn::Publish {
            seen,
            bounds,
            removal,
        });
    prop_oneof![
        3 => edits.prop_map(Turn::Edit),
        1 => any::<usize>().prop_map(Turn::Overflow),
        4 => publish,
    ]
}

/// Each maximal run of `a` or of `b` inside `chunk` of `text`, styled by its byte.
fn runs(text: &str, chunk: Range<usize>) -> Vec<(Range<ByteOffset>, u8)> {
    let bytes = text.as_bytes();
    let mut runs = Vec::new();
    let mut start = chunk.start;
    while start < chunk.end {
        let byte = bytes[start];
        let end = (start..chunk.end)
            .find(|&at| bytes[at] != byte)
            .unwrap_or(chunk.end);
        if matches!(byte, b'a' | b'b') {
            runs.push((span(start..end), byte));
        }
        start = end;
    }
    runs
}

proptest! {
    /// A chunk's tag is the number of splices before its edit mark, so a larger tag is a newer
    /// chunk (D6, deviation 15).
    #[test]
    fn a_publish_at_any_mark_keeps_newer_chunks_and_marks_only_its_own_bytes(
        parts in prop::collection::vec(runs_text(), 1..12),
        turns in prop::collection::vec(turn_strategy(), 1..24),
    ) {
        let mut buffer = Buffer::new(parts.concat());
        let mut layer = Layer::new(buffer.edit_mark());
        // Each edit mark seen, with the splices before it and the text at it.
        let mut seen = vec![(buffer.edit_mark(), 0, buffer.text().to_owned())];
        for turn in turns {
            match turn {
                Turn::Edit(edits) => edit_all(&mut buffer, &edits),
                Turn::Overflow(pick) => {
                    let at = boundary(buffer.text(), 0..buffer.text().len(), pick);
                    buffer.transact(|buffer| {
                        for _ in 0..PAST_THE_LOG {
                            buffer.insert(ByteOffset::new(at), "a");
                        }
                    });
                }
                Turn::Publish { seen: pick, bounds, removal } => {
                    // The layer's own catch-up may lose it; the publish must not.
                    let _ = layer.catch_up(&buffer);
                    let (at, splices, text) = &seen[pick % seen.len()];
                    let newer: Vec<_> = layer
                        .chunks()
                        .filter(|(_, tag)| tag.is_some_and(|tag| tag > *splices))
                        .map(|(range, tag)| {
                            let marks = marks_in(&layer, range.start.get()..range.end.get());
                            (range, tag, marks)
                        })
                        .collect();
                    let chunk = ordered(text, 0..text.len(), bounds);
                    let published = if removal {
                        layer.publish(&buffer, vec![span(chunk)], Vec::new(), *at)
                    } else {
                        let chunks = vec![(span(chunk.clone()), *splices, runs(text, chunk))];
                        layer.publish(&buffer, Vec::new(), chunks, *at)
                    };
                    prop_assert!(published.is_ok(), "{:?}", published);
                    let tags = tags(&layer);
                    for (range, tag, marks) in newer {
                        prop_assert!(tags.contains(&(range.clone(), tag)), "{:?} went", range);
                        let now = marks_in(&layer, range.start.get()..range.end.get());
                        prop_assert_eq!(now, marks, "in {:?}", range);
                    }
                }
            }
            let &(last, splices, _) = seen.last().unwrap();
            if last != buffer.edit_mark() {
                let since = buffer.edits_since(last).map_or(PAST_THE_LOG, Iterator::count);
                seen.push((buffer.edit_mark(), splices + since as u64, buffer.text().to_owned()));
            }
            let _ = layer.catch_up(&buffer);
            let text = buffer.text().as_bytes();
            for (range, style) in marks(&layer, &buffer) {
                prop_assert!(text[range.clone()].iter().all(|&byte| byte == style), "{:?} marks other bytes", range);
            }
        }
    }
}
