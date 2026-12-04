//! What the 2 ms budget times: each call the door makes into a feature logs a line naming the call
//! past it, and nothing under it (feature registry spec, D11).

use std::cell::RefCell;

use gpui::{TestAppContext, VisualTestContext};
use log::{Level, LevelFilter, Log, Metadata, Record};

use super::features::shell_with;
use crate::feature::fakes::slow_pane::SLOW_PANE_CATALOG;
use crate::feature::fakes::{self, PingFake, SLOW_CATALOG, SlowFake};
use crate::feature::{Catalog, Registry};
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

/// A shell on `catalog`, every feature on, its budget lines captured from here on.
fn captured(cx: &mut TestAppContext, catalog: &'static Catalog) -> VisualTestContext {
    if log::set_logger(&LINES).is_ok() {
        log::set_max_level(LevelFilter::Warn);
    }
    assert!(
        std::ptr::addr_eq(log::logger(), &raw const LINES),
        "another logger was installed first: the budget's lines go there"
    );
    let (_fs, _window, visual) = shell_with(cx, Registry::new(catalog, &Switches::default()));
    visual
}

/// The call each over-budget line of `feature` names, in order.
fn over(feature: &str) -> Vec<String> {
    let prefix = format!("feature {feature} ");
    LOGGED.with_borrow(|lines| {
        lines
            .iter()
            .filter_map(|line| {
                let (call, rest) = line.strip_prefix(&prefix)?.split_once(" took ")?;
                rest.ends_with(", over its 2 ms budget")
                    .then(|| call.to_owned())
            })
            .collect()
    })
}

#[gpui::test]
fn an_activation_and_a_command_past_the_budget_each_log_a_line_naming_it(cx: &mut TestAppContext) {
    let mut visual = captured(cx, &SLOW_CATALOG);

    visual.dispatch_action(SlowFake);
    visual.run_until_parked();

    assert_eq!(over("slow_fake"), ["activate", "on_command"]);
}

/// Its pane shows at launch; the right dock's toggle hides it, then shows it.
#[gpui::test]
fn a_pane_hidden_then_shown_past_the_budget_logs_a_line_naming_each(cx: &mut TestAppContext) {
    let mut visual = captured(cx, &SLOW_PANE_CATALOG);

    visual.simulate_keystrokes("cmd-|");
    visual.run_until_parked();
    assert_eq!(over("slow_pane_fake"), ["hidden"]);

    visual.simulate_keystrokes("cmd-|");
    visual.run_until_parked();
    assert_eq!(over("slow_pane_fake"), ["hidden", "shown"]);
}

#[gpui::test]
fn a_call_under_the_budget_logs_nothing(cx: &mut TestAppContext) {
    let mut visual = captured(cx, &fakes::CATALOG);

    visual.dispatch_action(PingFake);
    visual.run_until_parked();

    assert_eq!(visual.update(|_, cx| fakes::ping_count(cx)), Some(1));
    assert_eq!(over("ping_fake"), Vec::<String>::new());
}
