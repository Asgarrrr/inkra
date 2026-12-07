//! The narrowed judge against the whole one: on every candidate, the same conditions fail (list
//! editing spec, D10, the narrowing; Tests).

use std::ops::Range;

use inkra_text::{ByteOffset, Hunk};
use proptest::prelude::*;

use super::{
    Added, COPIES, Candidate, Changed, Check, DIFFERENTIAL, Place, Plan, Removed, Who, Window,
    copy_for_parse, failed, failed_whole, failing,
};
use crate::list_edit::{Doc, continue_list, hunk, indent_items, notes, outdent_items};
use crate::splice::Map;
use crate::{ItemEdit, Markdown, parse};

/// Panics where the narrowed judge and the whole one fail different conditions on `candidate`.
pub(super) fn same_verdict(old: Doc<'_>, new: Doc<'_>, candidate: &Candidate) {
    let narrowed = failing(&Check::new(old, new, candidate));
    let whole = failing(&Check::within(old, new, candidate, Window::whole(old, new)));
    let window = Window::narrowed(old, new, &candidate.hunks, &candidate.plan);
    assert_eq!(
        narrowed, whole,
        "{:?} with {:?} in {window:?}",
        old.text, candidate.hunks
    );
}

/// While it lives, the judge checks every candidate against the whole judge.
struct Differential;

impl Differential {
    fn on() -> Self {
        DIFFERENTIAL.set(true);
        Self
    }
}

impl Drop for Differential {
    fn drop(&mut self) {
        DIFFERENTIAL.set(false);
    }
}

/// `↩` at `caret`, each candidate it judges checked whole too.
fn enter(text: &str, caret: usize) {
    let _on = Differential::on();
    COPIES.set(0);
    let _ = continue_list(text, &parse(text), ByteOffset::new(caret));
}

/// The plan that names what the result reads: each old item whose marker lands on a result item
/// is that item, each other result item is added, and each place is the result's.
fn read_plan(old: Doc<'_>, new: Doc<'_>, hunks: &[Hunk]) -> Plan {
    let (was, is) = (&old.markdown.structure.items, &new.markdown.structure.items);
    let mut map = Map::new(hunks);
    let mut olds: Vec<Option<usize>> = vec![None; is.len()];
    let mut removed = Vec::new();
    for (at, item) in was.iter().enumerate() {
        let landed = map.at(item.marker.get());
        match is.binary_search_by_key(&landed, |item| item.marker.get()) {
            Ok(to) if olds[to].is_none() => olds[to] = Some(at),
            _ => removed.push(Removed {
                item: at,
                heir: None,
            }),
        }
    }
    let mut added = 0;
    let who: Vec<Who> = olds
        .iter()
        .map(|old| {
            old.map_or_else(
                || {
                    added += 1;
                    Who::New(added - 1)
                },
                Who::Old,
            )
        })
        .collect();
    let mut plan = Plan {
        removed: removed.into_iter().collect(),
        ..Plan::default()
    };
    let mut changed = Vec::new();
    for (to, &item) in who.iter().enumerate() {
        let place = Place {
            parent: is[to].parent().map(|parent| who[parent]),
            previous: new.previous_sibling(to).map(|above| who[above]),
        };
        let Who::Old(at) = item else {
            plan.added.push(Added {
                marker: is[to].marker,
                place,
                takes: None,
            });
            continue;
        };
        let kept = Place {
            parent: was[at].parent().map(Who::Old),
            previous: old.previous_sibling(at).map(Who::Old),
        };
        let marker = map.replaces(was[at].marker.get()).then_some(is[to].marker);
        if marker.is_some() || place != kept {
            changed.push(Changed {
                item: at,
                marker,
                place: (place != kept).then_some(place),
                takes: None,
            });
        }
    }
    plan.changed = changed.into_iter().collect();
    plan
}

/// `⇥` and `⇧⇥` at `at`, each candidate checked whole too; an edit they commit judged again with
/// no plan and with the plan its result reads.
fn moves(text: &str, at: usize) -> Result<(), TestCaseError> {
    let markdown = parse(text);
    let old = Doc {
        text,
        markdown: &markdown,
    };
    let caret = ByteOffset::new(at)..ByteOffset::new(at);
    for command in [indent_items, outdent_items] {
        let on = Differential::on();
        let edit = command(text, &markdown, caret.clone());
        drop(on);
        let Some(ItemEdit::Edit(edit)) = edit else {
            continue;
        };
        let (copy, len) = copy_for_parse(text, &edit.hunks);
        let new = Doc {
            text: &copy[..len],
            markdown: &edit.parsed,
        };
        for plan in [Plan::default(), read_plan(old, new, &edit.hunks)] {
            let candidate = Candidate {
                hunks: edit.hunks.clone(),
                caret: edit.caret,
                plan,
            };
            prop_assert_eq!(
                failed(old, &candidate),
                failed_whole(old, &candidate),
                "{:?} at {} with {:?}",
                text,
                at,
                candidate.hunks
            );
        }
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig {
        max_global_rejects: 4096,
        max_local_rejects: 4096,
        ..ProptestConfig::with_cases(2000)
    })]

    #[test]
    fn enter_narrows_to_the_whole_judges_verdict((text, caret) in notes::case_with_blocks()) {
        enter(&text, caret);
    }

    #[test]
    fn enter_on_fallbacks_narrows_to_the_whole_judges_verdict(
        (text, caret) in notes::fallback_case()
    ) {
        enter(&text, caret);
    }

    #[test]
    fn tab_and_shift_tab_narrow_to_the_whole_judges_verdict(
        (text, at) in notes::case_with_blocks()
    ) {
        moves(&text, at)?;
    }

    #[test]
    fn tab_and_shift_tab_on_fallbacks_narrow_to_the_whole_judges_verdict(
        (text, at) in notes::fallback_case()
    ) {
        moves(&text, at)?;
    }

    #[test]
    fn enter_on_varied_forms_narrows_to_the_whole_judges_verdict(
        (text, caret) in notes::varied_case_with_blocks()
    ) {
        enter(&text, caret);
    }

    #[test]
    fn enter_on_varied_fallbacks_narrows_to_the_whole_judges_verdict(
        (text, caret) in notes::varied_fallback_case()
    ) {
        enter(&text, caret);
    }

    #[test]
    fn tab_and_shift_tab_on_varied_forms_narrow_to_the_whole_judges_verdict(
        (text, at) in notes::varied_case_with_blocks()
    ) {
        moves(&text, at)?;
    }

    #[test]
    fn tab_and_shift_tab_on_varied_fallbacks_narrow_to_the_whole_judges_verdict(
        (text, at) in notes::varied_fallback_case()
    ) {
        moves(&text, at)?;
    }
}

pub(super) fn edit(range: Range<usize>, text: &str) -> Hunk {
    hunk(range, text.to_owned())
}

/// The conditions both judges fail on `text` with `hunks` and `plan`, once they agree.
pub(super) fn agreed(text: &str, hunks: Vec<Hunk>, plan: Plan) -> Vec<u8> {
    let markdown: Markdown = parse(text);
    let doc = Doc {
        text,
        markdown: &markdown,
    };
    let candidate = Candidate {
        hunks,
        caret: ByteOffset::new(0),
        plan,
    };
    let whole = failed_whole(doc, &candidate);
    assert_eq!(failed(doc, &candidate), whole, "{text:?}");
    whole
}

/// The underline turns the paragraph above the hunk's line into a heading.
#[test]
fn a_setext_underline_rereads_the_paragraph_above() {
    assert_eq!(
        agreed("a\nb", vec![edit(2..3, "---")], Plan::default()),
        [3]
    );
    assert_eq!(
        agreed("- a\n  b", vec![edit(6..7, "===")], Plan::default()),
        [3]
    );
}

#[test]
fn a_delimiter_row_rereads_the_header_above() {
    assert_eq!(
        agreed("| a |\nx", vec![edit(6..7, "| - |")], Plan::default()),
        [3]
    );
}

/// A definition's destination may stand on the next line.
#[test]
fn a_definitions_next_line_rereads_its_label() {
    assert_eq!(
        agreed("[a]:\nx", vec![edit(5..6, "# h")], Plan::default()),
        [3]
    );
    assert_eq!(
        agreed("[a]:\n# h", vec![edit(5..8, "/u")], Plan::default()),
        [3]
    );
}

/// The first definition of a label has a leaf, a repeated one none: a definition the edit makes or
/// unmakes changes that far below.
#[test]
fn a_definition_the_edit_unmakes_gives_a_repeated_one_below_its_leaf() {
    let text = "[a]: /u\n\np\n\n[a]: /v";
    assert_eq!(agreed(text, vec![edit(0..0, "x")], Plan::default()), [3, 4]);
    let text = "x[a]: /u\n\np\n\n[a]: /v";
    assert_eq!(agreed(text, vec![edit(0..1, "")], Plan::default()), [3, 4]);
}

/// The lazy lines leave the item once its paragraph is a heading.
#[test]
fn lazy_lines_below_follow_the_paragraph_above() {
    assert_eq!(
        agreed("- a\nb\nc", vec![edit(2..2, "# ")], Plan::default()),
        [3]
    );
}

#[test]
fn an_html_block_runs_to_the_blank_line_below() {
    let text = "a\nb\nc\n\nd";
    assert_eq!(
        agreed(text, vec![edit(0..1, "<div>")], Plan::default()),
        [3]
    );
}

#[test]
fn a_fence_takes_every_line_below() {
    let text = "a\n\nb\n\nc";
    assert_eq!(
        agreed(text, vec![edit(0..1, "```")], Plan::default()),
        [3, 4]
    );
}

/// Without the blank line, the indented lines continue the paragraph.
#[test]
fn indented_code_below_joins_a_paragraph_it_touches() {
    let text = "p\n\n    x\n    y";
    assert_eq!(agreed(text, vec![edit(2..3, "")], Plan::default()), [3]);
}

/// With no closing line, the front matter reads as markdown from the note's first line.
#[test]
fn front_matter_rereads_from_the_notes_start() {
    let text = "---\na: b\n---\nx";
    assert_eq!(
        agreed(text, vec![edit(9..12, "x")], Plan::default()),
        [3, 4]
    );
}

/// The closing line the edit writes makes front matter of every line above it.
#[test]
fn a_closing_line_below_makes_front_matter_from_the_notes_start() {
    let text = "---\n- a\n\np\nq";
    assert_eq!(
        agreed(text, vec![edit(11..12, "---")], Plan::default()),
        [1]
    );
}

/// The blank line makes the list loose, the lists' items below the window included.
#[test]
fn a_list_made_loose_keeps_its_leaves_below() {
    let text = "- a\n- b\n- c\n- d\n- e";
    assert_eq!(
        agreed(text, vec![edit(4..4, "\n")], Plan::default()),
        Vec::<u8>::new()
    );
}

/// pulldown-cmark's text event leaves out an escape's backslash; the leaf below the window starts
/// at it in a tight list as in a loose one.
#[test]
fn a_list_made_loose_keeps_an_escape_led_paragraph_below() {
    let text = "- a\n- \n- b\n- c\n- \\*d";
    let _on = Differential::on();
    assert!(continue_list(text, &parse(text), ByteOffset::new(6)).is_some());
    moves("- a\n  - b\n\n  - c\n- d\n- e\n- \\*f", 16).unwrap();
}

/// The closing line's scan reads raw lines to the note's end: splitting it unmakes front matter that
/// opened in a container, several leaves above the window.
#[test]
fn a_closing_line_split_unmakes_front_matter_in_a_container_above() {
    for (text, caret) in [
        ("* ---\n  x\n\n- a\n...", 16),
        ("> ---\n> x\n\n- a\n...", 16),
        ("- a\n  > ---\n  > x\n\n- b\n...", 25),
        ("> ---\n> x\n\n- a\n  b\n...", 21),
    ] {
        enter(text, caret);
    }
}
