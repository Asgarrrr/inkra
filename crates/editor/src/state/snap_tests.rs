//! The state's snap: no caret rests in a run it forbids, a step over the run takes it whole, and
//! every write of the selection obeys it.

use std::time::Duration;

use inkra_text::Hunk;
use proptest::prelude::*;

use super::*;

fn at(offset: usize) -> ByteOffset {
    ByteOffset::new(offset)
}

/// Forbids 4..6 of `- a\n  b`: the end of the line before is its start, the text its end.
fn snap(offset: ByteOffset, bias: Bias) -> ByteOffset {
    if !(4..6).contains(&offset.get()) {
        return offset;
    }
    match bias {
        Bias::Left => at(3),
        Bias::Right => at(6),
    }
}

fn editor(caret: usize) -> (Buffer, EditorState) {
    let buffer = Buffer::new("- a\n  b");
    let mut state = EditorState::new(Selection::at(at(caret)));
    state.set_snap(&buffer, snap);
    (buffer, state)
}

#[test]
fn a_step_left_lands_at_the_runs_start_and_any_other_at_its_end() {
    for (from, movement, extend, range, reversed) in [
        (6, LogicalMovement::Left, false, 3..3, false),
        (6, LogicalMovement::Left, true, 3..6, true),
        (3, LogicalMovement::Right, false, 6..6, false),
        (3, LogicalMovement::Right, true, 3..6, false),
        (7, LogicalMovement::LineStart, false, 6..6, false),
    ] {
        let (buffer, mut state) = editor(from);
        state.move_(&buffer, movement, extend);
        let selection = state.selection();
        assert_eq!(
            selection.range(),
            at(range.start)..at(range.end),
            "{movement:?}"
        );
        assert_eq!(selection.reversed(), reversed, "{movement:?}");
    }
}

#[test]
fn backspace_and_delete_take_the_run_whole() {
    let (mut buffer, mut state) = editor(6);
    state.backspace(&mut buffer, Instant::now());
    assert_eq!((buffer.text(), state.cursor()), ("- ab", at(3)));

    let (mut buffer, mut state) = editor(3);
    state.delete(&mut buffer, Instant::now());
    assert_eq!((buffer.text(), state.cursor()), ("- ab", at(3)));
}

#[test]
fn a_placed_caret_lands_at_the_runs_end() {
    let (buffer, mut state) = editor(0);
    state.move_to(&buffer, at(5), false);
    assert_eq!(state.cursor(), at(6));
    state.move_vertically(&buffer, at(4), false, Goal::Column(2.));
    assert_eq!(state.cursor(), at(6));
    assert_eq!(state.selection().goal(), Goal::Column(2.));
}

#[test]
fn a_snap_set_moves_a_caret_to_the_runs_end_and_widens_a_range_over_it() {
    let buffer = Buffer::new("- a\n  b");
    let mut state = EditorState::new(Selection::at(at(5)));
    state.set_snap(&buffer, snap);
    assert_eq!(state.selection(), &Selection::at(at(6)));

    let mut state = EditorState::new(Selection::new(at(4)..at(5), true));
    state.set_snap(&buffer, snap);
    assert_eq!(state.selection(), &Selection::new(at(3)..at(6), true));
}

#[test]
fn a_snap_set_outside_the_run_keeps_the_goal() {
    let buffer = Buffer::new("- a\n  b");
    let mut state = EditorState::new(Selection::at(at(0)));
    state.move_vertically(&buffer, at(7), false, Goal::Column(2.));
    state.set_snap(&buffer, snap);
    assert_eq!(state.selection().goal(), Goal::Column(2.));
}

/// A restored view: its selection may lie in a run now, and its composition belongs to no text.
#[test]
fn a_reset_lands_off_the_run_and_drops_the_composition() {
    let (buffer, mut state) = editor(0);
    state.set_marked_range(Some(at(0)..at(1)));
    state.reset(&buffer, Selection::at(at(5)));
    assert_eq!(state.selection(), &Selection::at(at(6)));
    assert_eq!(state.marked_range(), None);
}

/// The snap's runs sit at the old offsets: on the new text they would move a caret off its byte.
#[test]
fn a_snap_moves_nothing_once_the_text_changed() {
    let (mut buffer, mut state) = editor(0);
    state.insert(&mut buffer, Instant::now(), "xy");
    state.move_to(&buffer, at(5), false);
    assert_eq!(state.cursor(), at(5));
}

/// A line after the first that opens with spaces is a run from the `\n` before it to its text,
/// as `Markdown::snap`'s atoms are.
fn held(text: &str) -> impl Fn(ByteOffset, Bias) -> ByteOffset + 'static {
    let text = text.as_bytes().to_vec();
    move |offset, bias| {
        let inside = offset.get().min(text.len());
        let Some(newline) = text[..inside].iter().rposition(|&byte| byte == b'\n') else {
            return offset;
        };
        let start = newline + 1;
        let end = start
            + text[start..]
                .iter()
                .take_while(|&&byte| byte == b' ')
                .count();
        if inside >= end {
            return offset;
        }
        match bias {
            Bias::Left => at(newline),
            Bias::Right => at(end),
        }
    }
}

const TOKENS: &[&str] = &["a", "é", "日", " ", "  ", "\n", "\n  ", "\n\n", "- "];
const TYPED: &[&str] = &["x", " ", "  ", "\n", "\n  ", "é", ""];

const MOVEMENTS: [LogicalMovement; 6] = [
    LogicalMovement::Left,
    LogicalMovement::Right,
    LogicalMovement::LineStart,
    LogicalMovement::LineEnd,
    LogicalMovement::DocStart,
    LogicalMovement::DocEnd,
];

/// Every public write of `EditorState`, the selection or the text.
#[derive(Debug, Clone)]
enum Gesture {
    Type(&'static str),
    Commit(&'static str),
    Compose(&'static str),
    Unmark,
    Backspace,
    Delete,
    Move(LogicalMovement, bool),
    MoveTo(usize, bool),
    MoveVertically(usize, bool),
    SelectAll,
    Undo,
    Redo,
    Diff(usize, usize, &'static str),
    Reload(usize, usize, &'static str),
    Cut,
    Paste(&'static str, bool),
    Reset(usize, usize),
}

fn gesture() -> impl Strategy<Value = Gesture> {
    let typed = || prop::sample::select(TYPED);
    let pick = any::<usize>;
    prop_oneof![
        3 => typed().prop_map(Gesture::Type),
        1 => typed().prop_map(Gesture::Commit),
        1 => typed().prop_map(Gesture::Compose),
        1 => Just(Gesture::Unmark),
        2 => Just(Gesture::Backspace),
        2 => Just(Gesture::Delete),
        6 => (prop::sample::select(&MOVEMENTS[..]), any::<bool>())
            .prop_map(|(movement, extend)| Gesture::Move(movement, extend)),
        3 => (pick(), any::<bool>()).prop_map(|(to, extend)| Gesture::MoveTo(to, extend)),
        2 => (pick(), any::<bool>()).prop_map(|(to, extend)| Gesture::MoveVertically(to, extend)),
        1 => Just(Gesture::SelectAll),
        1 => Just(Gesture::Undo),
        1 => Just(Gesture::Redo),
        1 => (pick(), pick(), typed()).prop_map(|(from, to, text)| Gesture::Diff(from, to, text)),
        1 => (pick(), pick(), typed()).prop_map(|(from, to, text)| Gesture::Reload(from, to, text)),
        1 => Just(Gesture::Cut),
        1 => (prop::sample::select(&["x\n", "  y\n", "\n  z"][..]), any::<bool>())
            .prop_map(|(text, whole_line)| Gesture::Paste(text, whole_line && text.ends_with('\n'))),
        2 => (pick(), pick()).prop_map(|(tail, head)| Gesture::Reset(tail, head)),
    ]
}

/// The char boundary `pick` lands on in `buffer`, the end included.
fn boundary(buffer: &Buffer, pick: usize) -> ByteOffset {
    let text = buffer.text();
    let boundaries: Vec<usize> = text
        .char_indices()
        .map(|(index, _)| index)
        .chain([text.len()])
        .collect();
    at(boundaries[pick % boundaries.len()])
}

fn hunk(buffer: &Buffer, from: usize, to: usize, text: &str) -> Diff {
    let (from, to) = (boundary(buffer, from), boundary(buffer, to));
    let range = from.min(to)..from.max(to);
    let text = text.to_owned();
    Diff::new(buffer.version(), vec![Hunk { range, text }])
}

fn apply(state: &mut EditorState, buffer: &mut Buffer, gesture: &Gesture, now: Instant) {
    match *gesture {
        Gesture::Type(text) => state.insert(buffer, now, text),
        Gesture::Commit(text) => state.replace_in_range(buffer, now, None, text),
        Gesture::Compose(text) => {
            let selected = 0..text.encode_utf16().count();
            state.mark_and_replace_in_range(buffer, now, None, text, Some(selected));
        }
        Gesture::Unmark => state.unmark(),
        Gesture::Backspace => state.backspace(buffer, now),
        Gesture::Delete => state.delete(buffer, now),
        Gesture::Move(movement, extend) => state.move_(buffer, movement, extend),
        Gesture::MoveTo(to, extend) => state.move_to(buffer, boundary(buffer, to), extend),
        Gesture::MoveVertically(to, extend) => {
            state.move_vertically(buffer, boundary(buffer, to), extend, Goal::Column(3.));
        }
        Gesture::SelectAll => state.select_all(buffer),
        Gesture::Undo => _ = state.undo(buffer),
        Gesture::Redo => _ = state.redo(buffer),
        Gesture::Diff(from, to, text) => {
            let diff = hunk(buffer, from, to, text);
            state.apply_diff(buffer, &diff);
        }
        Gesture::Reload(from, to, text) => {
            let diff = hunk(buffer, from, to, text);
            if buffer.apply_diff(&diff) {
                state.map_through(buffer, &diff);
            }
        }
        Gesture::Cut => _ = state.cut(buffer),
        Gesture::Paste(text, whole_line) => {
            let text = text.to_owned();
            state.paste(buffer, &Copied { text, whole_line });
        }
        Gesture::Reset(tail, head) => {
            let mut selection = Selection::at(boundary(buffer, tail));
            selection.set_head(boundary(buffer, head), Goal::None);
            state.reset(buffer, selection);
        }
    }
}

proptest! {
    /// The host sets a snap on each new version of the text, as `EditorView::refresh` does after
    /// it parses, and never between: a gesture that leaves the text alone must land snapped by
    /// itself.
    #[test]
    fn no_gesture_leaves_an_end_of_the_selection_inside_a_run(
        tokens in prop::collection::vec(prop::sample::select(TOKENS), 0..10),
        caret in any::<usize>(),
        gestures in prop::collection::vec(gesture(), 1..24),
    ) {
        let mut buffer = Buffer::new(tokens.concat());
        let mut state = EditorState::new(Selection::at(boundary(&buffer, caret)));
        let mut snapped_at = None;
        let start = Instant::now();
        for (step, gesture) in (0u32..).zip(&gestures) {
            if snapped_at != Some(buffer.version()) {
                state.set_snap(&buffer, held(buffer.text()));
                snapped_at = Some(buffer.version());
            }
            apply(&mut state, &mut buffer, gesture, start + Duration::from_secs(step.into()));
            if snapped_at != Some(buffer.version()) {
                state.set_snap(&buffer, held(buffer.text()));
                snapped_at = Some(buffer.version());
            }
            let snap = held(buffer.text());
            let range = state.selection().range();
            for end in [range.start, range.end] {
                prop_assert_eq!(
                    snap(end, Bias::Left),
                    end,
                    "{:?}: {:?} after {:?}",
                    buffer.text(),
                    range,
                    gesture
                );
            }
        }
    }
}
