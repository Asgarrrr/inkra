//! `⇥` and the list its run leaves: the sibling below the run follows the run's previous sibling,
//! under the stop rule, at its own digit count, with D7's shift. Clause ids are those of
//! `l4/D6-consolidated.md` (list editing spec, D6, D7).

use super::tests::tab;

/// Section 4: the walk starts below the run, counting on from the run's previous sibling.
#[test]
fn tab_closes_up_the_list_the_run_leaves() {
    tab(&[
        ("1. a\n2. |b\n3. c", "1. a\n   1. |b\n2. c"),
        ("1. a\n2. |b\n3. c\n4. d", "1. a\n   1. |b\n2. c\n3. d"),
        ("3) a\n4) |b\n5) c", "3) a\n   1) |b\n4) c"),
    ]);
}

/// Section 4, the stop rule: a sibling that was not the one above plus one stops the walk, so a
/// list numbered by hand is left alone.
#[test]
fn tab_leaves_a_list_numbered_by_hand_alone() {
    tab(&[
        ("1. a\n5. |b\n9. c", "1. a\n   1. |b\n9. c"),
        ("1. a\n2. |b\n3. c\n9. d", "1. a\n   1. |b\n2. c\n9. d"),
    ]);
}

/// Selections: the sibling after a run of two items follows the run's previous sibling.
#[test]
fn tab_on_a_selection_closes_up_below_its_run() {
    tab(&[("1. a\n2. |b\n3. c|\n4. d", "1. a\n   1. b\n   2. c\n2. d")]);
}

/// Section 3 on two runs: the second joins its list after the item the first left there, with that
/// item's number and digit count, not the moved child's.
#[test]
fn tab_on_two_runs_counts_on_from_the_item_the_second_follows() {
    tab(&[
        (
            "1. a\n   1. a\n   2. a|\n2|. a\n   1. a\n3. a",
            "1. a\n   1. a\n      1. a\n   2. a\n      1. a\n2. a",
        ),
        (
            "1. a\n   01. a\n   02. a|\n2|. a",
            "1. a\n   01. a\n       1. a\n   02. a",
        ),
    ]);
}

/// Section 5, a kept sibling walked (P4, G1): its own digit count; a number that narrows keeps its
/// leading zeros alone, and its held lines and children take D7's shift.
#[test]
fn tab_writes_a_walked_sibling_at_its_own_digit_count() {
    tab(&[
        (
            "8. a\n9. |b\n10. c\n    y\n    - z",
            "8. a\n   1. |b\n9. c\n   y\n   - z",
        ),
        ("008. a\n009. |b\n010. c", "008. a\n     1. |b\n009. c"),
        ("01. a\n02. |b\n03. c", "01. a\n    1. |b\n02. c"),
    ]);
}

/// Section 5, a value that does not change (S3): its own bytes.
#[test]
fn tab_keeps_the_bytes_of_a_walked_number_whose_value_stays() {
    tab(&[("1. a\n1. |b\n02. c", "1. a\n   1. |b\n02. c")]);
}

/// Section 5, a moved run that joins a list (E2): the joined digit count; the list it leaves
/// closes up unpadded below.
#[test]
fn tab_writes_a_run_that_joins_at_the_joined_digit_count() {
    tab(&[
        ("1. a\n   01. x\n2. |b", "1. a\n   01. x\n   02. |b"),
        (
            "1. a\n   01. x\n2. |b\n3. c",
            "1. a\n   01. x\n   02. |b\n2. c",
        ),
    ]);
}

/// Section 6: a moved item past a blank line restarts at `1`.
#[test]
fn tab_restarts_a_moved_item_past_a_blank_line() {
    tab(&[("1. a\n\n2. |b", "1. a\n\n   1. |b")]);
}
