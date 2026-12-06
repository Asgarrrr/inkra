//! The editing actions every host shares, bound once in `TextInput` (keymap.rs).

use gpui::{Context, Div, InteractiveElement, Window, actions};
use inkra_editor::{EditorState, LogicalMovement};
use inkra_text::{Bias, Buffer, ByteOffset, Diff};

use super::{InputHost, Markup};

actions!(
    text_input,
    [
        Backspace,
        Delete,
        Left,
        Right,
        SelectLeft,
        SelectRight,
        Home,
        End,
        LineStart,
        LineEnd,
        SelectAll,
    ]
);

/// Every shared handler, on the host's root div. A host adds its own after.
pub(crate) fn on_actions<V: InputHost>(div: Div, cx: &mut Context<V>) -> Div {
    div.on_action(cx.listener(|view: &mut V, _: &Backspace, window, cx| {
        backspace(view, window, cx);
    }))
    .on_action(cx.listener(|view: &mut V, _: &Delete, window, cx| {
        view.edit_buffer(window, cx, |state, buffer, now| {
            state.delete(buffer, now);
        });
    }))
    .on_action(cx.listener(|view: &mut V, _: &Left, window, cx| {
        move_by(view, LogicalMovement::Left, false, window, cx);
    }))
    .on_action(cx.listener(|view: &mut V, _: &Right, window, cx| {
        move_by(view, LogicalMovement::Right, false, window, cx);
    }))
    .on_action(cx.listener(|view: &mut V, _: &SelectLeft, window, cx| {
        move_by(view, LogicalMovement::Left, true, window, cx);
    }))
    .on_action(cx.listener(|view: &mut V, _: &SelectRight, window, cx| {
        move_by(view, LogicalMovement::Right, true, window, cx);
    }))
    .on_action(cx.listener(|view: &mut V, _: &Home, window, cx| {
        to_row_edge(view, RowEdge::Start, window, cx);
    }))
    .on_action(cx.listener(|view: &mut V, _: &End, window, cx| {
        to_row_edge(view, RowEdge::End, window, cx);
    }))
    .on_action(cx.listener(|view: &mut V, _: &LineStart, window, cx| {
        move_by(view, LogicalMovement::LineStart, false, window, cx);
    }))
    .on_action(cx.listener(|view: &mut V, _: &LineEnd, window, cx| {
        move_by(view, LogicalMovement::LineEnd, false, window, cx);
    }))
    .on_action(cx.listener(|view: &mut V, _: &SelectAll, window, cx| {
        view.move_cursor(window, cx, EditorState::select_all);
    }))
}

/// The host's list edit when it has one, else a grapheme (list editing spec, D5). A stale parse
/// takes no lease, as `newline` does (D9).
pub(crate) fn backspace<V: InputHost>(view: &mut V, window: &mut Window, cx: &mut Context<V>) {
    match view.backspace_markup(cx) {
        Markup::Plain => view.edit_buffer(window, cx, |state, buffer, now| {
            state.backspace(buffer, now);
        }),
        Markup::Stale => {}
        Markup::Edit { diff, caret } => view.edit_buffer(window, cx, |state, buffer, _| {
            land(state, buffer, &diff, caret);
        }),
    }
}

/// A list edit's `diff` as one step, then its `caret`, an offset before the diff (D9).
pub(crate) fn land(state: &mut EditorState, buffer: &mut Buffer, diff: &Diff, caret: ByteOffset) {
    if state.apply_diff(buffer, diff) {
        state.move_to(buffer, diff.map(caret, Bias::Right), false);
    }
}

fn move_by<V: InputHost>(
    view: &mut V,
    movement: LogicalMovement,
    extend: bool,
    window: &mut Window,
    cx: &mut Context<V>,
) {
    view.move_cursor(window, cx, |state, buffer| {
        state.move_(buffer, movement, extend);
    });
}

#[derive(Clone, Copy)]
enum RowEdge {
    Start,
    End,
}

/// The edge of the caret's visual row, as Zed's `stop_at_soft_wraps`; nothing before the first paint.
fn to_row_edge<V: InputHost>(
    view: &mut V,
    edge: RowEdge,
    window: &mut Window,
    cx: &mut Context<V>,
) {
    let input = view.input();
    let Some(layout) = input.last_layout() else {
        return;
    };
    let row = layout.row_bounds(layout.row_for_offset(input.cursor()));
    let target = match edge {
        RowEdge::Start => *row.start(),
        RowEdge::End => *row.end(),
    };
    view.move_cursor(window, cx, |state, buffer| {
        state.move_to(buffer, target, false);
    });
}
