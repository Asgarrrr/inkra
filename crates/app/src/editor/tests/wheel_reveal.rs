//! A wheel and a reveal in one frame compose: the page scrolls, then the reveal corrects from the
//! scrolled top (first-frame spec, D5). Each test dispatches both events in one update, so no
//! frame lands between them.

use gpui::{
    InputEvent, Keystroke, Modifiers, MouseButton, MouseMoveEvent, Pixels, Point, ScrollDelta,
    ScrollEvent, TestAppContext, VisualTestContext, WindowHandle, point, px,
};

use super::{at, dispatching, geometry, tall_document};
use crate::editor::EditorView;

/// Line 120 on top, the caret at the start of line `caret` (`line\n` is five bytes).
fn scrolled_with_the_caret_on(
    cx: &mut TestAppContext,
    caret: usize,
) -> (WindowHandle<EditorView>, VisualTestContext) {
    let (window, mut cx) = dispatching(cx, &tall_document());
    cx.run_until_parked();
    window
        .update(&mut cx, |view, window, cx| {
            view.select_range(at(5 * caret)..at(5 * caret), window, cx);
        })
        .unwrap();
    cx.run_until_parked();
    window
        .update(&mut cx, |view, _, cx| view.scroll_to_top(at(600), cx))
        .unwrap();
    cx.run_until_parked();
    (window, cx)
}

/// A window point in the middle of line `n`, by the drawn frame.
fn on_line(window: WindowHandle<EditorView>, cx: &mut VisualTestContext, n: f32) -> Point<Pixels> {
    window
        .update(cx, |view, _, _| {
            let origin = view.text_bounds().unwrap().origin;
            point(px(17.), origin.y + px(geometry::LINE_HEIGHT * n + 14.))
        })
        .unwrap()
}

/// Ten rows down.
fn wheel(at: Point<Pixels>) -> gpui::PlatformInput {
    ScrollEvent {
        position: at,
        delta: ScrollDelta::Pixels(point(px(0.), px(-10. * geometry::LINE_HEIGHT))),
        ..ScrollEvent::default()
    }
    .to_platform_input()
}

fn drag_to(at: Point<Pixels>) -> gpui::PlatformInput {
    MouseMoveEvent {
        position: at,
        pressed_button: Some(MouseButton::Left),
        modifiers: Modifiers::none(),
    }
    .to_platform_input()
}

fn top(window: WindowHandle<EditorView>, cx: &mut VisualTestContext) -> Pixels {
    window.update(cx, |view, _, cx| view.top_y(cx)).unwrap()
}

/// A drag-select's pointer moves inside the pane while the wheel rolls: the caret stays in view.
fn drag_select_with_a_wheel(cx: &mut TestAppContext, wheel_first: bool) {
    let (window, mut cx) = scrolled_with_the_caret_on(cx, 0);
    let from = on_line(window, &mut cx, 130.);
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    let (rolled, moved) = (wheel(from), drag_to(on_line(window, &mut cx, 134.)));
    let events = if wheel_first {
        [rolled, moved]
    } else {
        [moved, rolled]
    };

    cx.update(|window, cx| {
        for event in events {
            window.dispatch_event(event, cx);
        }
    });
    cx.run_until_parked();

    assert_eq!(top(window, &mut cx), px(geometry::LINE_HEIGHT * 130.));
}

#[gpui::test]
fn a_wheel_then_a_drag_move_in_one_frame_scrolls(cx: &mut TestAppContext) {
    drag_select_with_a_wheel(cx, true);
}

#[gpui::test]
fn a_drag_move_then_a_wheel_in_one_frame_scrolls(cx: &mut TestAppContext) {
    drag_select_with_a_wheel(cx, false);
}

/// A key, then a wheel in the same frame, as trackpad momentum after a keystroke; the top the
/// frame draws. Never the other order: gpui draws a dirty window before it dispatches a key
/// (`Window::dispatch_key_event`), so a wheel before a key always has its own frame.
fn typed_then_wheeled(cx: &mut TestAppContext, caret: usize) -> Pixels {
    let (window, mut cx) = scrolled_with_the_caret_on(cx, caret);
    let rolled = wheel(on_line(window, &mut cx, 130.));

    cx.update(|window, cx| {
        window.dispatch_keystroke(Keystroke::parse("x").unwrap(), cx);
        window.dispatch_event(rolled, cx);
    });
    cx.run_until_parked();

    top(window, &mut cx)
}

#[gpui::test]
fn a_key_then_a_wheel_in_one_frame_scroll_the_page(cx: &mut TestAppContext) {
    // Line 140 sits ten rows under the top once scrolled: in view, past the margin.
    assert_eq!(
        typed_then_wheeled(cx, 140),
        px(geometry::LINE_HEIGHT * 130.)
    );
}

#[gpui::test]
fn a_key_then_a_wheel_in_one_frame_reveal_from_the_scrolled_top(cx: &mut TestAppContext) {
    // The wheel pushes line 125 above the top; `Minimal` brings it back to the margin.
    assert_eq!(
        typed_then_wheeled(cx, 125),
        px(geometry::LINE_HEIGHT * 125. - geometry::MARGIN)
    );
}

/// Momentum after typing at a note's end: the caret's row sits above a top past the end, so
/// `Minimal` lands under the end, and the frame's clamp brings it back there.
#[gpui::test]
fn a_key_then_a_wheel_past_the_end_stay_at_the_end(cx: &mut TestAppContext) {
    let (window, mut cx) = dispatching(cx, &tall_document());
    cx.run_until_parked();
    cx.simulate_keystrokes("cmd-down");
    let end = top(window, &mut cx);
    let rolled = ScrollEvent {
        position: on_line(window, &mut cx, 190.),
        delta: ScrollDelta::Pixels(point(px(0.), px(-100_000.))),
        ..ScrollEvent::default()
    }
    .to_platform_input();

    cx.update(|window, cx| {
        window.dispatch_keystroke(Keystroke::parse("x").unwrap(), cx);
        window.dispatch_event(rolled, cx);
    });
    cx.run_until_parked();

    assert_eq!(
        end,
        px(geometry::LINE_HEIGHT * 201. + geometry::PADDING - geometry::VIEWPORT)
    );
    assert_eq!(top(window, &mut cx), end);
}
