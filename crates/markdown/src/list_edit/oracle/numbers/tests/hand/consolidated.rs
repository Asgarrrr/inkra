//! Section 6 of `l4/D6-consolidated.md`, its examples numbered in order. Examples 1, 3, 5, 6, 8, 9,
//! 11, 12, 14 to 17, 20, 21 and 23 are hand rows already: C8, B19, H7b, H5f, B1, C12, H1d, H12,
//! B3, C3, H1, C13, C29, H9 and C6.

use super::{Case, Means};

/// Each example with its stated output and a rejected neighbour.
pub(super) const CONSOLIDATED: &[Case] = &[
    (
        "6.2",
        "5. a\n\n6. b",
        Means::Removed(0),
        &["a\n\n5. b"],
        &["a\n\n6. b", "a\n\n1. b"],
    ),
    (
        "6.4",
        "5. a\n6. ",
        Means::Removed(0),
        &["a\n1. "],
        &["a\n5. ", "a\n6. "],
    ),
    (
        "6.7",
        "1. > q\nz\n   9. b",
        Means::Removed(0),
        &["> q\nz\n9. b"],
        &["> q\nz\n1. b"],
    ),
    (
        "6.10",
        "- a\n  1. b\n     1. x\n  5. c",
        Means::Outdented(&[1]),
        &["- a\n- b\n  1. x\n  2. c"],
        &["- a\n- b\n  1. x\n  5. c", "- a\n- b\n  1. x\n  1. c"],
    ),
    (
        "6.13",
        "- a\n  - b\n\n  5. c\n  # h\n  7. d",
        Means::Outdented(&[1]),
        &["- a\n- b\n\n  5. c\n  # h\n  7. d"],
        &[
            "- a\n- b\n\n  5. c\n  # h\n  1. d",
            "- a\n- b\n\n  1. c\n  # h\n  7. d",
        ],
    ),
    (
        "6.18",
        "- p\n05. a\n06. b",
        Means::Removed(0),
        &["p\n1. a\n2. b"],
        &["p\n1. a\n02. b"],
    ),
    (
        "6.19",
        "> 99) a\n> 100) b c\n> 104) a",
        Means::Added(2),
        &["> 99) a\n> 100) b c\n> 104) \n> 105) a"],
        &["> 99) a\n> 100) b c\n> 101) \n> 102) a"],
    ),
    (
        "6.22",
        "1. a\n   1. x\n   2. y\n2. b",
        Means::Removed(0),
        &["a\n1. x\n2. y\n3. b"],
        &["a\n1. x\n2. y\n2. b"],
    ),
    (
        "6.24",
        "- a\n- \n  01. a",
        Means::Removed(1),
        &["- a\n  01. a"],
        &["- a\n  1. a"],
    ),
];
