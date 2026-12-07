use super::{added, indented_run, judged, outdented_at, removed};

/// What a command means on a hand case: an item added beside `at`, `at` removed, a run indented,
/// `at` outdented.
#[derive(Debug, Clone, Copy)]
enum Means {
    Added(usize),
    Removed(usize),
    Indented(&'static [usize]),
    Outdented(usize),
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

/// The red team's hand cases (`l4/a-redteam-hand.txt`), each output judged as `l4/D6-decisions.md`
/// decides it.
const HAND: &[Case] = &[
    (
        "C1",
        "- a\n  1. x\n- \n  3. c",
        Means::Removed(2),
        &["- a\n  1. x\n  3. c"],
        &["- a\n  1. x\n  1. c", "- a\n  1. x\n  2. c"],
    ),
    (
        "C2",
        "- a\n  1. b\n  2. ",
        Means::Outdented(1),
        &["- a\n- b\n  1. "],
        &["- a\n- b\n  2. "],
    ),
    (
        "C2b",
        "- a\n  - b\n  9. ",
        Means::Outdented(1),
        &["- a\n- b\n  1. "],
        &["- a\n- b\n  9. "],
    ),
    (
        "C2c",
        "- a\n  - \n  9. ",
        Means::Added(0),
        &["- a\n- \n  1. "],
        &["- a\n- \n  9. "],
    ),
    (
        "C3",
        "1. a\n   01. x\n2. b",
        Means::Indented(&[2]),
        &["1. a\n   01. x\n   02. b"],
        &["1. a\n   01. x\n   2. b"],
    ),
    (
        "C4",
        "1. a\n2. b",
        Means::Added(0),
        &["1. a\n2. \n3. b"],
        &["1. a\n2. \n2. b"],
    ),
    (
        "C5",
        "1. a\n   - \n   b\n   - ",
        Means::Added(0),
        &["1. a\n   - \n   b\n2. "],
        &["1. a\n   - \n   b\n3. "],
    ),
    (
        "C5b",
        "1. a\n   2. \n   b\n   - ",
        Means::Added(0),
        &["1. a\n   2. \n   b\n2. "],
        &["1. a\n   2. \n   b\n3. ", "1. a\n   2. \n   b\n7. "],
    ),
    (
        "C6",
        "8. a\n9. \n10. c",
        Means::Removed(1),
        &["8. a\n9. c"],
        &["8. a\n09. c", "8. a\n10. c"],
    ),
    (
        "C7",
        "8. a\n   01. b",
        Means::Outdented(1),
        &["8. a\n9. b"],
        &["8. a\n09. b"],
    ),
    (
        "C8",
        "5. a\n9. b",
        Means::Removed(0),
        &["a\n1. b"],
        &["a\n9. b"],
    ),
    (
        "C9",
        "- a\n- \n  ```\n  x\n  ```\n  3. c",
        Means::Removed(1),
        &["- a\n  ```\n  x\n  ```\n  3. c"],
        &["- a\n  ```\n  x\n  ```\n  1. c"],
    ),
    (
        "C9b",
        "- a\n- \n  ***\n  3. c",
        Means::Removed(1),
        &["- a\n  ***\n  3. c"],
        &["- a\n  ***\n  1. c"],
    ),
    (
        "C10",
        "1. a\n2. b\n9. c\n10. d",
        Means::Indented(&[1, 2]),
        &["1. a\n   1. b\n   2. c\n2. d"],
        &[
            "1. a\n   1. b\n   9. c\n2. d",
            "1. a\n   1. b\n   9. c\n10. d",
            "1. a\n   1. b\n   2. c\n10. d",
        ],
    ),
    (
        "C11",
        "1. a\n   1. x\n2. b\n5. c",
        Means::Indented(&[2, 3]),
        &["1. a\n   1. x\n   2. b\n   3. c"],
        &["1. a\n   1. x\n   2. b\n   5. c"],
    ),
    (
        "C12",
        "- a\n  1. b\n  2. c\n  9. d",
        Means::Outdented(1),
        &["- a\n- b\n  1. c\n  9. d"],
        &["- a\n- b\n  1. c\n  2. d"],
    ),
    (
        "C13",
        "- a\n  1. b\n  02. c\n  03. d",
        Means::Outdented(1),
        &["- a\n- b\n  01. c\n  02. d"],
        &["- a\n- b\n  1. c\n  2. d"],
    ),
    (
        "C14",
        "999999998. a\n999999999. b",
        Means::Added(0),
        &[],
        &[
            "999999998. a\n999999999. \n999999999. b",
            "999999998. a\n999999999. \n1000000000. b",
        ],
    ),
    (
        "C14b",
        "999999998. a\n5. b",
        Means::Added(0),
        &["999999998. a\n999999999. \n5. b"],
        &[],
    ),
    (
        "C15",
        "0. a\n1. b",
        Means::Removed(0),
        &["a\n1. b"],
        &["a\n0. b"],
    ),
    (
        "C15b",
        "0. a\n\n1. b",
        Means::Removed(0),
        &["a\n\n0. b"],
        &["a\n\n1. b"],
    ),
    (
        "C15c",
        "0. a\n1. b",
        Means::Added(0),
        &["0. a\n1. \n2. b"],
        &["0. a\n1. \n1. b"],
    ),
    (
        "C16",
        "1. a\n2. b\n3) c",
        Means::Added(0),
        &["1. a\n2. \n3. b\n3) c"],
        &["1. a\n2. \n3. b\n4) c", "1. a\n2. \n2. b\n3) c"],
    ),
    (
        "C17",
        "98. a\n99. b\n    1. x",
        Means::Added(0),
        &[
            "98. a\n99. \n100. b\n     1. x",
            "98. a\n99. \n100. b\n    1. x",
        ],
        &[
            "98. a\n99. \n0100. b\n      1. x",
            "98. a\n99. \n99. b\n    1. x",
        ],
    ),
    (
        "C17b",
        "98. a\n99. \n100. b\n     1. x",
        Means::Removed(1),
        &["98. a\n99. b\n    1. x"],
        &["98. a\n099. b\n     1. x", "98. a\n100. b\n     1. x"],
    ),
    (
        "C17c",
        "08. a\n09. b\n10. c",
        Means::Added(0),
        &["08. a\n09. \n10. b\n11. c"],
        &["08. a\n9. \n10. b\n11. c", "08. a\n09. \n09. b\n10. c"],
    ),
    (
        "C17d",
        "008. a\n009. b\n010. c",
        Means::Added(0),
        &["008. a\n009. \n010. b\n011. c"],
        &["008. a\n009. \n009. b\n010. c"],
    ),
    (
        "C17e",
        "099. a\n100. b",
        Means::Added(0),
        &["099. a\n100. \n101. b"],
        &["099. a\n0100. \n101. b", "099. a\n100. \n100. b"],
    ),
    (
        "C17f",
        "09. a\n10. b",
        Means::Added(0),
        &["09. a\n10. \n11. b"],
        &["09. a\n10. \n10. b"],
    ),
    (
        "C18",
        "> 1. a\n>    1. x\n>    2. y\n> 2. b",
        Means::Added(1),
        &["> 1. a\n>    1. x\n>    2. \n>    3. y\n> 2. b"],
        &["> 1. a\n>    1. x\n>    2. \n>    2. y\n> 2. b"],
    ),
    (
        "C21",
        "> 5. a\n> 6. b",
        Means::Removed(0),
        &["> a\n> 1. b"],
        &["> a\n> 5. b"],
    ),
    (
        "C21b",
        "> 5. a\n>\n> 6. b",
        Means::Removed(0),
        &["> a\n>\n> 5. b"],
        &["> a\n>\n> 1. b", "> a\n>\n> 6. b"],
    ),
    (
        "C22",
        "1. a\n   1. b\n   2. c\n2. d",
        Means::Outdented(1),
        &["1. a\n2. b\n   1. c\n3. d"],
        &["1. a\n2. b\n   1. c\n2. d"],
    ),
    (
        "C23",
        "1) a\n   1. x\n2) b",
        Means::Indented(&[2]),
        &["1) a\n   1. x\n   2. b"],
        &["1) a\n   1. x\n   2) b"],
    ),
    (
        "C29",
        "1. a\n5. \n6. b",
        Means::Removed(1),
        &["1. a\n\n2. b"],
        &["1. a\n\n6. b"],
    ),
    (
        "C30",
        "1. a\n2. b",
        Means::Added(0),
        &["1. a\n2. \n3. b"],
        &["1. a\n2. \n2. b"],
    ),
    (
        "C31",
        "1. a\n2. \n3. b",
        Means::Removed(1),
        &["1. a\n\n2. b"],
        &["1. a\n\n3. b"],
    ),
    (
        "C31b",
        "1. a\n- \n1. b",
        Means::Removed(1),
        &["1. a\n\n1. b"],
        &["1. a\n\n2. b"],
    ),
    (
        "C32",
        "5. a\n   z\n6. b",
        Means::Removed(0),
        &["a\nz\n1. b"],
        &["a\nz\n5. b"],
    ),
    (
        "C33",
        "5. a\n\n   z\n6. b",
        Means::Removed(0),
        &["a\n\nz\n1. b"],
        &["a\n\nz\n5. b"],
    ),
    (
        "C34",
        "1. a\n9) [x] \n10) [x] ",
        Means::Removed(1),
        &["1. a\n9) [x] "],
        &["1. a\n1) [x] ", "1. a\n10) [x] "],
    ),
];

#[test]
fn the_red_teams_hand_cases_read_as_the_decisions_say() {
    let mut wrong = Vec::new();
    for &(id, text, means, accepted, rejected) in HAND {
        let want = match means {
            Means::Added(at) => added(text, at),
            Means::Removed(at) => removed(text, at),
            Means::Indented(run) => indented_run(text, run),
            Means::Outdented(at) => outdented_at(text, at),
        };
        let outputs = accepted.iter().map(|new| (new, true));
        for (new, accept) in outputs.chain(rejected.iter().map(|new| (new, false))) {
            let verdict = judged(text, new, &want);
            if verdict.is_ok() != accept {
                wrong.push(format!("{id} {new:?}: {verdict:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
