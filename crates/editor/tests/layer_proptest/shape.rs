//! What a layer's marks and chunks look like after any publishes and edits.

use inkra_editor::Layer;
use inkra_text::{Buffer, ByteOffset};
use proptest::prelude::*;

use crate::support::{
    Step, chunk_strategy, edit, edit_all, marks, provenance, publish, span, step_strategy, styles,
    text_strategy,
};

proptest! {
    #[test]
    fn marks_stay_sorted_disjoint_and_on_char_boundaries(
        parts in prop::collection::vec(text_strategy(), 1..12),
        steps in prop::collection::vec(step_strategy(), 0..24),
    ) {
        let mut buffer = Buffer::new(parts.concat());
        let mut layer = Layer::new(buffer.edit_mark());
        for step in steps {
            match step {
                Step::Publish(chunk) => {
                    publish(&mut layer, &buffer, &chunk)?;
                }
                Step::Edit(edits) => {
                    edit_all(&mut buffer, &edits);
                    prop_assert_eq!(layer.catch_up(&buffer), Ok(()));
                }
            }
            let mut floor = 0;
            for (range, _) in marks(&layer, &buffer) {
                prop_assert!(floor <= range.start && range.start < range.end, "{:?} after {}", range, floor);
                for bound in [range.start, range.end] {
                    prop_assert!(buffer.text().is_char_boundary(bound), "{} splits a char", bound);
                }
                floor = range.end;
            }
        }
    }

    #[test]
    fn chunks_are_sorted_disjoint_and_hold_every_mark(
        parts in prop::collection::vec(text_strategy(), 1..12),
        steps in prop::collection::vec(step_strategy(), 0..24),
    ) {
        let mut buffer = Buffer::new(parts.concat());
        let mut layer = Layer::new(buffer.edit_mark());
        for step in steps {
            match step {
                Step::Publish(chunk) => {
                    publish(&mut layer, &buffer, &chunk)?;
                }
                Step::Edit(edits) => {
                    edit_all(&mut buffer, &edits);
                    prop_assert_eq!(layer.catch_up(&buffer), Ok(()));
                }
            }
            let chunks: Vec<_> = layer.chunks().map(|(range, _)| range).collect();
            let mut floor = ByteOffset::new(0);
            for range in &chunks {
                prop_assert!(floor <= range.start && range.start < range.end, "{:?} after {}", range, floor);
                floor = range.end;
            }
            prop_assert!(floor <= buffer.len());
            for (mark, _) in layer.marks_in(span(0..buffer.text().len())) {
                let holders = chunks
                    .iter()
                    .filter(|range| range.start <= mark.start && mark.end <= range.end)
                    .count();
                prop_assert_eq!(holders, 1, "{:?}", mark);
            }
        }
    }

    /// And every byte a mark kept stays marked in its style.
    #[test]
    fn marks_never_cover_a_new_byte(
        parts in prop::collection::vec(text_strategy(), 1..12),
        steps in prop::collection::vec(step_strategy(), 0..24),
    ) {
        let mut buffer = Buffer::new(parts.concat());
        let mut layer = Layer::new(buffer.edit_mark());
        for step in steps {
            match step {
                Step::Publish(chunk) => {
                    publish(&mut layer, &buffer, &chunk)?;
                }
                Step::Edit(edits) => {
                    let before = styles(&layer, &buffer);
                    let mark = buffer.edit_mark();
                    edit_all(&mut buffer, &edits);
                    prop_assert_eq!(layer.catch_up(&buffer), Ok(()));

                    let after = styles(&layer, &buffer);
                    let provenance = provenance(buffer.edits_since(mark).unwrap(), before.len());
                    for (byte, (style, old)) in after.iter().zip(provenance).enumerate() {
                        let expected = old.and_then(|old| before[old]);
                        prop_assert_eq!(*style, expected, "byte {}", byte);
                    }
                }
            }
        }
    }

    #[test]
    fn an_untouched_chunk_only_shifts(
        parts in prop::collection::vec(text_strategy(), 1..12),
        chunk in chunk_strategy(),
        before_it in any::<bool>(),
        at in any::<usize>(),
        len in 0usize..4,
        text in text_strategy(),
    ) {
        let mut buffer = Buffer::new(parts.concat());
        let mut layer = Layer::new(buffer.edit_mark());
        let range = publish(&mut layer, &buffer, &chunk)?;
        let published = marks(&layer, &buffer);
        let old_len = buffer.text().len();

        let outside = if before_it { 0..range.start } else { range.end..old_len };
        edit(&mut buffer, outside, at, len, &text);
        prop_assert_eq!(layer.catch_up(&buffer), Ok(()));

        let shift = |offset: usize| {
            if before_it { offset + buffer.text().len() - old_len } else { offset }
        };
        let expected: Vec<_> = published
            .into_iter()
            .map(|(mark, style)| (shift(mark.start)..shift(mark.end), style))
            .collect();
        prop_assert_eq!(marks(&layer, &buffer), expected);
    }
}
