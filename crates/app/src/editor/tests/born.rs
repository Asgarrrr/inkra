//! A buffer born from a `ParsedText` holds its parse at its first version, and only there.

use std::time::Instant;

use gpui::{Entity, TestAppContext};
use inkra_markdown::{ParsedText, parse};
use inkra_text::Buffer;

use super::at;
use crate::editor::parses;

const TEXT: &str = "# a\n";

fn born(cx: &mut TestAppContext) -> Entity<Buffer> {
    cx.update(|cx| parses::buffer(ParsedText::new(TEXT.into()), cx))
}

fn edit(buffer: &Entity<Buffer>, cx: &mut TestAppContext) {
    buffer.update(cx, |buffer, _| {
        buffer.transact_at(Instant::now(), |txn| txn.insert(at(0), "b\n"));
    });
}

#[gpui::test]
fn a_born_buffer_serves_its_parse_at_its_first_version(cx: &mut TestAppContext) {
    let buffer = born(cx);
    let misses = parses::parse_count();

    let first = cx.update(|cx| parses::parsed(&buffer, cx));

    assert_eq!(
        parses::parse_count() - misses,
        0,
        "the first version missed"
    );
    assert_eq!(*first, parse(TEXT));
}

#[gpui::test]
fn an_edit_before_the_first_read_serves_the_edited_texts_parse(cx: &mut TestAppContext) {
    let buffer = born(cx);
    edit(&buffer, cx);

    let edited = cx.update(|cx| parses::parsed(&buffer, cx));

    assert_eq!(
        *edited,
        parse("b\n# a\n"),
        "the birth parse outlived its version"
    );
}

#[gpui::test]
fn undo_back_to_the_first_version_serves_the_birth_parse(cx: &mut TestAppContext) {
    let buffer = born(cx);
    edit(&buffer, cx);
    buffer.update(cx, |buffer, _| buffer.undo());
    let misses = parses::parse_count();

    let undone = cx.update(|cx| parses::parsed(&buffer, cx));

    assert_eq!(
        parses::parse_count() - misses,
        0,
        "the first version missed"
    );
    assert_eq!(*undone, parse(TEXT));
}
