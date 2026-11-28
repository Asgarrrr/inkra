use super::span;

/// A span is half open: an entry keyed at its end lies past it.
#[test]
fn a_span_holds_the_entries_from_its_start_to_before_its_end() {
    let keys = [1, 2, 2, 3, 5];
    assert_eq!(span(&keys, &(2..5), |&key| key), 1..4);
}
