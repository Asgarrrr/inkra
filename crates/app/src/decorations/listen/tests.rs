use std::time::{Duration, Instant};

use super::{keystroke, overrun};
use crate::feature::fakes::TODO_LAYER;

/// An open function lexes until its deadline, so its run time past 2 ms is normal work.
#[test]
fn a_call_returning_by_its_deadline_logs_nothing_however_long_it_ran() {
    let ready = Instant::now();
    let deadline = ready + Duration::from_millis(8);
    for returned in [ready + Duration::from_millis(5), deadline] {
        assert_eq!(overrun(TODO_LAYER, deadline, returned), None);
    }
}

#[test]
fn a_call_returning_after_its_deadline_logs_its_feature_and_layer() {
    let deadline = Instant::now();
    let line = overrun(TODO_LAYER, deadline, deadline + Duration::from_micros(1)).unwrap();
    assert!(
        line.starts_with("layer todo of feature todo_fake "),
        "{line}"
    );
}

#[test]
fn a_listener_call_logs_once_it_runs_over_2_ms() {
    let called = Instant::now();
    let two_ms = called + Duration::from_millis(2);
    assert_eq!(overrun(TODO_LAYER, keystroke(called), two_ms), None);
    let over = two_ms + Duration::from_micros(1);
    assert!(overrun(TODO_LAYER, keystroke(called), over).is_some());
}
