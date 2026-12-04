use std::time::{Duration, Instant};

use super::overrun;
use crate::feature::fakes::TODO_LAYER;

const MS: Duration = Duration::from_millis(1);
const OVER_2_MS: Duration = Duration::from_micros(2001);

/// An open function lexes until its deadline and notices it passed only at its next step.
#[test]
fn an_open_returning_within_2_ms_of_its_deadline_logs_nothing() {
    let called = Instant::now();
    let deadline = called + 8 * MS;
    for returned in [called + 5 * MS, deadline, deadline + 2 * MS] {
        assert_eq!(overrun(TODO_LAYER, deadline, called, returned), None);
    }
}

#[test]
fn an_open_returning_over_2_ms_after_its_deadline_logs_its_feature_and_layer() {
    let called = Instant::now();
    let deadline = called + 8 * MS;
    let line = overrun(TODO_LAYER, deadline, called, deadline + OVER_2_MS).unwrap();
    assert!(
        line.starts_with("layer todo of feature todo_fake returned 2.0ms "),
        "{line}"
    );
}

/// An earlier opener of the catalog used the shared deadline up.
#[test]
fn an_open_called_after_its_deadline_has_2_ms_from_its_call() {
    let deadline = Instant::now();
    let called = deadline + 5 * MS;
    assert_eq!(overrun(TODO_LAYER, deadline, called, called + MS), None);
    assert!(overrun(TODO_LAYER, deadline, called, called + OVER_2_MS).is_some());
}

/// A listener may work until its call: `tell` passes the call's instant.
#[test]
fn a_listener_call_logs_once_it_runs_over_2_ms() {
    let called = Instant::now();
    assert_eq!(overrun(TODO_LAYER, called, called, called + 2 * MS), None);
    assert!(overrun(TODO_LAYER, called, called, called + OVER_2_MS).is_some());
}
