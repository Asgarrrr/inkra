//! What `⌘L` and the list commands read of the parse: where items, quotes and leaf blocks open,
//! and the lines `⌘L` skips (task boxes spec, D1, D6; list editing spec, D1, D10).

use std::ops::Range;

use inkra_text::ByteOffset;
use pulldown_cmark::{Event, Parser, RefDefs, Tag, TagEnd};

use crate::cmark::options;
use crate::items::{marker_start, tab_phase};
use crate::parse::without_line_ending;
use crate::spans::{line_end, line_start, to_offsets};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Structure {
    /// Each list item, in document order.
    pub(crate) items: Vec<Item>,
    /// Each block quote, from where pulldown-cmark starts its range to its end without its last
    /// line ending, in document order.
    pub(crate) quotes: Vec<Range<ByteOffset>>,
    /// Each code block, front matter, table, HTML block and ATX heading, from its first line's
    /// start to its last line's end, and each line holding a task with no box. Sorted; none holds
    /// another.
    pub(crate) skipped: Vec<Range<ByteOffset>>,
    /// Each leaf block, in document order, disjoint (list editing spec, D10).
    pub(crate) leaves: Vec<Leaf>,
    /// Each front matter's start, in document order: pulldown-cmark opens one at any block start
    /// when a closing line follows, however far below (D10).
    pub(crate) front_matter: Vec<ByteOffset>,
}

/// A leaf block: the block that holds a line's text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Leaf {
    /// From its first text byte to its last line's end, without its line ending.
    pub(crate) range: Range<ByteOffset>,
    pub(crate) kind: LeafKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LeafKind {
    Paragraph,
    Heading,
    Code,
    Html,
    Table,
    Rule,
    Definition,
    FrontMatter,
}

/// A list item as the list commands read it (list editing spec, D1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Item {
    /// Its marker, the bullet or the first digit.
    pub(crate) marker: ByteOffset,
    /// Its range's end without its last line ending: its block holds the lines that start before
    /// it.
    pub(crate) end: ByteOffset,
    /// Its parent item's index in `Structure::items`, as `u32` to keep `Item` at 32 bytes.
    parent: Option<u32>,
    /// Its list's index, as `u32` for the same reason.
    list: u32,
}

impl Item {
    /// Its parent item's index in `Structure::items`; `None` for a top-level item.
    #[must_use]
    pub(crate) fn parent(&self) -> Option<usize> {
        self.parent.map(|parent| parent as usize)
    }

    /// Its list: the index of its `Start(List)` among the note's lists, in document order.
    #[must_use]
    pub(crate) fn list(&self) -> usize {
        self.list as usize
    }
}

/// An item or a list the walk is inside: its index, and its range's end.
struct Open {
    index: u32,
    end: usize,
}

/// Fills a `Structure` from the parse's events, one call per element it opens.
#[derive(Default)]
pub(crate) struct Collector {
    structure: Structure,
    /// The open items, innermost last.
    items: Vec<Open>,
    /// The open lists, innermost last.
    lists: Vec<Open>,
    /// The lists opened so far.
    opened: u32,
    /// The leaf blocks open: inline content in none is a tight item's paragraph.
    in_leaf: usize,
    /// Whether inline content extends the last leaf, a tight item's paragraph.
    tight: bool,
    /// Each link reference definition, which `finish` merges into `leaves`.
    definitions: Vec<Range<usize>>,
}

impl Collector {
    pub(crate) fn new(text: &str, definitions: &RefDefs<'_>) -> Self {
        Self {
            definitions: definitions
                .iter()
                .map(|(_, definition)| without_line_ending(text, &definition.span))
                .collect(),
            ..Self::default()
        }
    }

    /// Called with every event, in order. Returns the index in `Structure::items` of the item the
    /// event opens.
    #[inline]
    pub(crate) fn event(
        &mut self,
        text: &str,
        event: &Event<'_>,
        range: &Range<usize>,
    ) -> Option<usize> {
        match event {
            Event::Start(tag) if !is_inline(tag.to_end()) => {
                self.tight = false;
                self.in_leaf += usize::from(is_leaf(tag.to_end()));
                return self.start(text, tag, range);
            }
            Event::End(tag) if !is_inline(*tag) => {
                self.tight = false;
                self.in_leaf -= usize::from(is_leaf(*tag));
            }
            Event::Rule => {
                self.tight = false;
                self.leaf(text, range, LeafKind::Rule);
            }
            Event::Html(_) | Event::TaskListMarker(_) => self.tight = false,
            // Inline content in a leaf block is that block's.
            _ if self.in_leaf > 0 => {}
            _ => self.tight_paragraph(text, range),
        }
        None
    }

    /// Inline content outside every leaf block is a tight item's paragraph, which pulldown-cmark
    /// opens with no event.
    fn tight_paragraph(&mut self, text: &str, range: &Range<usize>) {
        let range = without_line_ending(text, range);
        // To its line's end, trailing blanks included, as a loose paragraph's range runs.
        let end = ByteOffset::new(line_end(text, range.end));
        match self.structure.leaves.last_mut() {
            Some(last) if self.tight => last.range.end = last.range.end.max(end),
            _ => {
                // Past its line's blanks, as a loose one's: no event holds an escape's backslash.
                let start = text[..range.start]
                    .rfind([' ', '\t', '\n'])
                    .map_or(0, |at| at + 1);
                self.structure.leaves.push(Leaf {
                    range: ByteOffset::new(start)..end,
                    kind: LeafKind::Paragraph,
                });
                self.tight = true;
            }
        }
    }

    fn leaf(&mut self, text: &str, range: &Range<usize>, kind: LeafKind) {
        let range = to_offsets(without_line_ending(text, range));
        self.structure.leaves.push(Leaf { range, kind });
    }

    fn start(&mut self, text: &str, tag: &Tag<'_>, range: &Range<usize>) -> Option<usize> {
        if let Some(kind) = leaf_kind(tag) {
            self.leaf(text, range, kind);
        }
        match tag {
            // A range can start on the line before; its marker cannot.
            Tag::List(_) => {
                close(&mut self.lists, marker_start(text, range.start));
                self.lists.push(Open {
                    index: self.opened,
                    end: range.end,
                });
                self.opened += 1;
            }
            Tag::Item => {
                let marker = marker_start(text, range.start);
                close(&mut self.items, marker);
                close(&mut self.lists, marker);
                let at = self.structure.items.len();
                #[expect(
                    clippy::expect_used,
                    reason = "every item but the last takes two bytes: 2^32 items need 8 GiB"
                )]
                let index = u32::try_from(at).expect("a note holds fewer than 2^32 items");
                self.structure.items.push(Item {
                    marker: ByteOffset::new(marker),
                    end: ByteOffset::new(without_line_ending(text, range).end),
                    parent: self.items.last().map(|open| open.index),
                    list: self.lists.last().map_or(0, |open| open.index),
                });
                self.items.push(Open {
                    index,
                    end: range.end,
                });
                return Some(at);
            }
            Tag::BlockQuote(_) => {
                self.structure
                    .quotes
                    .push(to_offsets(without_line_ending(text, range)));
            }
            Tag::MetadataBlock(_) => {
                self.structure
                    .front_matter
                    .push(ByteOffset::new(range.start));
                self.skip(text, range);
            }
            Tag::CodeBlock(_) | Tag::Table(_) | Tag::HtmlBlock => {
                self.skip(text, range);
            }
            // A setext heading's range holds its underline's line too.
            Tag::Heading { .. } if !text[without_line_ending(text, range)].contains('\n') => {
                self.skip(text, range);
            }
            _ => {}
        }
        None
    }

    /// Each item so far, in document order.
    pub(crate) fn items(&self) -> &[Item] {
        &self.structure.items
    }

    /// The structure, with `unboxed`, the lines holding a task with no box, merged into `skipped`,
    /// and each link reference definition into `leaves`.
    pub(crate) fn finish(self, unboxed: Vec<Range<usize>>) -> Structure {
        let mut structure = self.structure;
        structure
            .skipped
            .extend(unboxed.into_iter().map(to_offsets));
        // Two sorted runs: the stable sort merges them in linear time.
        structure.skipped.sort_by_key(|range| range.start);
        debug_assert!(
            structure.skipped.is_sorted_by(|a, b| a.end < b.start),
            "a skipped range holds another"
        );
        if !self.definitions.is_empty() {
            structure
                .leaves
                .extend(self.definitions.into_iter().map(|range| Leaf {
                    range: to_offsets(range),
                    kind: LeafKind::Definition,
                }));
            structure.leaves.sort_by_key(|leaf| leaf.range.start);
        }
        debug_assert!(
            structure
                .leaves
                .is_sorted_by(|a, b| a.range.end <= b.range.start),
            "two leaves overlap"
        );
        structure
    }

    fn skip(&mut self, text: &str, range: &Range<usize>) {
        let start = line_start(text, range.start);
        let end = without_line_ending(text, range).end;
        self.structure.skipped.push(to_offsets(start..end));
    }
}

/// A line where no item opens, read alone from `from` by one pass. Its text follows its columns
/// before `from` mod 4 in spaces, so its tabs stop as in the line and the pad opens no code (D6).
pub(crate) struct Fallback {
    /// The pad, the line's text from `from`, and a newline.
    pub(crate) piece: String,
    /// The innermost item's marker in `piece`.
    pub(crate) marker: usize,
    /// The quotes the pass opens.
    pub(crate) quotes: usize,
    from: usize,
    pad: usize,
}

impl Fallback {
    /// The pass over `line` from `from`; `None` when it opens no item.
    pub(crate) fn read(text: &str, line: &Range<usize>, from: usize) -> Option<Self> {
        #[cfg(test)]
        FALLBACKS.set(FALLBACKS.get() + 1);
        let pad = tab_phase(&text.as_bytes()[line.start..from]);
        let piece = format!("{:pad$}{}\n", "", &text[from..line.end]);
        let (marker, quotes) = innermost_item(&piece)?;
        Some(Self {
            piece,
            marker,
            quotes,
            from,
            pad,
        })
    }

    /// `at`, an offset in `piece` past its pad, in the text.
    pub(crate) fn in_text(&self, at: usize) -> usize {
        self.from + at - self.pad
    }
}

/// The marker of the innermost item one pass reads in `text`, a single line, as `parse` reads it,
/// and the quotes it reads: `text` ends with a newline.
fn innermost_item(text: &str) -> Option<(usize, usize)> {
    let mut collector = Collector::default();
    for (event, range) in Parser::new_ext(text, options()).into_offset_iter() {
        if let Event::Start(tag) = &event {
            collector.start(text, tag, &range);
        }
    }
    let structure = collector.structure;
    let marker = structure.items.last()?.marker.get();
    Some((marker, structure.quotes.len()))
}

/// The kind of leaf block a tag opens; `None` for a container or an inline element.
fn leaf_kind(tag: &Tag<'_>) -> Option<LeafKind> {
    Some(match tag {
        Tag::Paragraph => LeafKind::Paragraph,
        Tag::Heading { .. } => LeafKind::Heading,
        Tag::CodeBlock(_) => LeafKind::Code,
        Tag::HtmlBlock => LeafKind::Html,
        Tag::Table(_) => LeafKind::Table,
        Tag::MetadataBlock(_) => LeafKind::FrontMatter,
        _ => return None,
    })
}

/// Whether a tag is an inline element's.
fn is_inline(tag: TagEnd) -> bool {
    matches!(
        tag,
        TagEnd::Emphasis
            | TagEnd::Strong
            | TagEnd::Strikethrough
            | TagEnd::Superscript
            | TagEnd::Subscript
            | TagEnd::Link
            | TagEnd::Image
    )
}

/// Whether a block holds content of its own, as a container does not.
fn is_leaf(tag: TagEnd) -> bool {
    !matches!(tag, TagEnd::List(_) | TagEnd::Item | TagEnd::BlockQuote(_))
}

/// Drops the open elements that end at or before `at`.
fn close(open: &mut Vec<Open>, at: usize) {
    while open.last().is_some_and(|open| open.end <= at) {
        open.pop();
    }
}

#[cfg(test)]
thread_local! {
    /// The fallback passes run, for the tests that bound them to one per command.
    pub(crate) static FALLBACKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
mod tests;
