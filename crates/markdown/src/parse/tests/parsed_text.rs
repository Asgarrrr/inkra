//! A `ParsedText` holds its text and that text's parse, and hands both over whole.

use crate::{ParsedText, parse};

#[test]
fn a_parsed_text_holds_its_text_and_that_texts_parse() {
    let text = "# a\n\n**b** `c`\n";

    let parsed = ParsedText::new(text.to_owned());

    assert_eq!((parsed.text(), parsed.markdown()), (text, &parse(text)));
    assert_eq!(parsed.into_parts(), (text.to_owned(), parse(text)));
}
