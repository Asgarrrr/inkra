//! A `ParsedText` holds its text and that text's parse, and hands both over whole.

use proptest::prelude::*;

use crate::{ParsedText, parse};

#[test]
fn a_parsed_text_holds_its_text_and_that_texts_parse() {
    let text = "# a\n\n**b** `c`\n";

    let parsed = ParsedText::new(text.to_owned());

    assert_eq!((parsed.text(), parsed.markdown()), (text, &parse(text)));
    assert_eq!(parsed.into_parts(), (text.to_owned(), parse(text)));
}

fn holds_its_texts_parse(text: &str) {
    let parsed = ParsedText::new(text.to_owned());
    assert_eq!(parsed.text(), text);
    assert_eq!(parsed.markdown(), &parse(text), "{text:?}");
}

/// Texts whose trailing blanks change their parse.
#[test]
fn a_parsed_text_parses_its_trailing_blanks() {
    for text in ["```rust\nfn a\n\n\n", "- a\n- b\n\n\n", "text  \n"] {
        holds_its_texts_parse(text);
    }
}

proptest! {
    #[test]
    fn a_parsed_text_holds_the_parse_of_any_text(text in any::<String>()) {
        holds_its_texts_parse(&text);
    }

    #[test]
    fn a_parsed_text_holds_the_parse_of_markup_ending_in_blanks(
        text in "([a-z*`#>-]{0,8}[ \n]{0,3}){0,8}"
    ) {
        holds_its_texts_parse(&text);
    }
}
