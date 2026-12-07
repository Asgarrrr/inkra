//! The map, its inverse and where each hunk writes, against the copy `spliced` makes (list editing
//! spec, D10, the map).

use inkra_text::{ByteOffset, Hunk};
use proptest::prelude::*;

use super::{Map, spliced};

/// A text of distinct lowercase bytes and hunks in order and disjoint over it: each a gap past the
/// one before, a cut and a text of uppercase bytes, so an old byte is in the copy at most once and
/// a written byte never reads as an old one.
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
                        text: "XYZ"[..written].to_owned(),
                    }
                })
            })
            .collect();
        ("abcdefghijklmnopqrstuvwx"[..len].to_owned(), hunks)
    })
}

proptest! {
    /// An old byte a hunk replaces is gone from the copy; one no hunk replaces lands on itself and
    /// maps back to its offset; a byte a hunk writes maps back to none.
    #[test]
    fn the_map_and_its_inverse_agree_with_the_copy((text, hunks) in edited()) {
        let copy = spliced(&text, &hunks);
        let mut map = Map::new(&hunks);
        for old in 0..=text.len() {
            let byte = text.as_bytes().get(old);
            let kept = byte.is_none_or(|byte| copy.as_bytes().contains(byte));
            prop_assert_eq!(map.replaces(old), !kept, "{} replaced", old);
            if !kept {
                continue;
            }
            let new = map.at(old);
            prop_assert_eq!(copy.as_bytes().get(new), byte, "{} lands at {}", old, new);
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

    /// Asked in ascending order, `backs` answers each result offset as `back` does.
    #[test]
    fn backs_in_one_pass_answer_as_back((text, hunks) in edited()) {
        let copy = spliced(&text, &hunks);
        let map = Map::new(&hunks);
        let one_pass: Vec<_> = map.backs(0..=copy.len()).collect();
        let each: Vec<_> = (0..=copy.len()).map(|at| map.back(at)).collect();
        prop_assert_eq!(one_pass, each);
    }
}
