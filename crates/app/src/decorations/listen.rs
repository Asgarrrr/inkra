//! A layer's listener: what it hears of each buffer, once per change (decoration layer spec, D4).

use std::rc::Rc;
use std::time::Instant;

use gpui::{App, Entity, Subscription};
use inkra_text::Buffer;

use super::{Decorations, LayerId, TextChange, rank};
use crate::feature::{BUDGET, over_budget};

/// Must not update the buffer or any `EditorView`: it runs inside the view's lease.
pub(crate) type Listener = dyn Fn(&Entity<Buffer>, TextChange, &mut App);

/// `listener` hears every buffer `layer` is synced over until the subscription drops; every window
/// redraws, so each note shown hears it now.
///
/// # Panics
/// If `layer` is not declared, or its last listener is still held.
pub(crate) fn listen(layer: LayerId, listener: Rc<Listener>, cx: &mut App) -> Subscription {
    let rank = rank(layer, cx);
    let held = &mut cx.global_mut::<Decorations>().declared[rank].listener;
    assert!(
        held.as_ref().is_none_or(|old| old.strong_count() == 0),
        "layer {} of feature {} already has a listener",
        layer.name,
        layer.feature.name()
    );
    *held = Some(Rc::downgrade(&listener));
    cx.refresh_windows();
    Subscription::new(move || drop(listener))
}

/// Tells each listener what it has not heard; a call may work until it starts (D11).
pub(super) fn tell(
    buffer: &Entity<Buffer>,
    unheard: Vec<(Rc<Listener>, LayerId, TextChange)>,
    cx: &mut App,
) {
    for (listener, layer, change) in unheard {
        timed(layer, Instant::now(), || {
            listener(buffer, change, cx);
        });
    }
}

/// `call`'s result; one that returns over budget after `until`, or after its start if later, logs
/// a line naming `layer` and its feature (D11).
pub(super) fn timed<T>(layer: LayerId, until: Instant, call: impl FnOnce() -> T) -> T {
    let called = Instant::now();
    let result = call();
    if let Some(line) = overrun(layer, until, called, Instant::now()) {
        log::warn!("{line}");
    }
    result
}

/// The line a call made at `called` that may work `until` logs, if it returned over budget late.
fn overrun(layer: LayerId, until: Instant, called: Instant, returned: Instant) -> Option<String> {
    let late = returned.saturating_duration_since(until.max(called));
    over_budget(late).then(|| {
        format!(
            "layer {} of feature {} returned {late:.1?} after it should have stopped, over its {BUDGET:?} budget",
            layer.name,
            layer.feature.name()
        )
    })
}

#[cfg(test)]
mod tests;
