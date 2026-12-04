//! What the 2 ms budget times: an activation and a command each log a line past it (feature
//! registry spec, D11).

use std::cell::RefCell;

use gpui::TestAppContext;
use log::{Level, LevelFilter, Log, Metadata, Record};

use super::features::shell_with;
use crate::feature::Registry;
use crate::feature::fakes::{SLOW_CATALOG, SlowFake};
use crate::settings::Switches;

/// Keeps each warning on the thread that logged it, so parallel tests read only their own.
struct Lines;

static LINES: Lines = Lines;

thread_local! {
    static LOGGED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

impl Log for Lines {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        metadata.level() <= Level::Warn
    }

    fn log(&self, record: &Record<'_>) {
        if self.enabled(record.metadata()) {
            LOGGED.with_borrow_mut(|lines| lines.push(record.args().to_string()));
        }
    }

    fn flush(&self) {}
}

#[gpui::test]
fn an_activation_and_a_command_past_the_budget_each_log_a_line(cx: &mut TestAppContext) {
    if log::set_logger(&LINES).is_ok() {
        log::set_max_level(LevelFilter::Warn);
    }
    let (_fs, _window, mut visual) =
        shell_with(cx, Registry::new(&SLOW_CATALOG, &Switches::default()));

    visual.dispatch_action(SlowFake);
    visual.run_until_parked();

    let over = LOGGED.with_borrow(|lines| {
        lines
            .iter()
            .filter(|line| line.starts_with("feature slow_fake took"))
            .count()
    });
    assert_eq!(over, 2);
}
