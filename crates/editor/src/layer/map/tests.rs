//! How a chunk follows splices: its tag and `map_chunk`'s mark bound.

use inkra_text::{EditMark, Splice};

use super::map_chunk;
use crate::layer::tests::{at, chunk_marks, span, twenty, widest};
use crate::layer::{Chunk, Layer};

#[test]
fn a_chunk_keeps_its_tag_until_a_splice_changes_its_bytes() {
    for late in [false, true] {
        for (removed, inserted, kept) in [
            (0..1, "", true),
            (18..19, "", true),
            (5..5, "x", true),
            (15..15, "x", true),
            (4..5, "", true),
            (15..16, "", true),
            (6..6, "x", false),
            (14..14, "x", false),
            (4..6, "", false),
            (14..16, "", false),
            (7..8, "y", false),
        ] {
            let mut buffer = twenty();
            let old = buffer.edit_mark();
            let mut layer = Layer::<char>::new(old);
            if !late {
                layer
                    .publish(&buffer, Vec::new(), vec![(span(5..15), 7, vec![])], old)
                    .unwrap();
            }

            buffer.transact(|buffer| buffer.replace(span(removed.clone()), inserted));
            if late {
                layer
                    .publish(&buffer, Vec::new(), vec![(span(5..15), 7, vec![])], old)
                    .unwrap();
            } else {
                layer.catch_up(&buffer).unwrap();
            }

            // A late chunk an edit reached does not land (code highlighting spec, S2b deviation 1).
            let tags: Vec<_> = layer.chunks().map(|(_, tag)| tag).collect();
            let expected = if late && !kept {
                vec![]
            } else {
                vec![kept.then_some(7)]
            };
            assert_eq!(tags, expected, "{late} {removed:?} {inserted:?}");
        }
    }
}

#[test]
fn a_splice_pushing_a_mark_past_u32_from_its_chunk_start_drops_every_mark() {
    for (inserted_len, kept) in [(1, true), (2, false)] {
        let last = widest() - 2..widest() - 1;
        let chunk = Chunk::new(
            at(0)..at(widest() - 1),
            EditMark::default(),
            None,
            [(span(1..2), 'a'), (span(last.clone()), 'b')],
        );
        let splice = Splice {
            at: at(10),
            removed_len: 0,
            inserted_len,
        };

        let grown =
            map_chunk(chunk, splice).unwrap_or_else(|| panic!("a splice inside keeps the chunk"));

        let marks = if kept {
            vec![(span(1..2), 'a'), (span(last.start + 1..last.end + 1), 'b')]
        } else {
            vec![]
        };
        assert_eq!(chunk_marks(&grown), marks, "{inserted_len}");
    }
}
