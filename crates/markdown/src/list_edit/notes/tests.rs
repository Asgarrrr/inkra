//! The generated notes as written from their rows.

use super::write::{Marker, Row, note};

fn written(rows: &[Row], quotes: usize) -> String {
    let rows: Vec<(Row, String)> = rows
        .iter()
        .map(|row| (row.clone(), "> ".to_owned()))
        .collect();
    note(&rows, quotes, false).0
}

/// A quote boundary at the depth the lines are in already is no boundary: the lists stay open.
#[test]
fn quotes_at_the_current_depth_end_no_list() {
    let dash = Marker::Bullet("-");
    let (a, b) = (Row::Item(0, dash, "", "a"), Row::Item(1, dash, "", "b"));
    assert_eq!(
        written(&[a.clone(), Row::Quotes(0), b.clone()], 0),
        "- a\n  - b"
    );
    assert_eq!(
        written(&[a.clone(), Row::Quotes(1), b.clone()], 1),
        "> - a\n>   - b"
    );
    assert_eq!(written(&[a, Row::Quotes(1), b], 0), "- a\n> - b");
}
