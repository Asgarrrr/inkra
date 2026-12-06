use proptest::prelude::*;

use super::*;

const LINE: f32 = 28.;
const VIEWPORT: Range<f32> = 0. ..280.;

fn viewport() -> Range<Pixels> {
    px(VIEWPORT.start)..px(VIEWPORT.end)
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
    assert_eq!(minimal(line(5.), viewport(), px(0.), px(LINE)), None);
}

#[test]
fn a_line_above_the_viewport_comes_down_to_the_margin() {
    let offset = px(-20. * LINE);
    let revealed = minimal(line(10.), viewport(), offset, px(LINE)).unwrap();
    assert_eq!(revealed, px(-(10. - 3.) * LINE));
}

#[test]
fn a_line_below_the_viewport_comes_up_to_the_margin() {
    let revealed = minimal(line(20.), viewport(), px(0.), px(LINE)).unwrap();
    assert_eq!(revealed, px(VIEWPORT.end - 3. * LINE - 21. * LINE));
}

#[test]
fn a_short_viewport_clamps_the_margin_instead_of_honouring_it() {
    let short = px(0.)..px(4. * LINE);
    let revealed = minimal(line(20.), short.clone(), px(0.), px(LINE)).unwrap();

    // (4 - 1) / 2 = 1.5 lines of margin, not the 3 asked for.
    assert_eq!(revealed, px(4. * LINE - 1.5 * LINE - 21. * LINE));
    let top = px(20. * LINE) + revealed;
    assert!(top >= short.start && top + px(LINE) <= short.end);
}

#[test]
fn a_viewport_shorter_than_a_line_settles_instead_of_oscillating() {
    let cramped = px(0.)..px(10.);
    let first = minimal(line(20.), cramped.clone(), px(0.), px(LINE)).unwrap();
    assert_eq!(minimal(line(20.), cramped, first, px(LINE)), None);
}

#[test]
fn a_viewport_exactly_one_line_tall_has_one_valid_offset() {
    let exact = px(0.)..px(LINE);
    let revealed = minimal(line(20.), exact.clone(), px(0.), px(LINE)).unwrap();
    assert_eq!(revealed, px(-20. * LINE));
    assert_eq!(minimal(line(20.), exact, revealed, px(LINE)), None);
}

#[test]
fn revealing_near_the_start_stops_at_the_top() {
    let revealed = minimal(line(1.), viewport(), px(-10. * LINE), px(LINE)).unwrap();
    assert_eq!(revealed, px(0.));
}

/// The two cases proptest shrank to before the strategy changed; the second lands an ulp apart.
#[test]
fn revealing_settles_on_the_two_recorded_cases() {
    for (line_top, line_height, viewport_top, viewport_height) in [
        (6806.963, 101.4898, 0., 0.),
        (6479.671, 72.42129, 809.26965, 417.5722),
    ] {
        let line = px(line_top)..px(line_top + line_height);
        let viewport = px(viewport_top)..px(viewport_top + viewport_height);
        let margin = px(line_height);

        let revealed = minimal(line.clone(), viewport.clone(), px(0.), margin).unwrap();

        assert!(
            revealed <= px(0.),
            "scrolled above the document start: {revealed:?}"
        );
        assert_eq!(
            minimal(line, viewport, revealed, margin),
            None,
            "did not settle"
        );
    }
}

proptest! {
    #[test]
    fn revealing_settles_and_never_scrolls_past_the_start(
        line_top in 0f32..10_000.,
        row_height in 1f32..200.,
        margin_line_height in 1f32..200.,
        viewport_top in 0f32..2_000.,
        viewport_height in 0f32..2_000.,
        offset in -10_000f32..=0.,
    ) {
        let line = px(line_top)..px(line_top + row_height);
        let viewport = px(viewport_top)..px(viewport_top + viewport_height);

        let margin = px(margin_line_height);
        let revealed = minimal(line.clone(), viewport.clone(), px(offset), margin);
        let Some(revealed) = revealed else {
            return Ok(());
        };
        prop_assert!(revealed <= px(0.), "scrolled above the document start: {revealed:?}");
        prop_assert_eq!(minimal(line, viewport, revealed, margin), None, "did not settle");
    }
}
