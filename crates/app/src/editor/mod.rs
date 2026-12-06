pub(crate) mod actions;
mod block_scroll;
mod element;
mod host;
pub(crate) mod layout;
mod motion;
mod mouse;
mod parked;
pub(crate) mod parses;
mod pin;
mod reload;
mod swap;
#[cfg(test)]
mod tests;
mod view_state;
mod viewport;

use std::rc::Rc;

#[cfg(test)]
use gpui::Bounds;
use gpui::{
    App, Context, CursorStyle, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement,
    MouseButton, ParentElement, Pixels, Point, Render, StatefulInteractiveElement, Styled,
    Subscription, TextStyle, Window, div,
};
use inkra_editor::{ParkedSelection, Selection};
use inkra_markdown::{Link, Markdown};
use inkra_text::{Buffer, ByteOffset, Version};

use crate::decorations;
use crate::open::Open;
use crate::settings;
use crate::text_input::{self, Mode, TextInput};
use crate::theme;
use element::TextElement;
use viewport::{Reveal, ScrollTo, Viewport};

pub(crate) use parked::ParkedView;
pub(crate) use view_state::ViewState;
pub(crate) use viewport::TopLine;

/// A link the user asked to follow: ⌘-click or ⌘↵ here, ⌘⇧-click or ⌘⇧↵ in a new tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LinkFollowed {
    pub(crate) link: Link,
    pub(crate) open: Open,
}

impl EventEmitter<LinkFollowed> for EditorView {}

pub(crate) struct EditorView {
    input: TextInput,
    markdown: Rc<Markdown>,
    /// The `Buffer::version()` `markdown` was parsed from (live-preview spec, D10).
    parsed_at: Option<Version>,
    /// An inactive editor's selection, kept as anchors and re-read on every buffer version.
    pinned: Option<ParkedSelection>,
    is_selecting: bool,
    viewport: Viewport,
    /// Where prepaint last put the text: a reused layout can keep an older margin (D13).
    place: Option<element::Place>,
    /// Every layout holds a clone: never replaced, or a drawn layout would read a stale table.
    scrolls: layout::BlockScrolls,
    /// The pointer's gesture, not the note's: `open_buffer` keeps it.
    gesture: block_scroll::Gesture,
    /// Repaints once when a bar's linger ends (code block scroll spec, S3).
    bar_expiry: Option<gpui::Task<()>>,
    /// Held for its `Drop`: losing it stops the view repainting on buffer changes, with
    /// no test failure short of a two-view test, and leaves a reload's caret on the old text.
    _buffer: [Subscription; 2],
}

impl EditorView {
    pub(crate) fn new(buffer: Entity<Buffer>, cx: &mut Context<Self>) -> Self {
        let end = buffer.read(cx).len();
        let subscriptions = Self::watch_buffer(&buffer, cx);
        let viewport = buffer.update(cx, |buffer, _| Viewport::new(buffer));

        let mut view = Self {
            input: TextInput::new(buffer, Selection::at(end), Mode::Multiline, cx),
            markdown: Rc::default(),
            parsed_at: None,
            pinned: None,
            is_selecting: false,
            viewport,
            place: None,
            scrolls: layout::BlockScrolls::default(),
            gesture: block_scroll::Gesture::default(),
            bar_expiry: None,
            _buffer: subscriptions,
        };
        // The buffer outlives the view, so its anchors would only add to the count.
        cx.on_release(|view, cx| view.forget_anchors(cx)).detach();
        view.refresh(cx);
        view
    }

    /// The only gate that may rebind the buffer: through `edit_buffer` instead,
    /// the new note's text would land on the *previous* note's undo stack.
    #[expect(
        clippy::used_underscore_binding,
        reason = "resubscribing is the point of the gate"
    )]
    pub(crate) fn open_buffer(
        &mut self,
        buffer: Entity<Buffer>,
        view: Option<ViewState>,
        cx: &mut Context<Self>,
    ) {
        let view = view.map(|view| view.clipped(buffer.read(cx)));
        // Rebuilt: the old `Subscription`s would observe the closed note.
        self._buffer = Self::watch_buffer(&buffer, cx);
        let (selection, top, scrolls) = view.map_or(
            (Selection::at(ByteOffset::new(0)), None, Vec::new()),
            |view| (view.selection, Some(view.top), view.scrolls),
        );
        // Reset, not compared: versions are per buffer, so two notes can share one.
        self.parsed_at = None;
        let left = std::mem::replace(
            &mut self.viewport,
            buffer.update(cx, |buffer, _| Viewport::new(buffer)),
        );
        self.input
            .buffer()
            .update(cx, |buffer, _| left.forget(buffer));
        // Clears the layout too: a hit test would read the old note's geometry.
        self.swap_view(
            top,
            &scrolls,
            |input, _| input.rebind(buffer, selection),
            cx,
        );
        self.refresh(cx);
    }

    fn watch_buffer(buffer: &Entity<Buffer>, cx: &mut Context<Self>) -> [Subscription; 2] {
        [
            cx.observe(buffer, Self::on_buffer_changed),
            cx.subscribe(buffer, Self::on_buffer_reloaded),
        ]
    }

    fn markdown(&self) -> &Rc<Markdown> {
        &self.markdown
    }

    /// Parses only on a new version; decorations and block scrolls sync always: never in an update.
    fn refresh(&mut self, cx: &mut App) {
        decorations::sync(self.input.buffer(), cx);
        let version = self.input.buffer().read(cx).version();
        if self.parsed_at != Some(version) {
            self.markdown = parses::parsed(self.input.buffer(), cx);
            self.parsed_at = Some(version);
            // An edit places its caret on text not yet parsed: this lands it (task boxes spec, D2).
            let markdown = Rc::clone(&self.markdown);
            self.input
                .set_snap(move |offset, bias| markdown.snap(offset, bias), cx);
            if let Some(pinned) = &self.pinned {
                let peeked = pinned.peek(self.input.buffer().read(cx));
                // Unfocused, so no composition to lose.
                if &peeked != self.input.state().selection() {
                    self.input.reset_state(peeked, cx);
                }
            }
        }
        let dropped = self.scrolls.sync(self.input.buffer().read(cx), |offset| {
            self.is_block_start(offset)
        });
        if !dropped.is_empty() {
            self.input.buffer().update(cx, |buffer, _| {
                for anchor in dropped {
                    buffer.forget(anchor);
                }
            });
        }
    }

    /// Covers writes this view's `edit_buffer` did not make: a reload, another view on the buffer.
    fn on_buffer_changed(&mut self, _: Entity<Buffer>, cx: &mut Context<Self>) {
        self.refresh(cx);
        cx.notify();
    }

    fn reshape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // First: the observer only runs when effects flush, after this reshape.
        self.refresh(cx);
        let Some(last) = self.input.last_layout().cloned() else {
            return;
        };
        let margin = self.place.map_or(last.margin(), |place| place.margin);
        let layout = self.layout_at(last.style(), last.wrap_width(), margin, window, cx);
        if !Rc::ptr_eq(&layout, &last) {
            self.input.set_layout(layout);
        }
    }

    /// The last layout when it still fits these inputs, else a whole-document shape.
    fn layout_at(
        &self,
        style: &TextStyle,
        wrap_width: Option<Pixels>,
        margin: Pixels,
        window: &mut Window,
        cx: &App,
    ) -> Rc<layout::DocumentLayout> {
        let state = self.input.state();
        let (selection, marked) = (state.selection().range(), state.marked_range());
        let inputs = layout::LayoutInputs {
            buffer: self.input.buffer().read(cx),
            markdown: self.markdown(),
            selection: &selection,
            marked: marked.as_ref(),
            style,
            wrap_width,
            margin,
            code_block_wrap: settings::code_block_wrap(cx),
            theme: theme::current(cx),
            scrolls: &self.scrolls,
            decorations: decorations::drawn(self.input.buffer(), cx),
        };
        let previous = self.input.last_layout();
        match previous.filter(|layout| layout.is_shaped_from(&inputs)) {
            Some(last) => Rc::clone(last),
            None => Rc::new(layout::shape_document(
                &inputs,
                previous.map(Rc::as_ref),
                window,
            )),
        }
    }

    pub(crate) fn cursor(&self) -> ByteOffset {
        self.input.cursor()
    }

    pub(crate) fn caret_point(&self) -> Option<Point<Pixels>> {
        self.input.caret_point()
    }

    /// Seals the undo group even with no edit, so typing on both sides of a tab switch undoes in two steps.
    pub(crate) fn capture(&self, cx: &mut App) -> ViewState {
        // `update`, never `as_mut`: a lease notifies on drop, which schedules an autosave.
        self.input
            .buffer()
            .update(cx, |buffer, _| buffer.finalize_transaction());
        self.view_state(cx)
    }

    /// A view back onto the bound buffer: no resubscribe and no reparse, unlike `open_buffer`.
    pub(crate) fn restore(&mut self, view: ViewState, cx: &mut Context<Self>) {
        let ViewState {
            selection,
            top,
            scrolls,
        } = view.clipped(self.input.buffer().read(cx));
        self.input
            .buffer()
            .update(cx, |buffer, _| self.viewport.reset(buffer));
        self.swap_view(
            Some(top),
            &scrolls,
            |input, cx| input.reset_state(selection, cx),
            cx,
        );
    }

    /// Reads a waiting scroll request before the drawn frame, so two switches in one frame keep it.
    pub(crate) fn view_state(&self, cx: &App) -> ViewState {
        ViewState {
            selection: self.input.state().selection().clone(),
            top: self.viewport.capture(
                self.input.buffer().read(cx),
                self.cursor(),
                self.input.last_layout().map(Rc::as_ref),
            ),
            scrolls: self.scrolls.entries(),
        }
    }

    /// The page, then the caret's block, both in the next prepaint (first-frame spec, D5).
    fn reveal_cursor(&mut self, how: Reveal) {
        self.viewport.request(ScrollTo::Cursor(how));
    }
}

#[cfg(test)]
impl EditorView {
    pub(crate) fn buffer(&self) -> &Entity<Buffer> {
        self.input.buffer()
    }

    pub(crate) fn parsed_at(&self) -> Option<Version> {
        self.parsed_at
    }

    pub(crate) fn selected(&self) -> std::ops::Range<ByteOffset> {
        self.input.state().selection().range()
    }

    fn spans(&self) -> &[inkra_markdown::Span] {
        &self.markdown.spans
    }

    pub(crate) fn text_bounds(&self) -> Option<Bounds<Pixels>> {
        self.input.last_bounds()
    }

    fn drawn_layout(&self) -> &layout::DocumentLayout {
        self.drawn_layout_rc()
    }

    fn drawn_layout_rc(&self) -> &Rc<layout::DocumentLayout> {
        let Some(layout) = self.input.last_layout() else {
            panic!("the editor has not been drawn");
        };
        layout
    }

    /// Scrolls so the row holding `offset` starts at the viewport's top, over any waiting request;
    /// takes effect at the next draw.
    pub(crate) fn scroll_to_top(&mut self, offset: ByteOffset, cx: &mut Context<Self>) {
        let layout = Rc::clone(self.drawn_layout_rc());
        let buffer = self.input.buffer().clone();
        buffer.update(cx, |buffer, _| {
            self.viewport.scroll_row_to_top(&layout, offset, buffer);
        });
        cx.notify();
    }

    /// The live top's `y` in the last layout: `geometry`'s `top`.
    pub(crate) fn top_y(&self, cx: &App) -> Pixels {
        self.viewport
            .top_y(self.drawn_layout(), self.input.buffer().read(cx))
    }

    /// The offset at the viewport's top-left, read from the last layout.
    pub(crate) fn offset_at_top(&self, cx: &App) -> ByteOffset {
        self.viewport
            .offset_at_top(self.drawn_layout(), self.input.buffer().read(cx))
    }

    pub(crate) fn row_count(&self) -> usize {
        self.drawn_layout().row_count()
    }

    /// Whether the caret's whole row lies inside the viewport, read from the last layout. Every
    /// test window ends with the editor, so its viewport ends at the window's bottom.
    pub(crate) fn caret_in_view(&self, window: &Window, cx: &App) -> bool {
        let Some(bounds) = self.input.last_bounds() else {
            panic!("the editor has not been drawn");
        };
        let viewport_top = bounds.top() + self.top_y(cx);
        self.viewport.shows_row(
            self.drawn_layout(),
            self.input.buffer().read(cx),
            self.cursor(),
            window.viewport_size().height - viewport_top,
        )
    }
}

impl Drop for EditorView {
    fn drop(&mut self) {
        debug_assert!(
            self.pinned.is_none() || std::thread::panicking(),
            "an EditorView dropped while pinned leaks its anchors"
        );
        debug_assert!(
            self.scrolls.is_empty() || std::thread::panicking(),
            "an EditorView dropped with block scrolls leaks their anchors"
        );
    }
}

impl Focusable for EditorView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.input.focus_handle().clone()
    }
}

impl Render for EditorView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl gpui::IntoElement {
        // Installing, switching or listening to a decoration layer notifies no buffer: the draw syncs it.
        self.refresh(cx);
        let colors = theme::current(cx).colors;
        actions::on_actions(text_input::on_actions(div(), cx), cx)
            .id("editor")
            .key_context(TextInput::key_context(text_input::EDITOR_CONTEXT))
            .role(gpui::Role::MultilineTextInput)
            .aria_label("Document")
            .track_focus(self.input.focus_handle())
            .cursor(CursorStyle::IBeam)
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .flex()
            .flex_col()
            .items_center()
            .size_full()
            // The mask the text paints in: the element scrolls it, the `div` never does.
            .overflow_y_hidden()
            .bg(colors.editor_background)
            .text_color(colors.md_text)
            .text_size(theme::BODY_TEXT_SIZE)
            .line_height(theme::BODY_LINE_HEIGHT)
            .px(theme::EDITOR_PADDING)
            .child(TextElement {
                editor: cx.entity(),
            })
    }
}
