//! Test features: one that counts its command, one that counts its activations after the
//! first frame, one that overruns its budget, one bound to a typed chord, one with a pane holding
//! an input, one that colours each to-do marker through a layer, and key-conflict fakes the keymap
//! tests check.

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::time::{Duration, Instant};

use gpui::{
    App, Context, Entity, FocusHandle, InteractiveElement, IntoElement, Render, Styled, WeakEntity,
    Window, actions, div,
};
use inkra_layout::{Side, ViewId};
use inkra_markdown::ParsedText;
use inkra_text::{Buffer, ByteOffset};

use super::{Catalog, CommandDecl, FeatureId, Manifest};
use crate::decorations::{self, Chunk, LayerDecl, LayerId, MarkStyle, TextChange};
use crate::pane::{Pane, PaneDecl, PaneHeader, UnitAction};
use crate::shell::Activation;
use crate::theme::ColorToken;
use crate::ui::IconName;

pub(crate) mod late;
pub(crate) mod slow_pane;
pub(crate) mod wiring;

actions!(ping_fake, [PingFake]);
actions!(slow_fake, [SlowFake]);
actions!(typed_fake, [TypedFake]);
actions!(pane_fake, [MovePaneFakeToOtherDock]);
actions!(fakes, [ClashFake]);

pub(crate) struct Ping {
    count: usize,
}

thread_local! {
    static PING: RefCell<Option<WeakEntity<Ping>>> = const { RefCell::new(None) };
    static EAGER: Cell<usize> = const { Cell::new(0) };
    static INPUT: RefCell<Option<WeakEntity<InputPane>>> = const { RefCell::new(None) };
    static PANE_ACTIVATIONS: Cell<usize> = const { Cell::new(0) };
    static HEARD: RefCell<Vec<(LayerId, &'static str)>> = const { RefCell::new(Vec::new()) };
    static DELAY: Cell<Option<Duration>> = const { Cell::new(None) };
    static SILENT: Cell<bool> = const { Cell::new(false) };
    static UNBOUNDED: Cell<bool> = const { Cell::new(false) };
    static OPENS: Cell<usize> = const { Cell::new(0) };
}

/// A pane whose one element takes keyboard focus.
pub(crate) struct InputPane {
    focus: FocusHandle,
    hidden: usize,
}

impl Render for InputPane {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().track_focus(&self.focus).size_full()
    }
}

impl Pane for InputPane {
    fn header(&self, _: &App) -> PaneHeader {
        PaneHeader::Title { count: None }
    }

    fn focus(&self, _: &App) -> Option<FocusHandle> {
        Some(self.focus.clone())
    }

    fn hidden(&mut self, _: &mut Context<Self>) {
        self.hidden += 1;
    }
}

pub(crate) static PING_FAKE: Manifest = Manifest {
    id: FeatureId::new("ping_fake"),
    default_on: true,
    after_first_frame: false,
    commands: &[CommandDecl::new::<PingFake>(&["ctrl-alt-p"])],
    panes: &[],
    layers: &[],
    activate: activate_ping,
};

/// Like `UNDO_FAKE`, `CHORD_FAKE` and `TWIN_FAKE`: invalid, read only through `bindings`, never in a registry.
pub(crate) static CLASH_FAKE: Manifest = Manifest {
    id: FeatureId::new("clash_fake"),
    default_on: true,
    after_first_frame: false,
    commands: &[CommandDecl::new::<ClashFake>(&["cmd-o"])],
    panes: &[],
    layers: &[],
    activate: |_| {},
};

pub(crate) static EAGER_FAKE: Manifest = Manifest {
    id: FeatureId::new("eager_fake"),
    default_on: true,
    after_first_frame: true,
    commands: &[],
    panes: &[],
    layers: &[],
    activate: |_| EAGER.set(EAGER.get() + 1),
};

/// Past the 2 ms budget twice: its activation and its command each sleep 3 ms.
pub(crate) static SLOW_FAKE: Manifest = Manifest {
    id: FeatureId::new("slow_fake"),
    default_on: true,
    after_first_frame: false,
    commands: &[CommandDecl::new::<SlowFake>(&[])],
    panes: &[],
    layers: &[],
    activate: |fcx| {
        overrun();
        fcx.on_command::<SlowFake>(|_| overrun());
    },
};

fn overrun() {
    std::thread::sleep(Duration::from_millis(3));
}

/// Bound to `z x`, a chord a user also types: no core key starts with `z`.
pub(crate) static TYPED_FAKE: Manifest = Manifest {
    id: FeatureId::new("typed_fake"),
    default_on: true,
    after_first_frame: false,
    commands: &[CommandDecl::new::<TypedFake>(&["z x"])],
    panes: &[],
    layers: &[],
    activate: |fcx| fcx.on_command::<TypedFake>(|_| {}),
};

pub(crate) static UNDO_FAKE: Manifest = Manifest {
    id: FeatureId::new("undo_fake"),
    default_on: true,
    after_first_frame: false,
    commands: &[CommandDecl::new::<ClashFake>(&["cmd-z"])],
    panes: &[],
    layers: &[],
    activate: |_| {},
};

pub(crate) static CHORD_FAKE: Manifest = Manifest {
    id: FeatureId::new("chord_fake"),
    default_on: true,
    after_first_frame: false,
    commands: &[CommandDecl::new::<ClashFake>(&["cmd-k"])],
    panes: &[],
    layers: &[],
    activate: |_| {},
};

/// Shares `ctrl-alt-p` with `PING_FAKE`.
pub(crate) static TWIN_FAKE: Manifest = Manifest {
    id: FeatureId::new("twin_fake"),
    default_on: true,
    after_first_frame: false,
    commands: &[CommandDecl::new::<ClashFake>(&["ctrl-alt-p"])],
    panes: &[],
    layers: &[],
    activate: |_| {},
};

pub(crate) const PANE_FAKE_VIEW: ViewId = ViewId::new("pane_fake");

pub(crate) static PANE_FAKE_DECL: PaneDecl = PaneDecl {
    id: PANE_FAKE_VIEW,
    title: "Pane fake",
    icon: IconName::Search,
    icon_id: "dock-icon-pane_fake",
    header_id: "panel-header-pane_fake",
    side: Side::Right,
    move_action: UnitAction::of::<MovePaneFakeToOtherDock>(),
};

pub(crate) static PANE_FAKE: Manifest = Manifest {
    id: FeatureId::new("pane_fake"),
    default_on: true,
    after_first_frame: false,
    commands: &[],
    panes: &[&PANE_FAKE_DECL],
    layers: &[],
    activate: activate_pane,
};

pub(crate) const TODO_LAYER: LayerId = LayerId::new(FeatureId::new("todo_fake"), "todo");

pub(crate) const TODO_DECL: LayerDecl = LayerDecl {
    id: TODO_LAYER,
    open: Some(open_todo),
};

pub(crate) static TODO_FAKE: Manifest = Manifest {
    id: FeatureId::new("todo_fake"),
    default_on: true,
    after_first_frame: true,
    commands: &[],
    panes: &[],
    layers: &[TODO_DECL],
    activate: |fcx| fcx.on_text_change(TODO_LAYER, todo_listener),
};

pub(crate) static CATALOG: Catalog = Catalog::new(&[&PING_FAKE]);
pub(crate) static EAGER_CATALOG: Catalog = Catalog::new(&[&EAGER_FAKE]);
pub(crate) static SLOW_CATALOG: Catalog = Catalog::new(&[&SLOW_FAKE]);
pub(crate) static TYPED_CATALOG: Catalog = Catalog::new(&[&TYPED_FAKE]);
/// Backlinks first, so the fake pane docks right after it, as a second feature pane would.
pub(crate) static PANE_CATALOG: Catalog = Catalog::new(&[&crate::backlinks::MANIFEST, &PANE_FAKE]);
pub(crate) static TODO_CATALOG: Catalog = Catalog::new(&[&PING_FAKE, &TODO_FAKE]);

fn activate_ping(fcx: &mut Activation) {
    let ping = fcx.new(|_| Ping { count: 0 });
    PING.set(Some(ping.downgrade()));
    fcx.on_command::<PingFake>(move |fcx| {
        fcx.update(&ping, |ping, cx| {
            ping.count += 1;
            cx.notify();
        });
    });
}

/// The live `Ping`'s count; `None` once no feature holds it.
pub(crate) fn ping_count(cx: &App) -> Option<usize> {
    let ping = PING.with_borrow(|ping| ping.as_ref()?.upgrade())?;
    Some(ping.read(cx).count)
}

/// How many times `EAGER_FAKE` activated on this thread.
pub(crate) fn eager_count() -> usize {
    EAGER.get()
}

fn activate_pane(fcx: &mut Activation) {
    let input = fcx.new(|cx| InputPane {
        focus: cx.focus_handle(),
        hidden: 0,
    });
    INPUT.set(Some(input.downgrade()));
    PANE_ACTIVATIONS.set(PANE_ACTIVATIONS.get() + 1);
    fcx.register_pane(&PANE_FAKE_DECL, input);
}

/// The live `InputPane`'s focus and how many times it was hidden; `None` once no feature holds it.
pub(crate) fn pane_input(cx: &App) -> Option<(FocusHandle, usize)> {
    let input = INPUT.with_borrow(|input| input.as_ref()?.upgrade())?;
    let input = input.read(cx);
    Some((input.focus.clone(), input.hidden))
}

/// How many times `PANE_FAKE` activated on this thread.
pub(crate) fn pane_activations() -> usize {
    PANE_ACTIVATIONS.get()
}

/// How many times `open_todo` ran on this thread; the test scheduler runs background tasks there too.
pub(crate) fn open_count() -> usize {
    OPENS.get()
}

/// The warning colour over the to-do marker `word` at `start`.
fn todo_mark((start, word): (usize, &str)) -> (Range<ByteOffset>, MarkStyle) {
    let warning = MarkStyle {
        color: Some(ColorToken::Warning),
    };
    (
        ByteOffset::new(start)..ByteOffset::new(start + word.len()),
        warning,
    )
}

/// Marks each to-do marker of `parsed`'s text before `deadline`, unless `set_unbounded` lifted it,
/// in one chunk that ends where it stopped.
pub(crate) fn open_todo(parsed: &ParsedText, deadline: Instant) -> Vec<Chunk> {
    OPENS.set(OPENS.get() + 1);
    let text = parsed.text();
    let mut stop = text.len();
    let mut marks = Vec::new();
    for found in text.match_indices("TODO") {
        if !UNBOUNDED.get() && Instant::now() >= deadline {
            stop = found.0;
            break;
        }
        marks.push(todo_mark(found));
    }
    vec![(ByteOffset::new(0)..ByteOffset::new(stop), 0, marks)]
}

/// `listener` on `TODO_LAYER`.
pub(crate) fn todo_listener(buffer: &Entity<Buffer>, change: TextChange, cx: &mut App) {
    listener(TODO_LAYER)(buffer, change, cx);
}

/// Notes what it heard on `layer`, then, unless `set_silent` asked otherwise, publishes the
/// warning colour over each to-do marker of `buffer` there, after the delay `set_delay` asked for,
/// if any.
pub(crate) fn listener(layer: LayerId) -> impl Fn(&Entity<Buffer>, TextChange, &mut App) {
    move |buffer, change, cx| {
        let heard = match change {
            TextChange::Opened { fresh: true } => "opened+fresh",
            TextChange::Opened { fresh: false } => "opened",
            TextChange::Edited(_) => "edited",
            TextChange::Lost => "lost",
        };
        HEARD.with_borrow_mut(|all| all.push((layer, heard)));
        if SILENT.get() {
            return;
        }
        let text = buffer.read(cx);
        let marks = text.text().match_indices("TODO").map(todo_mark).collect();
        let (chunk, at, buffer) = (
            ByteOffset::new(0)..text.len(),
            text.edit_mark(),
            buffer.downgrade(),
        );
        let Some(delay) = DELAY.get() else {
            decorations::publish(layer, &buffer, Vec::new(), vec![(chunk, 0, marks)], at, cx);
            return;
        };
        cx.spawn(async move |cx| {
            cx.background_executor().timer(delay).await;
            let chunks = vec![(chunk, 0, marks)];
            cx.update(|cx| decorations::publish(layer, &buffer, Vec::new(), chunks, at, cx));
        })
        .detach();
    }
}

/// Installs `TODO_DECL` alone, switched on, as a shell with `TODO_FAKE` on does.
pub(crate) fn install_todo(cx: &mut App) {
    decorations::install([&TODO_DECL], [TODO_FAKE.id], cx);
}

/// Makes each `listener` note what it heard and publish nothing.
pub(crate) fn set_silent(silent: bool) {
    SILENT.set(silent);
}

/// Makes `open_todo` ignore its deadline, so a landing through `NoteStore`, which reads the wall
/// clock, colours every marker.
pub(crate) fn set_unbounded(unbounded: bool) {
    UNBOUNDED.set(unbounded);
}

/// Makes each `listener` publish `delay` after it computed, as a background task would.
pub(crate) fn set_delay(delay: Option<Duration>) {
    DELAY.set(delay);
}

/// What `todo_listener` heard on this thread since the last call, in order.
pub(crate) fn heard() -> Vec<&'static str> {
    heard_on(TODO_LAYER)
}

/// What a `listener` heard on `layer` on this thread since the last call, in order.
pub(crate) fn heard_on(layer: LayerId) -> Vec<&'static str> {
    HEARD.with_borrow_mut(|all| {
        all.extract_if(.., |(on, _)| *on == layer)
            .map(|(_, heard)| heard)
            .collect()
    })
}
