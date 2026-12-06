use proptest::prelude::*;

use super::*;

const LINE: f32 = 28.;
const VIEWPORT: f32 = 280.;

fn height() -> Pixels {
    px(VIEWPORT)
}

fn line(n: f32) -> Range<Pixels> {
    px(n * LINE)..px((n + 1.) * LINE)
}

fn top_line(offset: usize) -> TopLine {
    TopLine {
        offset: ByteOffset::new(offset),
        below: px(0.),
    }
}

fn top(offset: usize) -> ScrollTo {
    ScrollTo::Top(top_line(offset))
}

fn scroll(by: f32, reveal: Option<Reveal>) -> Pending {
    Pending::Scroll { by: px(by), reveal }
}

#[test]
fn a_reveal_replaces_a_waiting_top_line() {
    let mut buffer = Buffer::new("line\n".repeat(20));
    let mut viewport = Viewport::new(&mut buffer);

    viewport.request(top(5));
    viewport.request(ScrollTo::Cursor(Reveal::Minimal));

    assert_eq!(
        viewport.take_pending(),
        Some(scroll(0., Some(Reveal::Minimal)))
    );
}

#[test]
fn a_top_line_never_replaces_a_waiting_reveal() {
    let mut buffer = Buffer::new("line\n".repeat(20));
    let mut viewport = Viewport::new(&mut buffer);

    viewport.request(ScrollTo::Cursor(Reveal::Center));
    viewport.request(top(5));

    assert_eq!(
        viewport.take_pending(),
        Some(scroll(0., Some(Reveal::Center)))
    );
}

#[test]
fn a_wheel_behind_a_waiting_top_line_is_dropped() {
    let mut buffer = Buffer::new("line\n".repeat(20));
    let mut viewport = Viewport::new(&mut buffer);

    viewport.request(top(5));
    viewport.request(ScrollTo::By(px(280.)));

    assert_eq!(viewport.take_pending(), Some(Pending::Top(top_line(5))));
}

#[test]
fn two_wheels_before_a_frame_add_up() {
    let mut buffer = Buffer::new("line\n".repeat(20));
    let mut viewport = Viewport::new(&mut buffer);

    viewport.request(ScrollTo::By(px(30.)));
    viewport.request(ScrollTo::By(px(-12.)));

    assert_eq!(viewport.take_pending(), Some(scroll(18., None)));
}

#[test]
fn a_top_line_replaces_a_waiting_wheel() {
    let mut buffer = Buffer::new("line\n".repeat(20));
    let mut viewport = Viewport::new(&mut buffer);

    viewport.request(ScrollTo::By(px(30.)));
    viewport.request(top(5));

    assert_eq!(viewport.take_pending(), Some(Pending::Top(top_line(5))));
}

#[test]
fn a_wheel_and_a_reveal_compose_in_either_order() {
    for wheel_first in [true, false] {
        let mut buffer = Buffer::new("line\n".repeat(20));
        let mut viewport = Viewport::new(&mut buffer);
        let (wheel, reveal) = (ScrollTo::By(px(30.)), ScrollTo::Cursor(Reveal::Minimal));
        let (first, second) = if wheel_first {
            (wheel, reveal)
        } else {
            (reveal, wheel)
        };

        viewport.request(first);
        viewport.request(second);

        assert_eq!(
            viewport.take_pending(),
            Some(scroll(30., Some(Reveal::Minimal))),
            "wheel first: {wheel_first}"
        );
    }
}

#[test]
fn a_capture_reads_a_waiting_top_line() {
    let mut buffer = Buffer::new("line\n".repeat(20));
    let mut viewport = Viewport::new(&mut buffer);
    viewport.request(top(50));

    assert_eq!(
        viewport.capture(&buffer, ByteOffset::new(7), None),
        top_line(50)
    );
}

#[test]
fn a_capture_behind_a_waiting_reveal_puts_the_caret_on_top() {
    let mut buffer = Buffer::new("line\n".repeat(20));
    let mut viewport = Viewport::new(&mut buffer);
    viewport.request(ScrollTo::Cursor(Reveal::Center));

    assert_eq!(
        viewport.capture(&buffer, ByteOffset::new(7), None),
        top_line(7)
    );
}

/// Inserts a ten-byte line at 0: an offset past it moves by ten.
fn ten_bytes_at_the_start() -> Diff {
    let old = "line\n".repeat(20);
    inkra_text::diff(
        inkra_text::Version::default(),
        &old,
        &format!("ten bytes\n{old}"),
    )
}

#[test]
fn a_reload_maps_a_waiting_top_line_through_the_diff() {
    let mut buffer = Buffer::new("line\n".repeat(20));
    let mut viewport = Viewport::new(&mut buffer);
    viewport.request(top(50));

    viewport.reloaded(&ten_bytes_at_the_start());

    assert_eq!(viewport.take_pending(), Some(Pending::Top(top_line(60))));
}

#[test]
fn a_reload_keeps_a_waiting_reveal() {
    let mut buffer = Buffer::new("line\n".repeat(20));
    let mut viewport = Viewport::new(&mut buffer);
    viewport.request(ScrollTo::Cursor(Reveal::Center));

    viewport.reloaded(&ten_bytes_at_the_start());

    assert_eq!(
        viewport.take_pending(),
        Some(scroll(0., Some(Reveal::Center)))
    );
}

/// A top line on "one", nine pixels into its row, parked before `old` becomes `new`.
fn parked_through(old: &str, new: &str) -> (TopLine, TopLine) {
    let top = TopLine {
        offset: ByteOffset::new(5),
        below: px(9.),
    };
    let mut buffer = Buffer::new(old);
    let parked = top.park(&mut buffer);
    let diff = inkra_text::diff(buffer.version(), old, new);
    assert!(buffer.apply_diff(&diff));
    (parked.unpark(&mut buffer), top.mapped(&diff))
}

#[test]
fn a_parked_top_line_follows_a_diff_as_mapped_does() {
    let old = "zero\none\ntwo\n";
    for new in ["new\nzero\none\ntwo\n", "zero\nONE\ntwo\n"] {
        let (unparked, mapped) = parked_through(old, new);
        assert_eq!(unparked, mapped, "{new:?}");
    }

    let (unparked, mapped) = parked_through(old, "zero\ntwo\n");
    assert_eq!(unparked, mapped);
    assert_eq!(
        unparked.offset(),
        ByteOffset::new(5),
        "the deleted row's start"
    );
    assert_eq!(unparked.below(), px(9.));
}

#[test]
#[should_panic(expected = "not live")]
fn a_parked_top_line_forgets_its_anchor() {
    let mut buffer = Buffer::new("one\ntwo\n");
    let parked = TopLine::at(ByteOffset::new(4)).park(&mut buffer);
    let anchor = parked.offset;
    let _ = parked.unpark(&mut buffer);
    let _ = buffer.resolve(anchor);
}

#[test]
fn a_visible_line_does_not_scroll() {
    assert_eq!(minimal(line(5.), px(0.), height(), px(LINE)), px(0.));
}

#[test]
fn a_line_above_the_viewport_comes_down_to_the_margin() {
    let revealed = minimal(line(10.), px(20. * LINE), height(), px(LINE));
    assert_eq!(revealed, px((10. - 3.) * LINE));
}

#[test]
fn a_line_below_the_viewport_comes_up_to_the_margin() {
    let revealed = minimal(line(20.), px(0.), height(), px(LINE));
    assert_eq!(revealed, px(21. * LINE + 3. * LINE - VIEWPORT));
}

#[test]
fn a_short_viewport_clamps_the_margin_instead_of_honouring_it() {
    let short = px(4. * LINE);
    let revealed = minimal(line(20.), px(0.), short, px(LINE));

    // (4 - 1) / 2 = 1.5 lines of margin, not the 3 asked for.
    assert_eq!(revealed, px(21. * LINE + 1.5 * LINE - 4. * LINE));
    let row = px(20. * LINE) - revealed;
    assert!(row >= px(0.) && row + px(LINE) <= short);
}

#[test]
fn a_viewport_shorter_than_a_line_settles_instead_of_oscillating() {
    let cramped = px(10.);
    let first = minimal(line(20.), px(0.), cramped, px(LINE));
    assert_eq!(minimal(line(20.), first, cramped, px(LINE)), first);
}

#[test]
fn a_viewport_exactly_one_line_tall_has_one_valid_top() {
    let exact = px(LINE);
    let revealed = minimal(line(20.), px(0.), exact, px(LINE));
    assert_eq!(revealed, px(20. * LINE));
    assert_eq!(minimal(line(20.), revealed, exact, px(LINE)), revealed);
}

/// The two cases proptest shrank to before the strategy changed; the second landed an ulp apart.
#[test]
fn revealing_settles_on_the_two_recorded_cases() {
    for (line_top, line_height, viewport_height) in
        [(6806.963, 101.4898, 0.), (6479.671, 72.42129, 417.5722)]
    {
        let line = px(line_top)..px(line_top + line_height);
        let (height, margin) = (px(viewport_height), px(line_height));

        let revealed = minimal(line.clone(), px(0.), height, margin);

        assert_eq!(
            minimal(line, revealed, height, margin),
            revealed,
            "did not settle"
        );
    }
}

proptest! {
    #[test]
    fn revealing_settles(
        line_top in 0f32..10_000.,
        row_height in 1f32..200.,
        margin_line_height in 1f32..200.,
        viewport_height in 0f32..2_000.,
        y in -16f32..10_000.,
    ) {
        let line = px(line_top)..px(line_top + row_height);
        let (height, margin) = (px(viewport_height), px(margin_line_height));

        let revealed = minimal(line.clone(), px(y), height, margin);
        prop_assert_eq!(minimal(line, revealed, height, margin), revealed, "did not settle");
    }
}
