//! Where `⇥` and `⇧⇥` write nothing because the judge refuses their batch, and the copies each key
//! parses (list editing spec, D4, D10, Known limits).

use super::tests::{Command, at};
use super::{indent_items, outdent_items};
use crate::list_edit::check::COPIES;
use crate::list_edit::oracle::{Key, Limit, known_limit};
use crate::{ItemEdit, continue_list, parse};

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
    ] {
        COPIES.set(0);
        let edit = command(key)(text, &parse(text), at(caret)..at(caret));
        assert_eq!(edit, Some(ItemEdit::Nothing), "{text:?}");
        assert_eq!(COPIES.get(), 1, "{text:?}: judged no candidate");
        assert_eq!(known_limit(text, caret, key), Some(limit), "{text:?}");
    }
}

/// The Known limits whose predicate P0b dropped, P0a rejecting every candidate they refuse, each on
/// its example: the key judges a candidate and writes nothing.
#[test]
fn each_known_limit_without_a_predicate_refuses() {
    // An empty item above a blank line; a marker `⇧⇥` narrows.
    for (key, text, caret) in [
        (Key::Tab, "- b\n- \n\n  c", 6),
        (Key::ShiftTab, "1. p\n   - a\n   123)     x\n       x", 10),
    ] {
        COPIES.set(0);
        let edit = command(key)(text, &parse(text), at(caret)..at(caret));
        assert_eq!(edit, Some(ItemEdit::Nothing), "{text:?}");
        assert_eq!(COPIES.get(), 1, "{text:?}: judged no candidate");
    }
    // A fallback item whose paragraph goes on; D3 ends the top-level empty item, so the fence past
    // the blank line goes into `a`.
    for (text, caret) in [
        ("para\n* \n    x", 7),
        ("- a\n  * \nlazy", 8),
        ("- a\n- a\n- \n\n  ```\n  x\n  ```", 10),
    ] {
        COPIES.set(0);
        assert_eq!(
            continue_list(text, &parse(text), at(caret)),
            None,
            "{text:?}"
        );
        assert!(COPIES.get() > 0, "{text:?}: judged no candidate");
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
        // Nothing lies past the blank line below the empty item.
        (Key::Tab, "- a\n- \n\n", 6),
        (Key::ShiftTab, "- a\n  - \n\n", 8),
        // The lines the item that reads as text holds stay a quote.
        (Key::Tab, "9. b c\n99. \n    >q\n    >r", 11),
        // An item with a box opens under a paragraph.
        (Key::Tab, "1. [ ] b c\n99. [x] \n    123) [ ] a\n99. a", 19),
        // An item ends the table above it.
        (Key::Tab, "- a\n  | x |\n  | - |\n- ", 22),
        // On a blank line the key moves the line's holder, `c`; `a` alone meets a limit.
        (Key::Tab, "- <div>\n- a\n  - b\n  - c\n\n    more", 24),
    ] {
        let edit = command(key)(text, &parse(text), at(caret)..at(caret));
        assert!(
            matches!(edit, Some(ItemEdit::Edit(_))),
            "{text:?}: {edit:?}"
        );
        assert_eq!(known_limit(text, caret, key), None, "{text:?}");
    }
    // `↩` on a top-level empty item, or fallback item, ends it: nothing lies past the blank line,
    // or no item above takes the line there.
    for (text, caret) in [("- \n", 2), ("y x\n123) \n\n1) [ ] a", 9)] {
        assert!(
            continue_list(text, &parse(text), at(caret)).is_some(),
            "{text:?}"
        );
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
