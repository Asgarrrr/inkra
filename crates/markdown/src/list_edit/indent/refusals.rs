//! Where `⇥` and `⇧⇥` write nothing because the judge refuses their batch, and the copies each key
//! parses (list editing spec, D4, D10, Known limits).

use super::tests::{Command, at};
use super::{indent_items, outdent_items};
use crate::list_edit::check::COPIES;
use crate::{ItemEdit, parse};

/// The whole batch is one candidate, which the judge refuses: nothing is written (Known limits).
#[test]
fn a_refused_batch_writes_nothing() {
    for (command, text, caret) in [
        // The adopted `c` stays past the blank line, outside the empty item.
        (outdent_items as Command, "- a\n  - x\n  - \n\n  - c", 14),
        // The fallback item is the innermost marker, the `-`; at the top level the `2.` opens an
        // item too, which the plan does not mean (D8-N), so `↩` refuses it as well.
        (outdent_items, "- a\n  2. - ", 11),
        // `1.` narrows the content column, so the quote below joins the item.
        (indent_items, "1. a\n10. a\n   >    > - a", 5),
        // Spaces before a tab widen it: the nested quote becomes code.
        (indent_items, "- a\n- a\n \t>  \t>", 4),
        // The lazy fence lines open a fence that ends the inner item.
        (
            indent_items,
            "> 1) a\n> 123) a\n>     ```\n>     x\n>     ```\n>      - a",
            7,
        ),
        (
            outdent_items,
            "  > - - a\n  > 2. a\n\t>    - > q\n>\t\t>  \t-",
            31,
        ),
    ] {
        COPIES.set(0);
        let edit = command(text, &parse(text), at(caret)..at(caret));
        assert_eq!(edit, Some(ItemEdit::Nothing), "{text:?}");
        assert_eq!(COPIES.get(), 1, "{text:?}: judged no candidate");
    }
}

/// A key that moves something parses its one candidate; one that moves nothing parses none.
#[test]
fn tab_and_shift_tab_parse_one_copy_when_they_move_and_none_otherwise() {
    for (command, text, caret, moves) in [
        (indent_items as Command, "- a\n- b", 7, true),
        (outdent_items, "- a\n  - b", 9, true),
        (indent_items, "- a", 3, false),
        (outdent_items, "- a", 3, false),
    ] {
        COPIES.set(0);
        let edit = command(text, &parse(text), at(caret)..at(caret));
        assert_eq!(
            matches!(edit, Some(ItemEdit::Edit(_))),
            moves,
            "{text:?}: {edit:?}"
        );
        assert_eq!(COPIES.get(), usize::from(moves), "{text:?}");
    }
}
