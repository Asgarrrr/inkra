//! Where `⇥` and `⇧⇥` write nothing because the judge refuses their batch, and the copies each key
//! parses (list editing spec, D4, D10, Known limits).

use super::tests::{Command, at};
use super::{indent_items, outdent_items};
use crate::list_edit::check::COPIES;
use crate::list_edit::oracle::{Key, Limit, known_limit};
use crate::{ItemEdit, parse};

/// The command `key` runs.
fn command(key: Key) -> Command {
    if key == Key::Tab {
        indent_items
    } else {
        outdent_items
    }
}

/// Each `Limit` on its Known limits example: the key judges one candidate and writes nothing, and
/// the oracle names the limit's cause.
#[test]
fn each_known_limit_refuses_with_its_cause_named() {
    for (key, text, caret, limit) in [
        (Key::Tab, "- b\n- \n\n  c", 6, Limit::EmptyAboveBlank),
        (Key::Tab, "1. a\n2. \nz", 8, Limit::EmptyUnderParagraph),
        (
            Key::ShiftTab,
            "1. a\n   - b\n   1) \n      123) c",
            10,
            Limit::EmptyUnderParagraph,
        ),
        (
            Key::ShiftTab,
            "9. a\n   1) \nz",
            8,
            Limit::ParagraphBelowFallback,
        ),
        (
            Key::ShiftTab,
            "- a\n  * \n  - \n    a",
            4,
            Limit::ParagraphBelowFallback,
        ),
        (
            Key::ShiftTab,
            "- a\n  - b\n    > q\n  > r",
            9,
            Limit::QuoteAboveQuote,
        ),
        (Key::Tab, "- a\n- <div>\n- ", 14, Limit::OpenBlockAbove),
        (Key::Tab, "- a\n- ```\n- ", 12, Limit::OpenBlockAbove),
        (Key::Tab, "- <div>\n- \n  - c", 10, Limit::OpenBlockAbove),
        (
            Key::ShiftTab,
            "- p\n  - a\n    ~~~\n  b",
            9,
            Limit::OpenBlockAbove,
        ),
        (
            Key::ShiftTab,
            "- p\n  - a\n\n    | a |\n    | - |\n  b",
            9,
            Limit::OpenBlockAbove,
        ),
        (Key::Tab, "1) a\n123) b\n\n    x", 10, Limit::LineBelowJoins),
        (
            Key::ShiftTab,
            "* p\n  1. a\n     *     x\n    x",
            9,
            Limit::LineBelowJoins,
        ),
        (
            Key::ShiftTab,
            "1. p\n   - a\n   123)     x\n       x",
            10,
            Limit::MarkerNarrows,
        ),
    ] {
        COPIES.set(0);
        let edit = command(key)(text, &parse(text), at(caret)..at(caret));
        assert_eq!(edit, Some(ItemEdit::Nothing), "{text:?}");
        assert_eq!(COPIES.get(), 1, "{text:?}: judged no candidate");
        assert_eq!(known_limit(text, caret, key), Some(limit), "{text:?}");
    }
    for (text, caret) in [("para\n* \n    x", 7), ("- a\n  * \nlazy", 7)] {
        assert_eq!(
            known_limit(text, caret, Key::Enter),
            Some(Limit::ParagraphBelowFallback),
            "{text:?}"
        );
    }
}

/// Each limit reads its cause, not the old text's shape alone: beside each example, a note where
/// the cause is gone commits, and no limit holds.
#[test]
fn a_known_limit_holds_only_where_its_cause_does() {
    for (key, text, caret) in [
        // The moved empty item joins `b`'s list as a sibling: no paragraph is above it.
        (Key::Tab, "- a\n  - b\n- \nz", 12),
        // Nothing goes on below the fallback item's line.
        (Key::ShiftTab, "- a\n  * ", 8),
        // A closing fence ends the block above the moved line.
        (Key::Tab, "- a\n- ```\n  x\n  ```\n- ", 22),
        // A blank line ends the HTML block above.
        (Key::Tab, "- a\n- <div>\n\n- ", 15),
    ] {
        let edit = command(key)(text, &parse(text), at(caret)..at(caret));
        assert!(
            matches!(edit, Some(ItemEdit::Edit(_))),
            "{text:?}: {edit:?}"
        );
        assert_eq!(known_limit(text, caret, key), None, "{text:?}");
    }
}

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
