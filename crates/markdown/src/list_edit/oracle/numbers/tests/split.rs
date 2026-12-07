//! `↩`'s two items, the one it splits and the one it adds: S4 of `l4/D6-consolidated.md`.

use super::{added, numbered};

/// S4 (D2 rule 7.1): above a jump, the new item takes the caret item's number and the caret item
/// the next one.
#[test]
fn s4_the_upper_of_enters_pair_keeps_the_old_number() {
    let text = "> 99) a\n> 100) b c\n> 104) a";
    let want = added(text, 2);
    assert_eq!(
        numbered(text, "> 99) a\n> 100) b c\n> 104) \n> 105) a", &want),
        Ok(())
    );
    for wrong in [
        "> 99) a\n> 100) b c\n> 101) \n> 104) a",
        "> 99) a\n> 100) b c\n> 101) \n> 102) a",
        "> 99) a\n> 100) b c\n> 104) \n> 104) a",
    ] {
        assert!(numbered(text, wrong, &want).is_err(), "{wrong:?}");
    }
}

/// S4: the walk goes on below the pair; a first item keeps its start.
#[test]
fn s4_the_walk_goes_on_below_the_pair() {
    let text = "1. a\n5. b\n6. c";
    let want = added(text, 1);
    assert_eq!(numbered(text, "1. a\n5. \n6. b\n7. c", &want), Ok(()));
    assert!(numbered(text, "1. a\n2. \n5. b\n6. c", &want).is_err());
    let text = "5. a";
    let want = added(text, 0);
    assert_eq!(numbered(text, "5. \n6. a", &want), Ok(()));
    assert!(numbered(text, "5. \n5. a", &want).is_err());
}
