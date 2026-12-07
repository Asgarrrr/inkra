//! Padding: P1 to P4 of `l4/D6-consolidated.md`.

use super::{added, indented, numbered, numbers, oracle, outdented_at, removed};

/// P4 (G1): a renumbered sibling keeps the width its leading zeros gave it: `08. a|\n09. b` gives
/// `09. \n10. b`, and `1. a|\n02. b` gives `2. \n03. b`, padded to `02.`, not to the new `2.`.
#[test]
fn a_renumbered_sibling_keeps_its_own_padding() {
    let text = "08. a\n09. b";
    let want = added(text, 0);
    assert!(numbers(text, &[(5..5, "\n09. "), (6..8, "10")], &want).is_ok());
    assert!(numbers(text, &[(5..5, "\n09. ")], &want).is_err());
    let text = "1. a\n02. b";
    let want = added(text, 0);
    assert!(numbers(text, &[(4..4, "\n2. "), (5..7, "03")], &want).is_ok());
    assert!(numbers(text, &[(4..4, "\n2. "), (5..7, "3")], &want).is_err());
}

/// P4 (G1): a renumbered sibling written with no leading zero narrows: `10.` becomes `9.`, not `09.`.
#[test]
fn an_unpadded_sibling_narrows() {
    let (text, want) = ("8. a\n9. b\n10. c", removed("8. a\n9. b\n10. c", 1));
    assert!(numbers(text, &[(5..7, "  "), (10..12, "9")], &want).is_ok());
    assert!(numbers(text, &[(5..7, "  "), (10..12, "09")], &want).is_err());
}

/// P3 (E2): `⇥`'s join pads to the last child's width.
#[test]
fn e2_a_join_pads_to_the_lists_width() {
    let text = "1. a\n   01. x\n2. b";
    let want = indented(text, &oracle(text).0, 2).expect("a previous sibling");
    assert_eq!(numbered(text, "1. a\n   01. x\n   02. b", &want), Ok(()));
    assert!(numbered(text, "1. a\n   01. x\n   2. b", &want).is_err());
}

/// P3 (G2): a moved item takes the width of the list it joins, not its own padding.
#[test]
fn g2_a_moved_item_takes_the_width_of_the_list_it_joins() {
    let text = "8. a\n   01. b";
    let want = outdented_at(text, 1);
    assert_eq!(numbered(text, "8. a\n9. b", &want), Ok(()));
    assert!(numbered(text, "8. a\n09. b", &want).is_err());
}

/// P1: the item `↩` adds copies the padding of the item it splits from (D2).
#[test]
fn p1_an_added_item_copies_the_padding_of_the_item_it_splits_from() {
    let text = "9. a\n010. b";
    let want = added(text, 1);
    assert_eq!(numbered(text, "9. a\n010. \n011. b", &want), Ok(()));
    assert!(numbered(text, "9. a\n10. \n011. b", &want).is_err());
}

/// P2: an adopted renumbering writes unpadded (L2 amendment 5).
#[test]
fn p2_an_adopted_renumbering_writes_unpadded() {
    let text = "- a\n  1. b\n  02. c\n  03. d";
    let want = outdented_at(text, 1);
    assert_eq!(numbered(text, "- a\n- b\n  1. c\n  2. d", &want), Ok(()));
    assert!(numbered(text, "- a\n- b\n  01. c\n  02. d", &want).is_err());
}

/// P2: a restart writes unpadded: a padded item `⇥` moves into a list of its own is `1.`, its
/// value changed or not, since the command writes a moved marker (S3).
#[test]
fn p2_a_restart_writes_unpadded() {
    for text in ["1. a\n02. b", "1. a\n01. b"] {
        let want = indented(text, &oracle(text).0, 1).expect("a previous sibling");
        assert_eq!(numbered(text, "1. a\n   1. b", &want), Ok(()));
        assert!(numbered(text, "1. a\n   01. b", &want).is_err());
    }
}

/// S3 (D5): a handed list's `01.` keeps its bytes under text: it does not start past `1`.
#[test]
fn s3_a_restart_keeps_a_number_whose_value_stays() {
    let text = "- a\n- \n  01. a";
    let want = removed(text, 1);
    assert_eq!(numbered(text, "- a\n  01. a", &want), Ok(()));
    assert!(numbered(text, "- a\n  1. a", &want).is_err());
}

/// S3: an adopted run already in sequence from `1` stays as written.
#[test]
fn s3_an_adopted_run_in_sequence_keeps_its_bytes() {
    let text = "- a\n  1. b\n  01. c\n  02. d";
    let want = outdented_at(text, 1);
    assert_eq!(numbered(text, "- a\n- b\n  01. c\n  02. d", &want), Ok(()));
    assert!(numbered(text, "- a\n- b\n  1. c\n  2. d", &want).is_err());
}

/// S5 (P3): an adopted item renumbered on a join takes its new previous sibling's digit count:
/// `007. c` after `5. x` is `6.`, not `006.` (its own zeros, P4); a value that stays keeps its bytes.
#[test]
fn s5_an_adopted_join_pads_as_a_join() {
    let text = "- a\n  - b\n\n    5. x\n  007. c";
    let want = outdented_at(text, 1);
    assert_eq!(numbered(text, "- a\n- b\n\n  5. x\n  6. c", &want), Ok(()));
    assert!(numbered(text, "- a\n- b\n\n  5. x\n  006. c", &want).is_err());
    let text = "- a\n  - b\n\n    5. x\n  06. c";
    let want = outdented_at(text, 1);
    assert_eq!(numbered(text, "- a\n- b\n\n  5. x\n  06. c", &want), Ok(()));
    assert!(numbered(text, "- a\n- b\n\n  5. x\n  6. c", &want).is_err());
}

/// K2, F1 (S5, D-c): every adopted item of a run that joins a list takes the joined sibling's
/// digit count, not the first alone; the mirror narrows the whole run.
#[test]
fn d_c_every_item_of_an_adopted_run_that_joins_pads_as_the_join() {
    for (text, right, wrong) in [
        (
            "- a\n  - b\n\n    05. x\n  9. c\n  10. d",
            "- a\n- b\n\n  05. x\n  06. c\n  07. d",
            "- a\n- b\n\n  05. x\n  06. c\n  7. d",
        ),
        (
            "- a\n  - b\n\n    01. x\n  1. c\n  2. d",
            "- a\n- b\n\n  01. x\n  02. c\n  03. d",
            "- a\n- b\n\n  01. x\n  02. c\n  3. d",
        ),
        (
            "- a\n  - b\n\n    1. x\n  01. c\n  02. d",
            "- a\n- b\n\n  1. x\n  2. c\n  3. d",
            "- a\n- b\n\n  1. x\n  2. c\n  03. d",
        ),
    ] {
        let want = outdented_at(text, 1);
        assert_eq!(numbered(text, right, &want), Ok(()), "{text:?}");
        assert!(numbered(text, wrong, &want).is_err(), "{wrong:?}");
    }
}

/// P2 (sixth corrections): a walk a restarted first item heads writes unpadded, as the restart does.
#[test]
fn p2_a_walk_below_a_restart_writes_unpadded() {
    let text = "- p\n05. a\n06. b";
    let want = removed(text, 0);
    assert_eq!(numbered(text, "p\n1. a\n2. b", &want), Ok(()));
    assert!(numbered(text, "p\n1. a\n02. b", &want).is_err());
}

/// P4: a walk no restart heads writes each sibling's own digit count.
#[test]
fn p4_a_walk_no_restart_heads_keeps_each_siblings_width() {
    let text = "1. a\n2. \n03. b";
    let want = removed(text, 1);
    assert_eq!(numbered(text, "1. a\n\n02. b", &want), Ok(()));
    assert!(numbered(text, "1. a\n\n2. b", &want).is_err());
}

/// P3, P4 (sixth corrections): a join's width stays with the moved run; the kept siblings below it
/// keep their own.
#[test]
fn p3_a_joins_width_does_not_pass_to_the_kept_siblings_below() {
    let text = "01. a\n    1. b\n2. c\n3. d";
    let want = outdented_at(text, 1);
    assert_eq!(numbered(text, "01. a\n02. b\n3. c\n4. d", &want), Ok(()));
    assert!(numbered(text, "01. a\n02. b\n03. c\n04. d", &want).is_err());
}
