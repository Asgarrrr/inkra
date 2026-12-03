//! A layer's listener: what it hears of each buffer, once per change (decoration layer spec, D4).

use std::rc::Rc;
use std::time::Instant;

use gpui::{App, Entity, Subscription};
use inkra_text::Buffer;

use super::{Decorations, LayerId, TextChange, rank};
use crate::feature::BUDGET;

/// Must not update the buffer or any `EditorView`: it runs inside the view's lease.
pub(crate) type Listener = dyn Fn(&Entity<Buffer>, TextChange, &mut App);

/// `listener` hears every buffer `layer` is synced over until the subscription drops; every window
/// redraws, so each note shown hears it now.
///
/// # Panics
/// If `layer` is not declared.
pub(crate) fn listen(layer: LayerId, listener: Rc<Listener>, cx: &mut App) -> Subscription {
    let rank = rank(layer, cx);
    let held = &mut cx.global_mut::<Decorations>().declared[rank].listener;
    debug_assert!(
        held.as_ref().is_none_or(|old| old.strong_count() == 0),
        "layer {} of feature {} already has a listener",
        layer.name,
        layer.feature.name()
    );
    *held = Some(Rc::downgrade(&listener));
    cx.refresh_windows();
    Subscription::new(move || drop(listener))
}

/// Tells each listener what it has not heard, each call timed against the keystroke budget (D11).
pub(super) fn tell(
    buffer: &Entity<Buffer>,
    unheard: Vec<(Rc<Listener>, LayerId, TextChange)>,
    cx: &mut App,
) {
    for (listener, layer, change) in unheard {
        timed(layer, keystroke(Instant::now()), || {
            listener(buffer, change, cx);
        });
    }
}

/// The deadline of a listener call made at `called`: the keystroke budget from then.
fn keystroke(called: Instant) -> Instant {
    called + BUDGET
}

/// `call`'s result; returned after `by`, a line names `layer` and its feature (D11).
pub(super) fn timed<T>(layer: LayerId, by: Instant, call: impl FnOnce() -> T) -> T {
    let result = call();
    if let Some(line) = overrun(layer, by, Instant::now()) {
        log::warn!("{line}");
    }
    result
}

/// The line a call that returned at `returned` logs, if that is after `by`.
fn overrun(layer: LayerId, by: Instant, returned: Instant) -> Option<String> {
    let late = returned
        .checked_duration_since(by)
        .filter(|late| !late.is_zero())?;
    Some(format!(
        "layer {} of feature {} returned {late:.1?} past its deadline",
        layer.name,
        layer.feature.name()
    ))
}

#[cfg(test)]
mod tests;
