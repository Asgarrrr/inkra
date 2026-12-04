//! The map, its inverse and where each hunk writes, against the copy `spliced` makes (list editing
//! spec, D10, the map).

use inkra_text::{ByteOffset, Hunk};
use proptest::prelude::*;

use super::{Map, spliced};

/// A text of `a`s and hunks in order and disjoint over it: each a gap past the one before, a cut
/// and a text of `b`s, so a written byte never reads as an old one.
fn edited() -> impl Strategy<Value = (String, Vec<Hunk>)> {
    let hunk = (0..4usize, 0..4usize, 0..4usize);
    (0..24usize, prop::collection::vec(hunk, 0..5)).prop_map(|(len, hunks)| {
        let mut at = 0;
        let hunks = hunks
            .into_iter()
            .map_while(|(gap, cut, written)| {
                let start = at + gap;
                (start <= len).then(|| {
                    at = (start + cut).min(len);
                    Hunk {
                        range: ByteOffset::new(start)..ByteOffset::new(at),
                        text: "b".repeat(written),
                    }
                })
            })
            .collect();
        ("a".repeat(len), hunks)
    })
}

proptest! {
    /// An old offset no hunk replaces lands on its own byte and maps back to itself; a byte a hunk
    /// writes maps back to none.
    #[test]
    fn the_map_and_its_inverse_agree_with_the_copy((text, hunks) in edited()) {
        let copy = spliced(&text, &hunks);
        let mut map = Map::new(&hunks);
        for old in 0..=text.len() {
            if map.replaces(old) {
                continue;
            }
            let new = map.at(old);
            prop_assert_eq!(copy.as_bytes().get(new), text.as_bytes().get(old), "{} lands at {}", old, new);
            prop_assert_eq!(map.back(new), Some(old), "{} lands at {}", old, new);
        }
        for (index, hunk) in hunks.iter().enumerate() {
            let at = map.written_at(index);
            prop_assert_eq!(&copy[at..at + hunk.text.len()], hunk.text.as_str());
            for written in at..at + hunk.text.len() {
                prop_assert_eq!(map.back(written), None, "{} is written", written);
            }
        }
    }
}
