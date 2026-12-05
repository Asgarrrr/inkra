//! A note typed into, as the editor sees it, for `benches/layout.rs` (incremental layout spec, D11).

use std::rc::Rc;

use gpui::{TextStyle, Window, px};
use inkra_editor::{HeardLayer, RevisionLog};
use inkra_highlight::{Batch, batch, lex_pending};
use inkra_markdown::{Markdown, parse};
use inkra_text::{Buffer, ByteOffset};

use crate::decorations::{Drawn, MarkStyle};
use crate::editor::layout::{BlockScrolls, DocumentLayout, LayoutInputs, shape_document};
use crate::highlighting::styled;
use crate::theme::builtin;

/// A note with its layout shaped, its code blocks coloured or not, and a caret that types or moves.
pub struct Typing {
    buffer: Buffer,
    markdown: Rc<Markdown>,
    /// Empty and never published to without colours.
    syntax: [HeardLayer<MarkStyle>; 1],
    /// Bumped when the colours move, as `decorations::sync` and `publish` bump it.
    log: RevisionLog,
    colours: bool,
    style: TextStyle,
    scrolls: BlockScrolls,
    caret: ByteOffset,
    layout: Option<DocumentLayout>,
    /// The layout the last `shape` replaced, dropped by the next `keystroke`, `move_caret` or
    /// `unbind`, outside the timing.
    retired: Option<DocumentLayout>,
}

impl Typing {
    /// Shapes `text` from scratch, its blocks lexed when `colours`, with the caret at byte `caret`.
    ///
    /// # Panics
    ///
    /// If `caret` is past the end of `text` or not on a char boundary, or with `colours`, if a code
    /// block gets no colour, as one over `BLOCK_LIMIT` does: its cases would measure nothing.
    #[must_use]
    pub fn new(text: String, caret: usize, colours: bool, window: &mut Window) -> Self {
        let buffer = Buffer::new(text);
        let markdown = Rc::new(parse(buffer.text()));
        let mut syntax = [HeardLayer::new(buffer.edit_mark())];
        if colours {
            let Batch {
                mut lexed, pending, ..
            } = batch(buffer.text(), &markdown, &[], None);
            lexed.extend(lex_pending(buffer.text(), &markdown, &pending));
            syntax[0].land(&buffer, lexed.into_iter().map(styled).collect());
            for block in &markdown.code_blocks {
                let mut marks = syntax[0].layer().marks_in(block.range.clone());
                assert!(
                    marks.next().is_some(),
                    "no colour in block {:?}",
                    block.range
                );
            }
        }
        let mut typing = Self {
            buffer,
            markdown,
            syntax,
            log: RevisionLog::new(),
            colours,
            style: window.text_style(),
            scrolls: BlockScrolls::default(),
            caret: ByteOffset::new(caret),
            layout: None,
            retired: None,
        };
        typing.shape(window);
        typing
    }

    /// Types `key` at the caret, then parses, and recolours when `colours` as the syntax listener does
    /// on the main thread, with each pending block lexed and landed in the same publish, as if its
    /// background task had landed before the frame.
    pub fn keystroke(&mut self, key: &str) {
        self.retired = None;
        let caret = self.caret;
        self.buffer.transact(|txn| txn.insert(caret, key));
        self.caret = caret + key.len();
        self.markdown = Rc::new(parse(self.buffer.text()));
        if !self.colours {
            return;
        }
        let [syntax] = &mut self.syntax;
        if let Some(moved) = syntax.catch_up(&self.buffer) {
            self.log.bump(self.log.revision() + 1, moved);
        }
        let held: Vec<_> = syntax.layer().chunks().collect();
        let (text, dirty) = (self.buffer.text(), Some(caret..self.caret));
        let Batch {
            clear,
            mut lexed,
            pending,
        } = batch(text, &self.markdown, &held, dirty);
        lexed.extend(lex_pending(text, &self.markdown, &pending));
        let lexed: Vec<_> = lexed.into_iter().map(styled).collect();
        let at = self.buffer.edit_mark();
        if let Some(moved) = syntax.publish(&self.buffer, clear, lexed, at) {
            self.log.bump(self.log.revision() + 1, moved);
        }
    }

    /// Moves the caret to byte `caret`, as a click does, and returns the byte it left. The text, the
    /// parse and the colours stay.
    pub fn move_caret(&mut self, caret: usize) -> usize {
        self.retired = None;
        std::mem::replace(&mut self.caret, ByteOffset::new(caret)).get()
    }

    /// Drops the layout and the one it replaced, as binding the note to a view does, so the next
    /// `shape` starts from scratch: gpui keeps a shaped line cached while anything holds it.
    pub fn unbind(&mut self) {
        (self.layout, self.retired) = (None, None);
    }

    /// Lays the note out from the previous layout, as a keystroke's frame does; from scratch at first
    /// and after `unbind`.
    pub fn shape(&mut self, window: &mut Window) {
        let next = self.shape_from(self.layout.as_ref(), window);
        if let Some(previous) = self.layout.replace(next) {
            self.retired = Some(previous);
        }
    }

    fn shape_from(&self, previous: Option<&DocumentLayout>, window: &mut Window) -> DocumentLayout {
        let selection = self.caret..self.caret;
        let decorations = Drawn::for_tests(&self.syntax, &self.log, self.buffer.edit_mark());
        let inputs = LayoutInputs {
            buffer: &self.buffer,
            markdown: &self.markdown,
            selection: &selection,
            marked: None,
            style: &self.style,
            wrap_width: Some(px(700.)),
            margin: px(76.),
            code_block_wrap: false,
            theme: builtin::dark(),
            scrolls: &self.scrolls,
            decorations,
        };
        shape_document(&inputs, previous, window)
    }
}
