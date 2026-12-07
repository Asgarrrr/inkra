//! Where a list in the result starts: the start rule for every first item (K1) and the parse's
//! answer for a kept or handed-over list (D-a of `l4/D6-consolidated.md`).

use super::{numbered, removed};

/// K1: a first item that was already first meets the start rule. `⌫` on `- p` leaves `5. a` under
/// `p`, where only `1.` opens an item (D5 rule 3).
#[test]
fn k1_a_first_item_already_first_restarts_under_text() {
    for (text, right, wrong) in [
        ("- p\n5. a", "p\n1. a", ["p\n5. a", "p\n2. a"]),
        (
            "- p\n5. a\n6. b",
            "p\n1. a\n2. b",
            ["p\n5. a\n6. b", "p\n1. a\n6. b"],
        ),
        (
            "> - p\n> 5. a",
            "> p\n> 1. a",
            ["> p\n> 5. a", "> p\n> 2. a"],
        ),
    ] {
        let want = removed(text, 0);
        assert_eq!(numbered(text, right, &want), Ok(()), "{text:?}");
        for wrong in wrong {
            assert!(numbered(text, wrong, &want).is_err(), "{wrong:?}");
        }
    }
}

/// D-a: under a link reference definition `3. c` opens no item and `1. c` opens one, so the handed
/// list restarts, though no paragraph stands above it.
#[test]
fn d_a_a_handed_list_restarts_where_only_one_opens() {
    let text = "- [a]: /u\n- \n  3. c";
    let want = removed(text, 1);
    assert_eq!(numbered(text, "- [a]: /u\n  1. c", &want), Ok(()));
    assert!(numbered(text, "- [a]: /u\n  3. c", &want).is_err());
}

/// D-a: inside an HTML block neither number opens an item, so the number stays; the holder check,
/// not the number check, judges that edit.
#[test]
fn d_a_a_number_stays_where_neither_opens() {
    let text = "- <div>\n- \n  3. c";
    let want = removed(text, 1);
    assert_eq!(numbered(text, "- <div>\n  3. c", &want), Ok(()));
    assert!(numbered(text, "- <div>\n  1. c", &want).is_err());
}
