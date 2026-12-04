use std::time::{Duration, Instant};

use gpui::{Pixels, Point, TouchPhase, point, px};

use super::{GESTURE_GAP, Gesture};

/// One wheel event, `after` the row's first, and the delta `filter` passes on; `None` ends the gesture.
struct Event {
    after: Duration,
    phase: TouchPhase,
    precise: bool,
    delta: Point<Pixels>,
    passes: Option<Point<Pixels>>,
}

fn xy(x: f32, y: f32) -> Point<Pixels> {
    point(px(x), px(y))
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

fn precise(
    after: Duration,
    phase: TouchPhase,
    delta: Point<Pixels>,
    passes: Option<Point<Pixels>>,
) -> Event {
    Event {
        after,
        phase,
        precise: true,
        delta,
        passes,
    }
}

/// A trackpad gesture that starts sideways, then the event under test.
fn locked_then(
    after: Duration,
    phase: TouchPhase,
    delta: Point<Pixels>,
    passes: Option<Point<Pixels>>,
) -> Vec<Event> {
    vec![
        precise(ms(0), TouchPhase::Started, xy(10., 0.), Some(xy(10., 0.))),
        precise(after, phase, delta, passes),
    ]
}

fn rows() -> Vec<(&'static str, Vec<Event>)> {
    use TouchPhase::{Cancelled, Ended, Moved, Started};
    vec![
        (
            "a mouse wheel tick passes whole, sideways too",
            vec![Event {
                after: ms(0),
                phase: Moved,
                precise: false,
                delta: xy(10., 3.),
                passes: Some(xy(10., 3.)),
            }],
        ),
        (
            "a mouse wheel tick ends a trackpad gesture's lock within the gap",
            vec![
                precise(ms(0), Started, xy(10., 0.), Some(xy(10., 0.))),
                Event {
                    after: ms(5),
                    phase: Moved,
                    precise: false,
                    delta: xy(0., 3.),
                    passes: Some(xy(0., 3.)),
                },
                precise(ms(10), Moved, xy(0., 3.), Some(xy(0., 3.))),
            ],
        ),
        (
            "a gesture that starts sideways drops its y",
            vec![precise(ms(0), Started, xy(10., 3.), Some(xy(10., 0.)))],
        ),
        (
            "a gesture that starts diagonal is the page's",
            vec![precise(ms(0), Started, xy(5., 5.), Some(xy(5., 5.)))],
        ),
        (
            "the lock holds a steep move under 6 px",
            locked_then(ms(10), Moved, xy(0., 5.9), Some(xy(0., 0.))),
        ),
        (
            "a steep move of 6 px unlocks",
            locked_then(ms(10), Moved, xy(1., 6.), Some(xy(1., 6.))),
        ),
        (
            "the lock holds a move under 1.9 times as tall as wide",
            locked_then(ms(10), Moved, xy(10., 18.9), Some(xy(10., 0.))),
        ),
        (
            "a move 1.9 times as tall as wide unlocks",
            locked_then(ms(10), Moved, xy(10., 19.), Some(xy(10., 19.))),
        ),
        (
            "the lock holds within the gap",
            locked_then(
                GESTURE_GAP.saturating_sub(ms(1)),
                Moved,
                xy(0., 3.),
                Some(xy(0., 0.)),
            ),
        ),
        (
            "a pause of the gap starts a new gesture",
            locked_then(GESTURE_GAP, Moved, xy(0., 3.), Some(xy(0., 3.))),
        ),
        (
            "a started phase starts a new gesture within the gap",
            locked_then(ms(5), Started, xy(0., 3.), Some(xy(0., 3.))),
        ),
        (
            "a gesture that starts vertical never locks sideways",
            vec![
                precise(ms(0), Started, xy(0., 10.), Some(xy(0., 10.))),
                precise(ms(10), Moved, xy(10., 1.), Some(xy(10., 1.))),
            ],
        ),
        (
            "an end forgets the lock",
            vec![
                precise(ms(0), Started, xy(10., 0.), Some(xy(10., 0.))),
                precise(ms(5), Ended, xy(0., 0.), None),
                precise(ms(10), Moved, xy(0., 3.), Some(xy(0., 3.))),
            ],
        ),
        (
            "a cancel ends the gesture",
            locked_then(ms(5), Cancelled, xy(0., 0.), None),
        ),
    ]
}

#[test]
fn filter_keeps_or_drops_each_events_y_as_the_table_says() {
    let start = Instant::now();
    for (row, events) in rows() {
        let mut gesture = Gesture::default();
        for (ix, event) in events.into_iter().enumerate() {
            let mut delta = event.delta;
            let open = gesture.filter(&mut delta, event.phase, event.precise, start + event.after);
            assert_eq!(open.then_some(delta), event.passes, "{row}, event {ix}");
        }
    }
}
