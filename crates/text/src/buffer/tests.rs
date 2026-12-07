use std::time::{Duration, Instant};

use super::*;
use crate::anchor::{Anchor, Bias, transform};

fn at(offset: usize) -> ByteOffset {
    ByteOffset::new(offset)
}

#[test]
fn new_buffer_holds_initial_text() {
    assert_eq!(Buffer::new("hello").text(), "hello");
}

#[test]
fn is_empty_tracks_whether_the_text_is_empty() {
    assert!(Buffer::new("").is_empty());
    assert!(!Buffer::new("x").is_empty());
}

#[test]
fn insert_places_text_at_byte_offset() {
    let mut buf = Buffer::new("héllo");
    buf.transact(|buf| buf.insert(at(3), "X"));
    assert_eq!(buf.text(), "héXllo");
}

#[test]
fn delete_removes_a_byte_range() {
    let mut buf = Buffer::new("héllo");
    buf.transact(|buf| buf.delete(at(1)..at(4)));
    assert_eq!(buf.text(), "hlo");
}

#[test]
#[should_panic(expected = "char boundaries")]
fn replace_panics_when_a_bound_splits_a_char() {
    let mut buf = Buffer::new("héllo");
    buf.transact(|buf| buf.insert(at(2), "X"));
}

#[test]
fn no_op_replace_records_nothing() {
    let mut buf = Buffer::new("abc");
    buf.transact(|buf| buf.replace(at(1)..at(1), ""));
    assert!(buf.undo().is_none());
}

#[test]
fn undo_reverts_the_last_edit_and_reports_the_restored_range() {
    let mut buf = Buffer::new("abc");
    buf.transact(|buf| buf.insert(at(3), "d"));
    assert_eq!(buf.text(), "abcd");
    assert_eq!(buf.undo(), Some(at(3)..at(3)));
    assert_eq!(buf.text(), "abc");
}

#[test]
fn undo_with_empty_history_returns_none() {
    assert!(Buffer::new("abc").undo().is_none());
}

#[test]
fn redo_reapplies_the_undone_edit() {
    let mut buf = Buffer::new("abc");
    buf.transact(|buf| buf.insert(at(3), "d"));
    buf.undo();
    assert_eq!(buf.redo(), Some(at(3)..at(4)));
    assert_eq!(buf.text(), "abcd");
}

#[test]
fn new_edit_after_undo_clears_the_redo_stack() {
    let mut buf = Buffer::new("abc");
    buf.transact(|buf| buf.insert(at(3), "d"));
    buf.undo();
    buf.transact(|buf| buf.insert(at(0), "X"));
    assert!(buf.redo().is_none());
}

#[test]
fn a_transaction_undoes_as_one_step() {
    let mut buf = Buffer::new("abc");
    buf.transact(|buf| {
        buf.delete(at(0)..at(1));
        buf.insert(at(0), "XY");
    });
    assert_eq!(buf.text(), "XYbc");
    buf.undo();
    assert_eq!(buf.text(), "abc");
    assert!(buf.undo().is_none());
}

#[test]
fn an_empty_transaction_records_nothing() {
    let mut buf = Buffer::new("abc");
    buf.transact(|buf| buf.insert(at(3), "d"));
    buf.transact(|_| {});
    buf.undo();
    assert_eq!(buf.text(), "abc");
}

#[test]
fn a_transaction_does_not_clear_redo_until_it_records_an_edit() {
    let mut buf = Buffer::new("abc");
    buf.transact(|buf| buf.insert(at(3), "d"));
    buf.undo();
    buf.transact(|_| {});
    assert_eq!(buf.redo(), Some(at(3)..at(4)));
}

#[test]
fn a_multi_edit_transaction_reports_a_region_valid_in_the_resulting_text() {
    let mut buf = Buffer::new("abcd");
    buf.transact(|buf| {
        buf.insert(at(0), "<");
        buf.insert(at(5), ">");
    });
    assert_eq!(buf.text(), "<abcd>");

    let undone = buf.undo().unwrap();
    assert_eq!(buf.text(), "abcd");
    assert!(
        undone.end <= buf.len(),
        "{undone:?} escapes {:?}",
        buf.text()
    );

    let redone = buf.redo().unwrap();
    assert_eq!(buf.text(), "<abcd>");
    assert!(
        redone.end <= buf.len(),
        "{redone:?} escapes {:?}",
        buf.text()
    );
}

#[test]
fn edits_within_the_group_interval_merge_into_one_undo_step() {
    let mut buf = Buffer::new("");
    let start = Instant::now();
    for (index, ch) in "hello".chars().enumerate() {
        let now = start + GROUP_INTERVAL / 2 * u32::try_from(index).unwrap();
        let at = buf.len();
        buf.transact_at(now, |buf| buf.insert(at, &ch.to_string()));
    }
    assert_eq!(buf.text(), "hello");

    buf.undo();
    assert_eq!(buf.text(), "");
    assert!(buf.undo().is_none());
}

#[test]
fn edits_further_apart_than_the_group_interval_stay_separate() {
    let mut buf = Buffer::new("");
    let start = Instant::now();
    buf.transact_at(start, |buf| buf.insert(at(0), "a"));
    buf.transact_at(start + GROUP_INTERVAL * 2, |buf| buf.insert(at(1), "b"));

    buf.undo();
    assert_eq!(buf.text(), "a");
    buf.undo();
    assert_eq!(buf.text(), "");
}

#[test]
fn an_edit_exactly_one_group_interval_later_stays_separate() {
    let mut buf = Buffer::new("");
    let start = Instant::now();
    buf.transact_at(start, |buf| buf.insert(at(0), "a"));
    buf.transact_at(start + GROUP_INTERVAL, |buf| buf.insert(at(1), "b"));

    buf.undo();
    assert_eq!(buf.text(), "a");
}

#[test]
fn a_merged_run_redoes_as_one_step() {
    let mut buf = Buffer::new("");
    let start = Instant::now();
    buf.transact_at(start, |buf| buf.insert(at(0), "a"));
    buf.transact_at(start, |buf| buf.insert(at(1), "b"));

    buf.undo();
    assert_eq!(buf.text(), "");
    buf.redo();
    assert_eq!(buf.text(), "ab");
    assert!(buf.redo().is_none());
}

#[test]
fn finalize_transaction_stops_the_next_edit_from_merging() {
    let mut buf = Buffer::new("");
    let start = Instant::now();
    buf.transact_at(start, |buf| buf.insert(at(0), "a"));
    buf.finalize_transaction();
    buf.transact_at(start, |buf| buf.insert(at(1), "b"));

    buf.undo();
    assert_eq!(buf.text(), "a");
}

#[test]
fn a_closed_step_stays_closed_across_undo_and_redo() {
    #[derive(Clone, Copy)]
    enum Step {
        Timed(u64, &'static str),
        Untimed(&'static str),
        Finalize,
        Undo,
        Redo,
        Empty,
    }
    use Step::{Empty, Finalize, Redo, Timed, Undo, Untimed};

    let rows: &[(&str, &[Step], &[&str])] = &[
        (
            "paste below",
            &[Timed(0, "a"), Untimed("P"), Undo, Timed(150, "c")],
            &["a", ""],
        ),
        (
            "finalize below",
            &[
                Timed(0, "a"),
                Finalize,
                Timed(50, "b"),
                Undo,
                Timed(150, "c"),
            ],
            &["a", ""],
        ),
        (
            "tab-switch shape",
            &[Timed(0, "a"), Finalize, Timed(50, "c")],
            &["a", ""],
        ),
        (
            "two undos",
            &[
                Timed(0, "a"),
                Finalize,
                Timed(50, "b"),
                Finalize,
                Timed(60, "d"),
                Undo,
                Undo,
                Timed(150, "c"),
            ],
            &["a", ""],
        ),
        (
            "undo, redo, type",
            &[Timed(0, "a"), Undo, Redo, Timed(100, "c")],
            &["a", ""],
        ),
        (
            "closed step redone",
            &[
                Timed(0, "a"),
                Finalize,
                Timed(50, "b"),
                Undo,
                Undo,
                Redo,
                Timed(150, "c"),
            ],
            &["a", ""],
        ),
        (
            "empty step closes nothing",
            &[Timed(0, "a"), Empty, Timed(100, "c")],
            &[""],
        ),
        ("run still merges", &[Timed(0, "a"), Timed(100, "c")], &[""]),
    ];

    let t = Instant::now();
    for (row, steps, after_each_undo) in rows {
        let mut buf = Buffer::new("");
        for step in *steps {
            match *step {
                Timed(ms, text) => {
                    let end = buf.len();
                    buf.transact_at(t + Duration::from_millis(ms), |buf| buf.insert(end, text));
                }
                Untimed(text) => {
                    let end = buf.len();
                    buf.transact(|buf| buf.insert(end, text));
                }
                Finalize => buf.finalize_transaction(),
                Undo => assert!(buf.undo().is_some(), "{row}: nothing to undo"),
                Redo => assert!(buf.redo().is_some(), "{row}: nothing to redo"),
                Empty => buf.transact(|_| {}),
            }
        }
        for expected in *after_each_undo {
            buf.undo();
            assert_eq!(buf.text(), *expected, "{row}");
        }
        assert!(buf.undo().is_none(), "{row}: a step is left over");
    }
}

#[derive(Clone, Copy)]
enum Change {
    Timed(u64, usize, usize, &'static str),
    Untimed(&'static [(usize, usize, &'static str)]),
    Finalize,
    Undo,
}

/// "ab" plus one closed step that typed "c".
fn abc() -> Buffer {
    let mut buf = Buffer::new("ab");
    buf.transact(|buf| buf.insert(at(2), "c"));
    buf
}

fn apply(buf: &mut Buffer, changes: &[Change]) {
    let t = Instant::now();
    for change in changes {
        match *change {
            Change::Timed(ms, start, end, text) => {
                buf.transact_at(t + Duration::from_millis(ms), |buf| {
                    buf.replace(at(start)..at(end), text);
                });
            }
            Change::Untimed(edits) => buf.transact(|buf| {
                for &(start, end, text) in edits {
                    buf.replace(at(start)..at(end), text);
                }
            }),
            Change::Finalize => buf.finalize_transaction(),
            Change::Undo => assert!(buf.undo().is_some()),
        }
    }
}

#[test]
fn a_step_that_changes_nothing_is_no_undo_step() {
    use Change::{Finalize, Timed, Untimed};

    let rows: &[(&str, &[Change], &[&str])] = &[
        (
            "a transact that inserts then deletes",
            &[Untimed(&[(0, 0, "x"), (0, 1, "")])],
            &["ab"],
        ),
        (
            "a replace by the same text",
            &[Untimed(&[(0, 1, "a")])],
            &["ab"],
        ),
        (
            "a typed key erased in its run",
            &[Timed(0, 3, 3, "x"), Timed(50, 3, 4, "")],
            &["ab"],
        ),
        (
            "a deleted key retyped in its run",
            &[Timed(0, 2, 3, ""), Timed(50, 2, 2, "c")],
            &["ab"],
        ),
        (
            "a grapheme typed in two keys, erased in one",
            &[
                Timed(0, 3, 3, "e"),
                Timed(50, 4, 4, "\u{301}"),
                Timed(100, 3, 6, ""),
            ],
            &["ab"],
        ),
        (
            "a run that cancels and goes on",
            &[
                Timed(0, 3, 3, "x"),
                Timed(50, 3, 4, ""),
                Timed(100, 3, 3, "y"),
            ],
            &["abc", "ab"],
        ),
        (
            "a closed step erased by the next one",
            &[Timed(0, 3, 3, "x"), Finalize, Timed(50, 3, 4, "")],
            &["abcx", "abc", "ab"],
        ),
        (
            "a transact that changes nothing does not split a run",
            &[
                Timed(0, 3, 3, "a"),
                Untimed(&[(3, 4, "a")]),
                Timed(100, 4, 4, "b"),
            ],
            &["abc", "ab"],
        ),
        (
            "a run that cancels after a seal",
            &[
                Timed(0, 3, 3, "x"),
                Finalize,
                Timed(50, 4, 4, "y"),
                Timed(100, 4, 5, ""),
            ],
            &["abc", "ab"],
        ),
    ];

    for (row, changes, after_each_undo) in rows {
        let mut buf = abc();
        apply(&mut buf, changes);
        for expected in *after_each_undo {
            assert!(buf.undo().is_some(), "{row}: nothing to undo");
            assert_eq!(buf.text(), *expected, "{row}");
        }
        assert!(buf.undo().is_none(), "{row}: a step is left over");
    }
}

#[test]
fn a_step_that_changes_nothing_keeps_the_version() {
    use Change::{Timed, Untimed};

    for (row, changes) in [
        ("transact", &[Untimed(&[(0, 0, "x"), (0, 1, "")])][..]),
        ("run", &[Timed(0, 3, 3, "x"), Timed(50, 3, 4, "")][..]),
    ] {
        let mut buf = abc();
        let before = buf.version();
        apply(&mut buf, changes);
        assert_eq!(buf.text(), "abc", "{row}");
        assert_eq!(buf.version(), before, "{row}");
    }
}

#[test]
fn a_transact_that_changes_nothing_keeps_the_redo_stack() {
    let mut buf = abc();
    apply(
        &mut buf,
        &[Change::Undo, Change::Untimed(&[(0, 0, "x"), (0, 1, "")])],
    );
    assert!(buf.redo().is_some());
    assert_eq!(buf.text(), "abc");
}

#[test]
fn keys_that_never_bring_the_run_level_compare_nothing() {
    let mut buf = abc();
    let before = hull::compared_count();
    let keys: Vec<Change> = (0..20)
        .map(|key| Change::Timed(10 * key, 3, 3, "x"))
        .collect();
    apply(&mut buf, &keys);
    apply(&mut buf, &[Change::Timed(300, 3, 4, "")]);

    assert_eq!(hull::compared_count() - before, 0);
}

#[test]
fn a_key_that_brings_the_run_back_to_its_text_compares_the_hull_once_and_drops_the_step() {
    let mut buf = Buffer::new("abcd");
    let before = hull::compared_count();
    apply(
        &mut buf,
        &[Change::Timed(0, 1, 3, ""), Change::Timed(50, 1, 1, "bc")],
    );

    assert_eq!(hull::compared_count() - before, 2);
    assert_eq!(buf.undo(), None);
}

#[test]
fn a_select_all_step_copies_none_of_the_text_it_replaced() {
    let mut buf = Buffer::new("abcdefgh");
    let before = hull::copied_count();
    apply(
        &mut buf,
        &[
            Change::Timed(0, 0, 8, "x"),
            Change::Timed(50, 1, 1, "y"),
            Change::Untimed(&[(0, 2, "")]),
        ],
    );

    assert_eq!(hull::copied_count() - before, 0);
    assert_eq!(buf.text(), "");
}

#[test]
fn a_key_at_either_end_of_a_run_copies_nothing() {
    let mut buf = Buffer::new("ab");
    let before = hull::copied_count();
    apply(
        &mut buf,
        &[
            Change::Timed(0, 1, 2, "x"),
            Change::Timed(10, 1, 1, "y"),
            Change::Timed(20, 3, 3, "z"),
        ],
    );

    assert_eq!(hull::copied_count() - before, 0);
    assert_eq!(buf.text(), "ayxz");
}

#[test]
fn a_backspace_run_into_old_text_copies_each_erased_byte_once() {
    let mut buf = Buffer::new("abcdefgh");
    let before = hull::copied_count();
    apply(
        &mut buf,
        &[
            Change::Timed(0, 7, 8, ""),
            Change::Timed(10, 6, 7, ""),
            Change::Timed(20, 5, 6, ""),
            Change::Timed(30, 4, 5, ""),
            Change::Timed(40, 3, 4, ""),
        ],
    );

    assert_eq!(hull::copied_count() - before, 5);
    assert_eq!(buf.text(), "abc");
}

/// The step's splice ends past the shorter text the erase leaves.
#[test]
fn an_erase_over_a_run_and_text_on_both_sides_folds_into_one_step() {
    let mut buf = Buffer::new("abcd");
    apply(
        &mut buf,
        &[Change::Timed(0, 2, 2, "xyz"), Change::Timed(50, 1, 7, "")],
    );

    assert_eq!(buf.text(), "a");
    assert!(buf.undo().is_some());
    assert_eq!(buf.text(), "abcd");
    assert!(buf.undo().is_none());
}

/// `⌫` at the end, then a key and `⌫` at the start, alternating in one run: the step's edits grow,
/// its splice does not.
#[test]
fn a_level_key_compares_the_hull_however_many_edits_the_step_holds() {
    let mut buf = Buffer::new("abcdefgh");
    let t = Instant::now();
    let mut ms = 0;
    let mut key = |buf: &mut Buffer, f: &dyn Fn(&mut Txn<'_>)| {
        ms += 50;
        buf.transact_at(t + Duration::from_millis(ms), f);
    };
    key(&mut buf, &|txn| txn.delete(at(7)..at(8)));
    let mut compared = Vec::new();
    for _ in 0..200 {
        let before = hull::compared_count();
        key(&mut buf, &|txn| txn.insert(at(0), "x"));
        compared.push(hull::compared_count() - before);
        key(&mut buf, &|txn| txn.delete(at(0)..at(1)));
    }

    assert_eq!((compared[0], compared[199]), (8, 8));
    assert_eq!(buf.text(), "abcdefg");
}

/// A save holds the version of `abcx`; once the step drops, `abcy` must not reach it again.
#[test]
fn a_version_dropped_with_its_step_is_never_minted_again() {
    let mut buf = abc();
    apply(&mut buf, &[Change::Timed(0, 3, 3, "x")]);
    let typed = buf.version();
    apply(
        &mut buf,
        &[Change::Timed(50, 3, 4, ""), Change::Timed(100, 3, 3, "y")],
    );

    assert_eq!(buf.text(), "abcy");
    assert_ne!(buf.version(), typed);
}

#[test]
fn a_dropped_step_leaves_its_splices_in_the_log() {
    let mut buf = abc();
    let mark = buf.edit_mark();
    apply(
        &mut buf,
        &[Change::Timed(0, 3, 3, "x"), Change::Timed(50, 3, 4, "")],
    );
    assert_eq!(buf.edits_since(mark).map(Iterator::count), Some(2));

    assert!(buf.undo().is_some());
    assert_eq!(buf.text(), "ab");
    assert_eq!(buf.edits_since(mark).map(Iterator::count), Some(3));
}

#[test]
fn an_ungrouped_transaction_never_absorbs_a_later_one() {
    let mut buf = Buffer::new("");
    buf.transact(|buf| buf.insert(at(0), "a"));
    buf.transact_at(Instant::now(), |buf| buf.insert(at(1), "b"));

    buf.undo();
    assert_eq!(buf.text(), "a");
}

#[test]
fn undo_keeps_only_the_edited_text_not_a_buffer_snapshot() {
    let mut buf = Buffer::new("x".repeat(10_000));
    buf.transact(|buf| buf.insert(at(0), "a"));
    let recorded: usize = buf
        .undo_stack
        .iter()
        .flat_map(|transaction| &transaction.edits)
        .map(|edit| edit.removed.len() + edit.inserted.len())
        .sum();
    assert_eq!(recorded, 1);
}

#[test]
fn version_starts_at_zero_and_moves_with_an_edit() {
    let mut buffer = Buffer::new("abc");
    assert_eq!(buffer.version(), Version::default());
    buffer.transact(|buffer| buffer.insert(ByteOffset::new(3), "x"));
    assert_ne!(buffer.version(), Version::default());
}

#[test]
fn undo_and_redo_increase_the_edit_mark() {
    let mut buffer = Buffer::new("abc");
    let start = buffer.edit_mark();
    assert_eq!(start, EditMark::default());
    buffer.transact(|buffer| buffer.insert(at(3), "x"));
    let edited = buffer.edit_mark();
    buffer.undo();
    let undone = buffer.edit_mark();
    buffer.redo();
    let redone = buffer.edit_mark();
    assert!(start < edited && edited < undone && undone < redone);

    buffer.transact(|_| {});
    assert_eq!(
        buffer.edit_mark(),
        redone,
        "an empty transaction edits nothing"
    );
}

#[test]
fn more_than_256_splices_past_a_mark_is_none() {
    let mut buffer = Buffer::new("");
    let start = buffer.edit_mark();
    buffer.transact(|buffer| {
        for _ in 0..256 {
            buffer.insert(at(0), "x");
        }
    });
    assert_eq!(buffer.edits_since(start).map(Iterator::count), Some(256));

    buffer.transact(|buffer| buffer.insert(at(0), "x"));

    assert!(buffer.edits_since(start).is_none());
    assert_eq!(
        buffer.edits_since(buffer.edit_mark()).map(Iterator::count),
        Some(0)
    );
}

#[test]
fn every_buffer_has_its_own_id_and_keeps_it_through_edits() {
    let mut buffer = Buffer::new("abc");
    let other = Buffer::new("abc");
    let id = buffer.id();
    assert_ne!(id, other.id());

    buffer.transact(|buffer| buffer.insert(at(3), "x"));
    buffer.undo();

    assert_eq!(buffer.id(), id);
}

#[test]
fn a_splice_maps_an_offset_by_where_it_falls() {
    let splice = Splice {
        at: at(2),
        removed_len: 3,
        inserted_len: 1,
    };

    assert_eq!(splice.map(at(1), Bias::Right), at(1));
    assert_eq!(splice.map(at(3), Bias::Left), at(2));
    assert_eq!(splice.map(at(3), Bias::Right), at(3));
    assert_eq!(splice.map(at(5), Bias::Left), at(3));
    assert_eq!(splice.map(at(9), Bias::Left), at(7));
}

#[test]
fn composing_splices_spans_only_the_bytes_they_touched() {
    let splice = |at_: usize, removed_len, inserted_len| Splice {
        at: at(at_),
        removed_len,
        inserted_len,
    };
    let insert_10_at_10 = splice(10, 0, 10);
    for (splices, composed) in [
        (vec![], None),
        (vec![splice(10, 0, 3)], Some(splice(10, 0, 3))),
        (vec![splice(10, 4, 0)], Some(splice(10, 4, 0))),
        (
            vec![splice(200, 0, 5), splice(0, 0, 100)],
            Some(splice(0, 200, 305)),
        ),
        (
            vec![insert_10_at_10, splice(15, 10, 0)],
            Some(splice(10, 5, 5)),
        ),
        (
            vec![insert_10_at_10, splice(5, 20, 3)],
            Some(splice(5, 10, 3)),
        ),
    ] {
        assert_eq!(Splice::compose(splices.clone()), composed, "{splices:?}");
    }
}

#[test]
#[should_panic(expected = "is past")]
fn a_mark_from_the_future_panics() {
    let mut edited = Buffer::new("");
    edited.transact(|buffer| buffer.insert(at(0), "x"));

    let _ = Buffer::new("").edits_since(edited.edit_mark());
}

/// Regression pin: `record` merges by extending the previous transaction, so its id must live
/// on the edit, not the transaction — else a merged edit would report "saved" over unsaved text.
#[test]
fn version_moves_when_an_edit_merges_into_the_previous_transaction() {
    let mut buffer = Buffer::new("abc");
    let t0 = Instant::now();
    buffer.transact_at(t0, |b| b.insert(ByteOffset::new(3), "x"));
    let saved = buffer.version();

    buffer.transact_at(t0 + Duration::from_millis(120), |b| {
        b.insert(ByteOffset::new(4), "y");
    });

    assert_eq!(buffer.text(), "abcxy");
    assert_ne!(
        buffer.version(),
        saved,
        "a merged edit still changes the text, so the version must move"
    );
    buffer.undo();
    assert_eq!(buffer.text(), "abc", "the edits must have merged");
}

#[test]
fn undo_returns_the_version_to_its_earlier_value() {
    let mut buffer = Buffer::new("abc");
    buffer.transact(|b| b.insert(ByteOffset::new(3), "x"));
    let after_first = buffer.version();
    buffer.finalize_transaction();
    buffer.transact(|b| b.insert(ByteOffset::new(4), "y"));

    buffer.undo();

    assert_eq!(buffer.text(), "abcx");
    assert_eq!(buffer.version(), after_first);
}

#[test]
fn redo_restores_the_same_version() {
    let mut buffer = Buffer::new("abc");
    buffer.transact(|b| b.insert(ByteOffset::new(3), "x"));
    let after_edit = buffer.version();
    buffer.undo();
    buffer.redo();
    assert_eq!(buffer.version(), after_edit);
}

#[test]
fn a_divergent_edit_after_undo_cannot_collide_with_the_history_it_replaced() {
    let mut buffer = Buffer::new("abc");
    buffer.transact(|b| b.insert(ByteOffset::new(3), "x"));
    let replaced = buffer.version();
    buffer.undo();
    buffer.transact(|b| b.insert(ByteOffset::new(3), "z"));

    assert_eq!(buffer.text(), "abcz");
    assert_ne!(buffer.version(), replaced);
}

#[test]
fn utf16_offsets_round_trip_across_a_surrogate_pair() {
    let buf = Buffer::new("a😀b");
    assert_eq!(buf.to_utf16(at(5)), Utf16Offset::new(3));
    assert_eq!(buf.from_utf16(Utf16Offset::new(3)), at(5));
    assert_eq!(buf.to_utf16(buf.len()), Utf16Offset::new(4));
}

#[test]
fn a_utf16_offset_inside_a_surrogate_pair_snaps_forward() {
    let buf = Buffer::new("a😀b");
    assert_eq!(buf.from_utf16(Utf16Offset::new(2)), at(5));
}

#[test]
fn utf16_offset_past_the_end_clamps_to_the_end() {
    let buf = Buffer::new("ab");
    assert_eq!(buf.from_utf16(Utf16Offset::new(99)), at(2));
}

#[test]
fn a_utf16_range_within_a_span_is_rebased_on_its_start() {
    let buf = Buffer::new("😀ab😀c");
    assert_eq!(
        buf.from_utf16_within(&(at(4)..at(10)), &(1..4)),
        at(5)..at(10)
    );
}

#[test]
fn a_utf16_range_within_a_span_never_leaves_it() {
    let buf = Buffer::new("xabyz");
    let span = at(1)..at(3);
    assert_eq!(
        buf.from_utf16_within(&span, &(1..5)),
        at(2)..at(3),
        "end past"
    );
    assert_eq!(
        buf.from_utf16_within(&span, &(4..5)),
        at(3)..at(3),
        "start past"
    );
    assert_eq!(
        buf.from_utf16_within(&span, &(usize::MAX..usize::MAX)),
        at(3)..at(3),
        "usize::MAX"
    );
}

#[test]
fn an_empty_span_resolves_to_its_start() {
    let buf = Buffer::new("xyz");
    assert_eq!(
        buf.from_utf16_within(&(at(1)..at(1)), &(0..3)),
        at(1)..at(1)
    );
}

#[test]
fn a_conversion_leaves_the_checkpoint_at_its_answer() {
    let buf = Buffer::new("a😀b\nc");
    let _ = buf.to_utf16(at(5));
    assert_eq!(buf.utf16.get(), (at(5), Utf16Offset::new(3)));
    assert_eq!(buf.from_utf16(Utf16Offset::new(1)), at(1));
    assert_eq!(buf.utf16.get(), (at(1), Utf16Offset::new(1)));
    let _ = buf.from_utf16(Utf16Offset::new(99));
    assert_eq!(buf.utf16.get(), (at(8), Utf16Offset::new(6)));
}

#[test]
fn an_edit_before_the_checkpoint_shifts_it() {
    let mut buf = Buffer::new("ab\ncd");
    let _ = buf.to_utf16(at(4));
    buf.transact(|buf| buf.insert(at(0), "😀"));
    assert_eq!(buf.utf16.get(), (at(8), Utf16Offset::new(6)));
}

#[test]
fn an_edit_across_the_checkpoint_moves_it_to_the_edit_start() {
    let mut buf = Buffer::new("ab😀cd");
    let _ = buf.to_utf16(at(6));
    buf.transact(|buf| buf.delete(at(1)..at(7)));
    assert_eq!(buf.utf16.get(), (at(1), Utf16Offset::new(1)));
}

#[test]
fn an_edit_at_or_after_the_checkpoint_leaves_it() {
    let mut buf = Buffer::new("abcd");
    let _ = buf.to_utf16(at(2));
    buf.transact(|buf| buf.insert(at(2), "😀"));
    buf.transact(|buf| buf.insert(at(7), "é"));
    assert_eq!(buf.utf16.get(), (at(2), Utf16Offset::new(2)));
}

#[test]
fn grapheme_steps_cross_a_combining_mark_as_one_unit() {
    let buf = Buffer::new("e\u{301}x");
    assert_eq!(buf.next_grapheme(at(0)), at(3));
    assert_eq!(buf.previous_grapheme(at(3)), at(0));
}

#[test]
fn grapheme_steps_cross_a_zwj_emoji_as_one_unit() {
    let buf = Buffer::new("👨‍👩‍👧");
    assert_eq!(buf.next_grapheme(at(0)), buf.len());
    assert_eq!(buf.previous_grapheme(buf.len()), at(0));
}

#[test]
fn grapheme_steps_saturate_at_the_ends() {
    let buf = Buffer::new("ab");
    assert_eq!(buf.previous_grapheme(at(0)), at(0));
    assert_eq!(buf.next_grapheme(at(2)), at(2));
}

#[test]
fn an_empty_buffer_is_one_empty_line() {
    let buf = Buffer::new("");
    assert_eq!(buf.line_count(), 1);
    assert_eq!(buf.line_range(0), at(0)..at(0));
    assert_eq!(buf.lines().collect::<Vec<_>>(), vec![(at(0), "")]);
}

#[test]
fn a_trailing_newline_opens_an_empty_last_line() {
    let buf = Buffer::new("a\n");
    assert_eq!(buf.line_count(), 2);
    assert_eq!(buf.line_range(1), at(2)..at(2));
}

#[test]
fn consecutive_newlines_each_open_a_line() {
    let buf = Buffer::new("\n\n");
    assert_eq!(buf.line_count(), 3);
    assert_eq!(buf.line_range(0), at(0)..at(0));
    assert_eq!(buf.line_range(1), at(1)..at(1));
    assert_eq!(buf.line_range(2), at(2)..at(2));
}

#[test]
fn a_line_range_excludes_its_terminating_newline() {
    let buf = Buffer::new("ab\ncd");
    assert_eq!(buf.line_range(0), at(0)..at(2));
    assert_eq!(buf.line_range(1), at(3)..at(5));
}

#[test]
fn a_newline_is_a_separator_so_its_two_sides_are_different_offsets() {
    let buf = Buffer::new("ab\ncd");
    assert_eq!(buf.line_range(0).end, at(2));
    assert_eq!(buf.line_range(1).start, at(3));
    assert_eq!(buf.next_grapheme(at(2)), at(3));
}

#[test]
fn line_for_offset_answers_at_both_edges_of_a_line() {
    let buf = Buffer::new("ab\ncd");
    assert_eq!(buf.line_for_offset(at(0)), 0);
    assert_eq!(buf.line_for_offset(at(2)), 0);
    assert_eq!(buf.line_for_offset(at(3)), 1);
    assert_eq!(buf.line_for_offset(at(5)), 1);
}

#[test]
fn line_for_offset_past_the_end_answers_for_the_last_line() {
    let buf = Buffer::new("ab\ncd");
    assert_eq!(buf.line_for_offset(at(999)), 1);
}

#[test]
fn line_at_answers_at_both_edges_of_a_line() {
    let buf = Buffer::new("ab\ncd");
    for offset in 0..=2 {
        assert_eq!(buf.line_at(at(offset)), at(0)..at(2));
    }
    for offset in 3..=5 {
        assert_eq!(buf.line_at(at(offset)), at(3)..at(5));
    }
}

#[test]
fn line_at_on_an_empty_line_is_empty() {
    let buf = Buffer::new("a\n\nb");
    assert_eq!(buf.line_at(at(2)), at(2)..at(2));
}

#[test]
fn line_at_past_the_end_answers_for_the_last_line() {
    let buf = Buffer::new("ab\ncd");
    assert_eq!(buf.line_at(at(999)), at(3)..at(5));
}

#[test]
fn line_at_inside_a_multi_byte_char_does_not_panic() {
    let buf = Buffer::new("é\nb");
    assert_eq!(buf.line_at(at(1)), at(0)..at(2));
}

#[test]
fn a_multi_byte_char_does_not_split_a_line() {
    let buf = Buffer::new("é\né");
    assert_eq!(buf.line_count(), 2);
    assert_eq!(buf.line_range(0), at(0)..at(2));
    assert_eq!(buf.line_range(1), at(3)..at(5));
}

#[test]
#[should_panic(expected = "past the last line")]
fn a_line_past_the_end_is_refused() {
    let _ = Buffer::new("a\nb").line_range(2);
}

#[test]
fn lines_agrees_with_line_range() {
    let buf = Buffer::new("ab\n\ncd\n");
    for (line, (start, text)) in buf.lines().enumerate() {
        let range = buf.line_range(line);
        assert_eq!(start, range.start, "line {line} start");
        assert_eq!(text, buf.slice(range.start..range.end), "line {line}");
    }
    assert_eq!(buf.lines().count(), buf.line_count());
}

#[test]
fn the_line_index_follows_an_edit() {
    let mut buf = Buffer::new("ab");
    assert_eq!(buf.line_count(), 1);
    buf.transact(|buf| buf.insert(at(1), "\n"));
    assert_eq!(buf.line_count(), 2);
    assert_eq!(buf.line_range(1), at(2)..at(3));
    buf.undo();
    assert_eq!(buf.line_count(), 1);
}

#[test]
fn clip_snaps_back_onto_a_char_boundary_and_into_range() {
    let buf = Buffer::new("héllo");
    assert_eq!(buf.clip(at(2)), at(1));
    assert_eq!(buf.clip(at(999)), buf.len());
}

/// The anchor table, exercised through the public API; pure `transform` cases live in `anchor.rs`.
mod anchors {
    use proptest::prelude::*;

    use super::*;

    #[test]
    fn an_edit_before_an_anchor_shifts_it_by_the_length_change() {
        let mut buf = Buffer::new("abcde");
        let anchor = buf.anchor(at(4), Bias::Left);

        buf.transact(|buf| buf.insert(at(0), "XY"));
        assert_eq!(buf.resolve(anchor), at(6));
        buf.transact(|buf| buf.delete(at(0)..at(3)));
        assert_eq!(buf.resolve(anchor), at(3));
        assert_eq!(&buf.text()[buf.resolve(anchor).get()..], "e");
    }

    #[test]
    fn typing_at_an_anchor_carries_only_the_right_biased_one() {
        let mut buf = Buffer::new("ab");
        let left = buf.anchor(at(1), Bias::Left);
        let right = buf.anchor(at(1), Bias::Right);

        buf.transact(|buf| buf.insert(at(1), "XY"));
        assert_eq!(buf.resolve(left), at(1));
        assert_eq!(buf.resolve(right), at(3));
    }

    #[test]
    fn an_anchor_between_two_edits_of_one_transaction_survives_undo() {
        let mut buf = Buffer::new("abcd");
        let anchor = buf.anchor(at(2), Bias::Left);

        buf.transact(|buf| {
            buf.insert(at(0), "<");
            buf.insert(at(5), ">");
        });
        assert_eq!(buf.text(), "<abcd>");
        assert_eq!(buf.resolve(anchor), at(3));

        buf.undo();
        assert_eq!(buf.text(), "abcd");
        assert_eq!(buf.resolve(anchor), at(2));

        buf.redo();
        assert_eq!(buf.resolve(anchor), at(3));
    }

    #[test]
    fn undoing_an_edit_before_an_anchor_puts_it_back() {
        let mut buf = Buffer::new("abcde");
        let anchor = buf.anchor(at(4), Bias::Left);

        buf.transact(|buf| buf.insert(at(1), "XYZ"));
        assert_eq!(buf.resolve(anchor), at(7));
        buf.undo();
        assert_eq!(buf.resolve(anchor), at(4));
    }

    #[test]
    fn an_anchor_stays_addressable_across_undo_and_redo() {
        let mut buf = Buffer::new("héllo");
        let anchor = buf.anchor(at(3), Bias::Right);

        let addressable = |buf: &Buffer| {
            let offset = buf.resolve(anchor);
            assert!(offset <= buf.len(), "{offset} escapes {:?}", buf.text());
            assert!(
                buf.text().is_char_boundary(offset.get()),
                "{offset} splits a char in {:?}",
                buf.text()
            );
        };

        buf.transact(|buf| buf.replace(at(1)..at(3), "🎉"));
        addressable(&buf);
        let end = buf.len();
        buf.transact(|buf| buf.insert(end, "!"));
        addressable(&buf);
        buf.undo();
        addressable(&buf);
        buf.undo();
        addressable(&buf);
        buf.redo();
        addressable(&buf);
        buf.redo();
        addressable(&buf);
    }

    /// Two facts about deletion that look alike but differ — kept side by side so a "fix"
    /// to one isn't quietly applied to the other.
    mod a_deleted_anchor {
        use super::*;

        #[test]
        fn does_not_return_inside_the_text_on_undo() {
            let mut buf = Buffer::new("abcde");
            let left = buf.anchor(at(2), Bias::Left);
            let right = buf.anchor(at(2), Bias::Right);

            buf.transact(|buf| buf.replace(at(1)..at(4), "XY"));
            assert_eq!(buf.text(), "aXYe");
            assert_eq!(buf.resolve(left), at(1));
            assert_eq!(buf.resolve(right), at(3));

            buf.undo();
            assert_eq!(buf.text(), "abcde");
            assert_eq!(buf.resolve(left), at(1));
            assert_eq!(buf.resolve(right), at(4));
        }

        #[test]
        fn tracks_the_end_of_a_pure_deletion_exactly() {
            let mut buf = Buffer::new("abc");
            let anchor = buf.anchor(at(1), Bias::Right);

            buf.transact(|buf| buf.delete(at(0)..at(1)));
            assert_eq!(buf.resolve(anchor), at(0));
            buf.undo();
            assert_eq!(buf.text(), "abc");
            assert_eq!(buf.resolve(anchor), at(1));
        }
    }

    #[test]
    #[should_panic(expected = "not live in this buffer")]
    fn resolving_a_forgotten_anchor_is_refused() {
        let mut buf = Buffer::new("abc");
        let anchor = buf.anchor(at(1), Bias::Left);
        buf.forget(anchor);
        let _ = buf.resolve(anchor);
    }

    #[test]
    #[should_panic(expected = "not live in this buffer")]
    fn forgetting_an_anchor_twice_is_refused() {
        let mut buf = Buffer::new("abc");
        let anchor = buf.anchor(at(1), Bias::Left);
        buf.forget(anchor);
        buf.forget(anchor);
    }

    #[test]
    #[should_panic(expected = "not live in this buffer")]
    fn taking_an_anchor_resolves_it_then_forgets_it() {
        let mut buf = Buffer::new("abc");
        let anchor = buf.anchor(at(1), Bias::Left);
        buf.transact(|buf| buf.insert(at(0), "x"));
        assert_eq!(buf.take(anchor), at(2));
        let _ = buf.resolve(anchor);
    }

    #[test]
    fn moving_an_anchor_takes_no_slot_and_forgetting_frees_none() {
        let mut buf = Buffer::new("abc");
        let anchor = buf.anchor(at(1), Bias::Left);
        assert_eq!(buf.anchor_slots(), 1);
        buf.move_anchor(anchor, at(3), Bias::Right);
        assert_eq!(buf.anchor_slots(), 1);
        buf.forget(anchor);
        assert_eq!(buf.anchor_slots(), 1);
        let _ = buf.anchor(at(0), Bias::Left);
        assert_eq!(buf.anchor_slots(), 2);
    }

    #[test]
    #[should_panic(expected = "past end of buffer")]
    fn moving_an_anchor_past_the_end_is_refused() {
        let mut buf = Buffer::new("abc");
        let anchor = buf.anchor(at(1), Bias::Left);
        buf.move_anchor(anchor, at(4), Bias::Left);
    }

    #[test]
    #[should_panic(expected = "not a char boundary")]
    fn moving_an_anchor_into_a_char_is_refused() {
        let mut buf = Buffer::new("é");
        let anchor = buf.anchor(at(0), Bias::Left);
        buf.move_anchor(anchor, at(1), Bias::Left);
    }

    #[test]
    #[should_panic(expected = "not live in this buffer")]
    fn moving_a_forgotten_anchor_is_refused() {
        let mut buf = Buffer::new("abc");
        let anchor = buf.anchor(at(1), Bias::Left);
        buf.forget(anchor);
        buf.move_anchor(anchor, at(2), Bias::Left);
    }

    #[derive(Debug, Clone)]
    enum Step {
        Op(Op),
        Move(usize, Bias),
    }

    fn step_strategy() -> impl Strategy<Value = Step> {
        prop_oneof![
            3 => history_op_strategy().prop_map(Step::Op),
            1 => (any::<usize>(), bias_strategy()).prop_map(|(at, bias)| Step::Move(at, bias)),
        ]
    }

    struct Tracked {
        anchor: Anchor,
        bias: Bias,
        created_at: ByteOffset,
        predicted: ByteOffset,
        live: bool,
        restorable: bool,
    }

    #[derive(Debug, Clone)]
    enum Op {
        Edit(usize, usize, String),
        Transaction(usize, usize, String, usize, String),
        Anchor(usize, Bias),
        Forget(usize),
        Undo,
        Redo,
    }

    fn text_strategy() -> impl Strategy<Value = String> {
        prop_oneof![
            Just(String::new()),
            Just("é".to_string()),
            Just("日本".to_string()),
            Just("🎉".to_string()),
            Just("e\u{301}".to_string()),
            Just("ab".to_string()),
            Just("\n".to_string()),
        ]
    }

    fn bias_strategy() -> impl Strategy<Value = Bias> {
        prop_oneof![Just(Bias::Left), Just(Bias::Right)]
    }

    fn edit_op_strategy() -> impl Strategy<Value = Op> {
        prop_oneof![
            4 => (any::<usize>(), any::<usize>(), text_strategy())
                .prop_map(|(a, b, text)| Op::Edit(a, b, text)),
            3 => (
                any::<usize>(),
                any::<usize>(),
                text_strategy(),
                any::<usize>(),
                text_strategy(),
            )
                .prop_map(|(a, b, replaced, c, inserted)| {
                    Op::Transaction(a, b, replaced, c, inserted)
                }),
            1 => any::<usize>().prop_map(Op::Forget),
        ]
    }

    fn op_strategy() -> impl Strategy<Value = Op> {
        prop_oneof![
            8 => edit_op_strategy(),
            3 => (any::<usize>(), bias_strategy()).prop_map(|(at, bias)| Op::Anchor(at, bias)),
        ]
    }

    fn history_op_strategy() -> impl Strategy<Value = Op> {
        prop_oneof![
            8 => op_strategy(),
            1 => Just(Op::Undo),
            1 => Just(Op::Redo),
        ]
    }

    fn boundary(text: &str, index: usize) -> usize {
        let boundaries: Vec<usize> = text
            .char_indices()
            .map(|(byte, _)| byte)
            .chain(std::iter::once(text.len()))
            .collect();
        boundaries[index % boundaries.len()]
    }

    fn ordered_boundaries(text: &str, a: usize, b: usize) -> Range<usize> {
        let (a, b) = (boundary(text, a), boundary(text, b));
        a.min(b)..a.max(b)
    }

    fn survives_undo(
        offset: ByteOffset,
        bias: Bias,
        at: ByteOffset,
        removed_len: usize,
        inserted_len: usize,
    ) -> bool {
        if removed_len == 0 {
            return true;
        }
        let touched_end = at.get() + removed_len;
        let strictly_inside = offset.get() > at.get() && offset.get() < touched_end;
        let right_at_start = offset.get() == at.get() && bias == Bias::Right;
        let left_at_end = inserted_len == 0 && offset.get() == touched_end && bias == Bias::Left;
        !(strictly_inside || right_at_start || left_at_end)
    }

    fn apply_edit(buf: &mut Txn<'_>, tracked: &mut [Tracked], range: Range<usize>, text: &str) {
        let removed_len = range.end - range.start;
        if removed_len == 0 && text.is_empty() {
            return;
        }
        let at = ByteOffset::new(range.start);
        for entry in tracked.iter_mut().filter(|entry| entry.live) {
            entry.restorable &=
                survives_undo(entry.predicted, entry.bias, at, removed_len, text.len());
            entry.predicted = transform(entry.predicted, entry.bias, at, removed_len, text.len());
        }
        buf.replace(at..ByteOffset::new(range.end), text);
    }

    fn run(buf: &mut Buffer, tracked: &mut Vec<Tracked>, op: Op) {
        match op {
            Op::Edit(a, b, text) => {
                let range = ordered_boundaries(buf.text(), a, b);
                buf.transact(|buf| apply_edit(buf, tracked, range, &text));
            }
            Op::Transaction(a, b, replaced, c, inserted) => {
                let first = ordered_boundaries(buf.text(), a, b);
                let mut after = buf.text().to_string();
                after.replace_range(first.clone(), &replaced);
                let second = boundary(&after, c);
                buf.transact(|buf| {
                    apply_edit(buf, tracked, first, &replaced);
                    apply_edit(buf, tracked, second..second, &inserted);
                });
            }
            Op::Anchor(offset, bias) => {
                let offset = ByteOffset::new(boundary(buf.text(), offset));
                let anchor = buf.anchor(offset, bias);
                tracked.push(Tracked {
                    anchor,
                    bias,
                    created_at: offset,
                    predicted: offset,
                    live: true,
                    restorable: true,
                });
            }
            Op::Forget(index) => {
                let live: Vec<usize> = tracked
                    .iter()
                    .enumerate()
                    .filter(|(_, entry)| entry.live)
                    .map(|(index, _)| index)
                    .collect();
                if live.is_empty() {
                    return;
                }
                let chosen = live[index % live.len()];
                buf.forget(tracked[chosen].anchor);
                tracked[chosen].live = false;
            }
            Op::Undo => {
                buf.undo();
            }
            Op::Redo => {
                buf.redo();
            }
        }
    }

    fn check_addressable(buf: &Buffer, tracked: &[Tracked]) -> Result<(), TestCaseError> {
        for entry in tracked.iter().filter(|entry| entry.live) {
            let offset = buf.resolve(entry.anchor);
            prop_assert!(offset <= buf.len(), "{} escapes {:?}", offset, buf.text());
            prop_assert!(
                buf.text().is_char_boundary(offset.get()),
                "{} splits a char in {:?}",
                offset,
                buf.text()
            );
        }
        Ok(())
    }

    fn live_offsets(buf: &Buffer, tracked: &[Tracked]) -> Vec<Option<ByteOffset>> {
        tracked
            .iter()
            .map(|entry| entry.live.then(|| buf.resolve(entry.anchor)))
            .collect()
    }

    proptest! {
        /// Bounds alone would pass a build with `shift_anchors` wired into only one call site.
        /// So every anchor is checked against what `transform` predicts for the exact edit issued.
        #[test]
        fn anchors_move_exactly_as_transform_predicts(
            ops in prop::collection::vec(op_strategy(), 0..24)
        ) {
            let mut buf = Buffer::new("héllo\n日本");
            let mut tracked = Vec::new();

            for op in ops {
                run(&mut buf, &mut tracked, op);
                check_addressable(&buf, &tracked)?;
                for entry in tracked.iter().filter(|entry| entry.live) {
                    prop_assert_eq!(
                        buf.resolve(entry.anchor),
                        entry.predicted,
                        "anchor {:?} drifted in {:?}",
                        entry.anchor,
                        buf.text()
                    );
                }
            }
        }

        #[test]
        fn undoing_every_edit_brings_undisturbed_anchors_home(
            starts in prop::collection::vec((any::<usize>(), bias_strategy()), 0..5),
            ops in prop::collection::vec(edit_op_strategy(), 0..24),
        ) {
            let mut buf = Buffer::new("héllo\n日本");
            let mut tracked = Vec::new();
            for (offset, bias) in starts {
                run(&mut buf, &mut tracked, Op::Anchor(offset, bias));
            }

            for op in ops {
                run(&mut buf, &mut tracked, op);
                check_addressable(&buf, &tracked)?;
            }
            while buf.undo().is_some() {
                check_addressable(&buf, &tracked)?;
            }

            for entry in tracked.iter().filter(|entry| entry.live && entry.restorable) {
                prop_assert_eq!(
                    buf.resolve(entry.anchor),
                    entry.created_at,
                    "anchor {:?} did not come home",
                    entry.anchor
                );
            }
        }

        /// A view re-points one slot per scroll: it must resolve as a slot taken there would.
        #[test]
        fn a_moved_anchor_resolves_as_a_fresh_one_would(
            steps in prop::collection::vec(step_strategy(), 0..32)
        ) {
            let mut buf = Buffer::new("héllo\n日本");
            let mut tracked = Vec::new();
            let moved = buf.anchor(at(0), Bias::Left);
            let mut fresh = buf.anchor(at(0), Bias::Left);

            for step in steps {
                match step {
                    Step::Op(op) => run(&mut buf, &mut tracked, op),
                    Step::Move(offset, bias) => {
                        let offset = ByteOffset::new(boundary(buf.text(), offset));
                        buf.move_anchor(moved, offset, bias);
                        buf.forget(fresh);
                        fresh = buf.anchor(offset, bias);
                    }
                }
                prop_assert_eq!(buf.resolve(moved), buf.resolve(fresh), "in {:?}", buf.text());
            }
        }

        /// `transform` is monotonic for a fixed bias, so same-bias anchors can converge but never cross.
        /// `Left`/`Right` on one offset are built to part company, so pairs here share one bias.
        #[test]
        fn anchors_of_one_bias_never_swap_places(
            ops in prop::collection::vec(history_op_strategy(), 0..24)
        ) {
            let mut buf = Buffer::new("héllo\n日本");
            let mut tracked = Vec::new();

            for op in ops {
                let before = live_offsets(&buf, &tracked);
                run(&mut buf, &mut tracked, op);
                check_addressable(&buf, &tracked)?;
                let after = live_offsets(&buf, &tracked);

                for (first, one) in tracked.iter().enumerate().take(before.len()) {
                    for (second, other) in tracked.iter().enumerate().take(before.len()) {
                        if first >= second || one.bias != other.bias {
                            continue;
                        }
                        let (Some(was_one), Some(was_other), Some(now_one), Some(now_other)) =
                            (before[first], before[second], after[first], after[second])
                        else {
                            continue;
                        };
                        if was_one <= was_other {
                            prop_assert!(
                                now_one <= now_other,
                                "anchors crossed: {} -> {} against {} -> {}",
                                was_one,
                                now_one,
                                was_other,
                                now_other
                            );
                        }
                    }
                }
            }
        }
    }
}

mod grapheme_steps {
    use proptest::prelude::*;
    use unicode_segmentation::UnicodeSegmentation;

    use super::*;

    /// The whole-text scan the local cursor replaced: the definition of right.
    fn previous_by_scan(text: &str, offset: usize) -> usize {
        text.grapheme_indices(true)
            .rev()
            .find_map(|(index, _)| (index < offset).then_some(index))
            .unwrap_or_default()
    }

    fn next_by_scan(text: &str, offset: usize) -> usize {
        text.grapheme_indices(true)
            .find_map(|(index, _)| (index > offset).then_some(index))
            .unwrap_or(text.len())
    }

    fn at_or_before_by_scan(text: &str, offset: usize) -> usize {
        let offset = offset.min(text.len());
        text.grapheme_indices(true)
            .map(|(index, _)| index)
            .chain(std::iter::once(text.len()))
            .rev()
            .find(|&index| index <= offset)
            .unwrap_or_default()
    }

    fn at_or_after_by_scan(text: &str, offset: usize) -> usize {
        let floor = (0..=offset.min(text.len()))
            .rev()
            .find(|&index| text.is_char_boundary(index))
            .unwrap_or_default();
        text.grapheme_indices(true)
            .map(|(index, _)| index)
            .chain(std::iter::once(text.len()))
            .find(|&index| index >= floor)
            .unwrap_or(text.len())
    }

    #[test]
    fn clip_grapheme_snaps_inside_a_cluster_by_its_bias() {
        let buf = Buffer::new("ae\u{301}b");
        assert_eq!(buf.clip_grapheme(at(2), Bias::Left), at(1));
        assert_eq!(buf.clip_grapheme(at(2), Bias::Right), at(4));
        assert_eq!(buf.clip_grapheme(at(4), Bias::Left), at(4));
        assert_eq!(buf.clip_grapheme(at(99), Bias::Right), buf.len());
    }

    proptest! {
        #[test]
        fn clip_grapheme_agrees_with_a_whole_text_scan(
            text in "[a\u{301}\u{302}e\r\n \u{1F468}\u{200D}\u{1F469}\u{1F1EB}\u{1F1F7}é]{0,24}",
        ) {
            let buffer = Buffer::new(&text);
            for offset in 0..=text.len() + 2 {
                let floor = (0..=offset.min(text.len())).rev().find(|&index| text.is_char_boundary(index));
                prop_assert_eq!(Some(buffer.clip(at(offset)).get()), floor);
                prop_assert_eq!(buffer.clip_grapheme(at(offset), Bias::Left).get(), at_or_before_by_scan(&text, offset));
                prop_assert_eq!(buffer.clip_grapheme(at(offset), Bias::Right).get(), at_or_after_by_scan(&text, offset));
            }
        }

        #[test]
        fn steps_agree_with_a_whole_text_scan(
            text in "[a\u{301}\u{302}e\r\n \u{1F468}\u{200D}\u{1F469}\u{1F1EB}\u{1F1F7}é]{0,24}",
        ) {
            let buffer = Buffer::new(&text);
            for offset in 0..=text.len() + 2 {
                prop_assert_eq!(buffer.previous_grapheme(at(offset)).get(), previous_by_scan(&text, offset));
                prop_assert_eq!(buffer.next_grapheme(at(offset)).get(), next_by_scan(&text, offset));
            }
        }
    }
}
