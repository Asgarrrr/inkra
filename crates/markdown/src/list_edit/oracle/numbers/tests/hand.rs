//! The red team's hand rows and the consolidated examples, each output judged as `l4/D6-consolidated.md`
//! decides it.

use super::{added, indented_run, numbered, outdented_run, removed};
use crate::list_edit::oracle::oracle;
use consolidated::CONSOLIDATED;
use first::FIRST;
use second::SECOND;
use third_moves::THIRD_MOVES;
use third_starts::THIRD_STARTS;

mod consolidated;
mod first;
mod second;
mod third_moves;
mod third_starts;

/// What a command means on a hand case: an item added beside `at`, `at` removed, a run indented
/// or outdented, or the items kept.
#[derive(Debug, Clone, Copy)]
enum Means {
    Added(usize),
    Removed(usize),
    Indented(&'static [usize]),
    Outdented(&'static [usize]),
    Kept,
}

/// A hand case: its id, its text, what the command means, the outputs it accepts, then the ones
/// it rejects.
type Case = (
    &'static str,
    &'static str,
    Means,
    &'static [&'static str],
    &'static [&'static str],
);

#[test]
fn the_red_teams_hand_cases_read_as_the_decisions_say() {
    let mut wrong = Vec::new();
    for &(id, text, means, accepted, rejected) in FIRST
        .iter()
        .chain(SECOND)
        .chain(THIRD_MOVES)
        .chain(THIRD_STARTS)
        .chain(CONSOLIDATED)
    {
        let want = match means {
            Means::Added(at) => added(text, at),
            Means::Removed(at) => removed(text, at),
            Means::Indented(run) => indented_run(text, run),
            Means::Outdented(run) => outdented_run(text, run),
            Means::Kept => oracle(text).0,
        };
        let outputs = accepted.iter().map(|new| (new, true));
        for (new, accept) in outputs.chain(rejected.iter().map(|new| (new, false))) {
            let verdict = numbered(text, new, &want);
            if verdict.is_ok() != accept {
                wrong.push(format!("{id} {new:?}: {verdict:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
