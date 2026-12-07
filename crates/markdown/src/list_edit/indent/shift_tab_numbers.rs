//! `⇧⇥` and the lists it numbers: the parent's siblings below the run count on from the run's last
//! item, under the stop rule; an adopted list starts by section 2's Adopted row. Clause ids are
//! those of `l4/D6-consolidated.md` (list editing spec, D4, D6, D7).

use super::tests::shift_tab;

/// Section 4: the walk starts below the run, which follows its old parent.
#[test]
fn shift_tab_counts_the_parents_siblings_on_from_the_run() {
    shift_tab(&[
        ("1. a\n   1. |b\n2. c", "1. a\n2. |b\n3. c"),
        (
            "1. a\n   1. |b\n2. c\n3. d\n7. e",
            "1. a\n2. |b\n3. c\n4. d\n7. e",
        ),
        ("1) a\n   - |b\n2) c", "1) a\n2) |b\n3) c"),
    ]);
}

/// Section 4, the stop rule: a sibling that was not its parent's number plus one is left alone.
#[test]
fn shift_tab_leaves_a_list_numbered_by_hand_alone() {
    shift_tab(&[("1. a\n   1. |b\n5. c\n9. d", "1. a\n2. |b\n5. c\n9. d")]);
}

/// Selections: the siblings after a run of two items count on from its last.
#[test]
fn shift_tab_on_a_selection_counts_on_below_its_run() {
    shift_tab(&[("1. a\n   1. |b\n   2. c|\n2. d", "1. a\n2. b\n3. c\n4. d")]);
}

/// Selections: a second run beside the same parent counts on from the number the first wrote.
#[test]
fn shift_tab_on_two_runs_counts_the_second_on_from_the_first() {
    shift_tab(&[
        ("1. a\n   1. |b\n   - x|\n2. d", "1. a\n2. b\n3. x\n4. d"),
        (
            "1. a\n   1. |b\n\n   1) x|\n2. d",
            "1. a\n2. b\n\n3. x\n4. d",
        ),
    ]);
}

/// Selections: a touched item that does not move is walked as any sibling (P0a's seeds).
#[test]
fn shift_tab_on_a_selection_walks_a_touched_item_that_stays() {
    shift_tab(&[
        ("1. a\n   - |a\n2. a|\n3. a", "1. a\n2. a\n3. a\n4. a"),
        (
            "1. a\n2. a\n   1. |a\n3. a|\n4. a\n5. a",
            "1. a\n2. a\n3. a\n4. a\n5. a\n6. a",
        ),
    ]);
}

/// Section 5, row 2: a walked sibling takes the digit count of the sibling above, at least its
/// natural count, `9.` to `10.` with D7's shift of its held line and child list.
#[test]
fn shift_tab_writes_a_walked_sibling_at_the_digit_count_of_the_sibling_above() {
    shift_tab(&[
        ("1. a\n    1. |b\n02. c", "1. a\n2. |b\n3. c"),
        (
            "8. a\n   1. |b\n9. c\n   y\n   - z",
            "8. a\n9. |b\n10. c\n    y\n    - z",
        ),
        (
            "08. a\n    1. |b\n09. c\n    y",
            "08. a\n09. |b\n10. c\n    y",
        ),
    ]);
}

/// Section 5, row 2: an item that joins a list takes the digit count of the sibling above, also
/// when its value stays.
#[test]
fn shift_tab_writes_a_joining_item_at_the_digit_count_of_the_sibling_above() {
    shift_tab(&[
        (
            "- a\n  - |b\n    01. x\n  2. c",
            "- a\n- |b\n  01. x\n  02. c",
        ),
        (
            "1. a\n   01. a|\n       1. a\n   02. a\n2. a",
            "1. a\n2. a|\n   1. a\n   2. a\n3. a",
        ),
    ]);
}

/// Section 1: a first item of a list in the result is written only when its value changes; the
/// sibling below it keeps its bytes with it (row 1), or follows it unpadded (row 3).
#[test]
fn shift_tab_writes_a_new_first_item_only_when_its_value_changes() {
    shift_tab(&[
        (
            "- x\n\n  00. |b\n  01. c\n  02. d",
            "- x\n\n- |b\n  01. c\n  02. d",
        ),
        (
            "- x\n\n  05. |b\n  06. c\n  07. d",
            "- x\n\n- |b\n  1. c\n  2. d",
        ),
    ]);
}

/// Section 2, the Adopted row: an adopted first item with a blank line above it keeps its number.
#[test]
fn shift_tab_keeps_the_number_of_an_adopted_item_past_a_blank_line() {
    shift_tab(&[
        ("- a\n  1. b|\n\n  2. c", "- a\n- b|\n\n  2. c"),
        (
            "- a\n  1. b|\n\n  5. c\n  6. d",
            "- a\n- b|\n\n  5. c\n  6. d",
        ),
    ]);
}

/// Section 6 (F2, review B1): a list no walk starts in keeps its numbers past a blank line.
#[test]
fn shift_tab_leaves_a_list_past_a_blank_line_unwalked() {
    shift_tab(&[
        (
            "- a\n  - b|\n    1. x\n\n  5. c",
            "- a\n- b|\n  1. x\n\n  5. c",
        ),
        (
            "- a\n  - b|\n\n  5. c\n  # h\n  7. d",
            "- a\n- b|\n\n  5. c\n  # h\n  7. d",
        ),
    ]);
}

/// D8: an outdented fallback item is its holder's next sibling; the holder's siblings count on.
#[test]
fn shift_tab_on_a_fallback_item_counts_its_holders_siblings_on() {
    shift_tab(&[("1. a\n   1. |\n2. c", "1. a\n2. |\n3. c")]);
}

/// Section 2, the Adopted row: an empty item the parse reads as no item (D8) adopts the list right
/// below it as an item does (the soak's seed `09d611c3`).
#[test]
fn shift_tab_on_a_fallback_item_restarts_the_list_it_adopts() {
    shift_tab(&[("- a\n  - |\n  9. a", "- a\n- |\n  1. a")]);
}
