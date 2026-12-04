//! The range a publish reports it recoloured, alone or in a batch.

use std::ops::Range;

use inkra_editor::Layer;
use inkra_text::{Buffer, ByteOffset};
use proptest::prelude::*;

use crate::support::{
    Publish, Step, chunk_strategy, differing, edit_all, edits_strategy, marks, marks_in, ordered,
    prepare, publish, span, step_strategy, styles, tags, text_strategy,
};

proptest! {
    /// A removal or a chunk, computed at the buffer's edit mark or before edits.
    #[test]
    fn a_publish_spans_every_byte_it_recoloured(
        parts in prop::collection::vec(text_strategy(), 1..12),
        steps in prop::collection::vec(step_strategy(), 0..12),
        chunk in chunk_strategy(),
        removal in any::<bool>(),
        edits in prop::collection::vec(edits_strategy(), 0..3),
    ) {
        let mut buffer = Buffer::new(parts.concat());
        let mut layer = Layer::new(buffer.edit_mark());
        prepare(&mut layer, &mut buffer, steps)?;
        let text = buffer.text();
        let computed = Publish::new(&buffer, ordered(text, 0..text.len(), chunk.bounds), &chunk);
        for edits in &edits {
            edit_all(&mut buffer, edits);
        }
        prop_assert_eq!(layer.catch_up(&buffer), Ok(()));
        let before = styles(&layer, &buffer);

        let published = computed.land(&mut layer, &buffer, removal);

        prop_assert!(published.is_ok(), "{:?}", published);
        let range = published.unwrap_or_default().map(|range| range.start.get()..range.end.get());
        let after = styles(&layer, &buffer);
        for (byte, (old, new)) in before.iter().zip(&after).enumerate() {
            let inside = range.as_ref().is_some_and(|range| range.contains(&byte));
            prop_assert!(old == new || inside, "byte {} outside {:?}", byte, range);
        }
    }

    /// Tight: the first and the last mark that differ in the chunk bound it, not the chunk.
    #[test]
    fn a_publish_spans_no_mark_it_left_alone(
        parts in prop::collection::vec(text_strategy(), 1..12),
        steps in prop::collection::vec(step_strategy(), 0..12),
        chunk in chunk_strategy(),
        removal in any::<bool>(),
    ) {
        let mut buffer = Buffer::new(parts.concat());
        let mut layer = Layer::new(buffer.edit_mark());
        prepare(&mut layer, &mut buffer, steps)?;
        prop_assert_eq!(layer.catch_up(&buffer), Ok(()));
        let text = buffer.text();
        let computed = Publish::new(&buffer, ordered(text, 0..text.len(), chunk.bounds), &chunk);
        let range = computed.chunk.clone();
        let before = marks_in(&layer, range.clone());

        let published = computed.land(&mut layer, &buffer, removal);

        let expected = differing(&before, &marks_in(&layer, range)).map(span);
        prop_assert_eq!(published, Ok(expected));
    }

    /// Removals first, then chunks, each list in its order, all computed at one edit mark.
    #[test]
    fn a_batch_equals_its_changes_one_at_a_time(
        parts in prop::collection::vec(text_strategy(), 1..12),
        steps in prop::collection::vec(step_strategy(), 0..12),
        removed in prop::collection::vec((any::<usize>(), any::<usize>()), 0..4),
        chunks in prop::collection::vec(chunk_strategy(), 0..4),
        edits in prop::collection::vec(edits_strategy(), 0..3),
    ) {
        let mut buffer = Buffer::new(parts.concat());
        let mut batched = Layer::new(buffer.edit_mark());
        let mut single = Layer::new(buffer.edit_mark());
        for step in steps {
            match step {
                Step::Publish(chunk) => {
                    publish(&mut batched, &buffer, &chunk)?;
                    publish(&mut single, &buffer, &chunk)?;
                }
                Step::Edit(edits) => edit_all(&mut buffer, &edits),
            }
        }
        let text = buffer.text();
        let removed: Vec<_> = removed
            .into_iter()
            .map(|bounds| span(ordered(text, 0..text.len(), bounds)))
            .collect();
        let chunks: Vec<_> = (1..)
            .zip(&chunks)
            .map(|(tag, chunk)| {
                let computed = Publish::new(&buffer, ordered(text, 0..text.len(), chunk.bounds), chunk);
                (span(computed.chunk), tag, computed.marks)
            })
            .collect();
        let at = buffer.edit_mark();
        for edits in &edits {
            edit_all(&mut buffer, edits);
        }

        let mut changed: Option<Range<ByteOffset>> = None;
        let removals = removed.iter().map(|range| (vec![range.clone()], Vec::new()));
        let fills = chunks.iter().map(|chunk| (Vec::new(), vec![chunk.clone()]));
        for (removed, chunks) in removals.chain(fills) {
            let published = single.publish(&buffer, removed, chunks, at);
            prop_assert!(published.is_ok(), "{:?}", published);
            if let Ok(Some(range)) = published {
                changed = Some(changed.map_or(range.clone(), |span| {
                    span.start.min(range.start)..span.end.max(range.end)
                }));
            }
        }
        prop_assert_eq!(single.catch_up(&buffer), Ok(()));
        let published = batched.publish(&buffer, removed, chunks, at);

        prop_assert_eq!(published, Ok(changed));
        prop_assert_eq!(tags(&batched), tags(&single));
        prop_assert_eq!(marks(&batched, &buffer), marks(&single, &buffer));
    }
}
