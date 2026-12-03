//! P0a and P0b on notes the generator rarely writes: lists across a quote boundary, and rule 6
//! above a fallback line (list editing spec, Tests).

use super::commits;
use super::skips::code_below;
use crate::parse;

/// Guard: the columns of a tab past its `>` that the quote leaves are indent, so `b` lies four
/// columns past the quote part and turns into code once `a`'s paragraph ends.
#[test]
fn code_below_counts_a_split_tabs_columns_past_the_quote() {
    let text = "> a\n>\t  b";
    assert!(code_below(text, &parse(text), 3));
    // A tab before the last `>` leaves two columns past the quote part, as indent.
    let text = "> > a\n>\t\t>   b";
    assert!(code_below(text, &parse(text), 5));
}

/// P0a and P0b on the lists a quote boundary keeps apart: the generator writes one quote prefix per
/// note, so it rarely reaches them.
#[test]
fn enter_between_lists_across_a_quote_boundary_commits_what_it_means() {
    for case in [
        "> 1. a\n\n- |\n\n1. b",
        "- a\n\n> - |\n\n- b",
        "> - a\n\n- |\n\n> - b",
        "> 1. a\n>\n> - |\n>\n> 1. b",
    ] {
        let caret = case.find('|').expect("a caret");
        commits(&case.replacen('|', "", 1), caret).unwrap_or_else(|error| panic!("{error}"));
    }
}

/// P0a, P0b and P4 on rule 6 above a fallback line: the fallback child the plan names opens (owner
/// decision of 2026-11-28).
#[test]
fn enter_above_a_fallback_line_commits_its_child() {
    for case in ["- a|\n  - ", "1. a|\n   1. ", "- a\n  - b|\n    - "] {
        let caret = case.find('|').expect("a caret");
        commits(&case.replacen('|', "", 1), caret).unwrap_or_else(|error| panic!("{error}"));
    }
}

/// P0a on an outdent whose new child lists, one in a quote, stay apart: two lists merge only in
/// one quote.
#[test]
fn enter_outdenting_above_a_quoted_list_commits_what_it_means() {
    let text = "2. \n      -\n   - \n   > - - ";
    commits(text, 11).unwrap_or_else(|error| panic!("{error}"));
}

/// P0b above a run of fallback lines: each opens once the first does, so the line that moves may
/// lie past the run, or be one of it the item above takes.
#[test]
fn enter_above_a_run_of_fallback_lines_refuses_on_a_known_limit() {
    for case in [
        "- a\n  a|\n  * \n  * \nz",
        "- a\n  a|\n  * \n  - \n    > q\n    >\n    > r",
        "- a|\n  * \n    - ",
    ] {
        let caret = case.find('|').expect("a caret");
        commits(&case.replacen('|', "", 1), caret).unwrap_or_else(|error| panic!("{error}"));
    }
}
