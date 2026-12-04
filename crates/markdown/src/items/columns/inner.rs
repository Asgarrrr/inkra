//! A line's inner `>`s as pulldown-cmark's container walk reaches them (list editing spec, D2).

use std::ops::Range;

use super::{Blanks, Indent, Written};

/// A line held by a gutter item, as pulldown-cmark's container walk crosses it from its start to the
/// `>`s of the quotes inside that item's content (list editing spec, D2), walked once.
pub(crate) struct InnerWalk {
    /// The content indent of that item, or else of the item holding it.
    content: Indent,
    /// Its inner `>`s, each with the columns of blanks before it and the byte past its blank.
    marks: Vec<(usize, usize, usize)>,
}

impl InnerWalk {
    /// The walk over `line`, whose leading quotes are `quotes`, `>` or not: a line that shows fewer
    /// is lazy and shows no inner `>`. `marker_end` ends the innermost marker opening on it; `open`
    /// counts the inner quotes open above it, which it continues before it opens any.
    pub(crate) fn new(
        text: &str,
        line: Range<usize>,
        quotes: usize,
        marker_end: Option<usize>,
        content: Indent,
        open: usize,
    ) -> Self {
        let start = line.start;
        let mut blanks = Blanks::new(&text.as_bytes()[line]);
        let mut found = 0;
        blanks.quotes(quotes, |_, _| found += 1);
        let crossed = marker_end.map_or(0, |end| blanks.cross(end - start));
        let wanted = content.0.saturating_sub(crossed);
        // The walk stops at the first container the line does not continue.
        let held = found == quotes && blanks.scan(wanted) == wanted;
        let marks = held
            .then_some(blanks)
            .into_iter()
            .flat_map(|mut blanks| {
                (0..).map_while(move |count| {
                    let (at, before, _) = blanks.quote(count >= open)?;
                    Some((start + at, before, start + blanks.at))
                })
            })
            .collect();
        Self { content, marks }
    }

    /// Its inner `>`s, each with the byte past its blank.
    pub(crate) fn marks(&self) -> impl DoubleEndedIterator<Item = (usize, usize)> + '_ {
        self.marks.iter().map(|&(at, _, end)| (at, end))
    }

    /// Its first `count` inner `>`s, written next in `written`, anew: each at the columns past the
    /// content it stood at, in spaces, and closed by one space, so they read again at any tab stop.
    /// Text already written past the content counts toward the first.
    pub(crate) fn write(&self, count: usize, written: &mut Written) {
        let mut marks = self.marks.iter().take(count).peekable();
        let mut target = self.content;
        while let Some(&(at, before, end)) = marks.next() {
            written.pad_to(Indent(target.0 + before));
            written.push_str(">");
            if end > at + 1 || marks.peek().is_none() {
                written.push_str(" ");
            }
            target = written.indent();
        }
    }
}
