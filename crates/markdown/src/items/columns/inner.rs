//! A line's inner `>`s as pulldown-cmark's container walk reaches them (list editing spec, D2).

use std::ops::Range;

use super::{Blanks, Indent, Written};

/// A line held by a gutter item, as pulldown-cmark's container walk crosses it from its start to the
/// `>`s of the quotes inside that item's content (list editing spec, D2).
pub(crate) struct InnerWalk {
    line: Range<usize>,
    /// Its leading quotes, `>` or not: a line that shows fewer is lazy and shows no inner `>`.
    quotes: usize,
    /// The end of the innermost marker opening on it.
    marker_end: Option<usize>,
    /// The content indent of that item, or else of the item holding it.
    content: Indent,
    /// The inner quotes open above it, which it continues before it opens any.
    open: usize,
}

impl InnerWalk {
    pub(crate) fn new(
        line: Range<usize>,
        quotes: usize,
        marker_end: Option<usize>,
        content: Indent,
        open: usize,
    ) -> Self {
        Self {
            line,
            quotes,
            marker_end,
            content,
            open,
        }
    }

    /// Its inner `>`s, each with the byte past its blank.
    pub(crate) fn marks<'t>(
        &self,
        text: &'t str,
    ) -> impl Iterator<Item = (usize, usize)> + use<'t> {
        self.walk(text).map(|(at, _, end)| (at, end))
    }

    /// Its first `count` inner `>`s, written next in `written`, anew: each at the columns past the
    /// content it stood at, in spaces, and closed by one space, so they read again at any tab stop.
    /// Text already written past the content counts toward the first.
    pub(crate) fn write(&self, text: &str, count: usize, written: &mut Written) {
        let mut marks = self.walk(text).take(count).peekable();
        let mut target = self.content;
        while let Some((at, before, end)) = marks.next() {
            written.pad_to(Indent(target.0 + before));
            written.push_str(">");
            if end > at + 1 || marks.peek().is_none() {
                written.push_str(" ");
            }
            target = written.indent();
        }
    }

    /// Its inner `>`s, each with the columns of blanks before it and the byte past its blank.
    fn walk<'t>(&self, text: &'t str) -> impl Iterator<Item = (usize, usize, usize)> + use<'t> {
        let (start, open) = (self.line.start, self.open);
        let mut blanks = Blanks::new(&text.as_bytes()[self.line.clone()]);
        let mut found = 0;
        blanks.quotes(self.quotes, |_, _| found += 1);
        let crossed = self.marker_end.map_or(0, |end| blanks.cross(end - start));
        let wanted = self.content.0.saturating_sub(crossed);
        // The walk stops at the first container the line does not continue.
        let held = found == self.quotes && blanks.scan(wanted) == wanted;
        held.then_some(blanks)
            .into_iter()
            .flat_map(move |mut blanks| {
                (0..).map_while(move |count| {
                    let (at, before, _) = blanks.quote(count >= open)?;
                    Some((start + at, before, start + blanks.at))
                })
            })
    }
}
