//! Highlighting colours a fenced block's code by token class (code highlighting spec, S1a).

use std::sync::Arc;
use std::time::Instant;

use gpui::{Hsla, TestAppContext, VisualTestContext, WindowHandle};
use inkra_highlight::MAIN_THREAD_BUDGET;
use inkra_vault::mem_fs::MemFs;

use super::decorations::opened;
use super::features::switch;
use super::{at, editor, open, vault_switches};
use crate::decorations;
use crate::editor::layout::{line_build_count, line_shape_count};
use crate::feature::Catalog;
use crate::highlighting;
use crate::settings::Switches;
use crate::shell::AppShell;
use crate::test_support;
use crate::theme::{self, ColorToken};

static CATALOG: Catalog = Catalog::new(&[&highlighting::MANIFEST]);

const K: ColorToken = ColorToken::SyntaxKeyword;

/// The note's colours, as offsets and tokens.
fn marks(
    window: WindowHandle<AppShell>,
    cx: &mut VisualTestContext,
) -> Vec<(usize, usize, ColorToken)> {
    let buffer = editor(&window, cx).read_with(cx, |editor, _| editor.buffer().clone());
    cx.update(|_, cx| {
        let len = buffer.read(cx).len();
        decorations::drawn(&buffer, cx)
            .colors_in(at(0)..len)
            .into_iter()
            .map(|(range, token)| (range.start.get(), range.end.get(), token))
            .collect()
    })
}

#[gpui::test]
fn a_rust_block_colours_its_keywords_and_leaves_prose(cx: &mut gpui::TestAppContext) {
    let (_, window, mut visual) = opened(cx, &CATALOG, "prose fn here\n\n```rust\nlet mut\n```\n");

    assert_eq!(
        marks(window, &mut visual),
        [
            (23, 26, ColorToken::SyntaxKeyword),
            (27, 30, ColorToken::SyntaxKeyword)
        ]
    );
    let editor = editor(&window, &mut visual);
    let (shown, runs, keyword, code) = visual.update(|_, cx| {
        let colors = &theme::current(cx).colors;
        let (shown, runs) = editor.read(cx).line_colors(3);
        (
            shown,
            runs,
            Hsla::from(colors.syntax_keyword),
            Hsla::from(colors.md_code_block),
        )
    });
    assert_eq!(shown, "let mut");
    assert_eq!(runs, [(3, keyword), (1, code), (3, keyword)]);
}

/// The colours of `text` once opened.
fn coloured(cx: &mut TestAppContext, text: &str) -> Vec<(usize, usize, ColorToken)> {
    let (_, window, mut visual) = opened(cx, &CATALOG, text);
    marks(window, &mut visual)
}

#[gpui::test]
fn a_quote_block_with_an_empty_line_colours_its_content_not_its_prefix(cx: &mut TestAppContext) {
    let marks = coloured(cx, "> ```rust\n> let\n>\n> mut\n> ```\n");

    assert_eq!(marks, [(12, 15, K), (20, 23, K)]);
}

#[gpui::test]
fn comments_strings_and_lifetimes_colour_and_skip_the_quote_prefix(cx: &mut TestAppContext) {
    let marks = coloured(
        cx,
        "> ```rust\n> // c\n> let s = \"a\n> b\";\n> fn f<'a>() {}\n> ```\n",
    );

    let (comment, string, ty, p) = (
        ColorToken::SyntaxComment,
        ColorToken::SyntaxString,
        ColorToken::SyntaxType,
        ColorToken::SyntaxPunctuation,
    );
    assert_eq!(
        marks,
        [
            (12, 16, comment),
            (19, 22, K),
            (25, 26, ColorToken::SyntaxOperator),
            (27, 29, string),
            (32, 34, string),
            (34, 35, p),
            (38, 40, K),
            (41, 42, ColorToken::SyntaxFunction),
            (42, 43, p),
            (43, 45, ty),
            (45, 46, p),
            (46, 47, p),
            (47, 48, p),
            (49, 50, p),
            (50, 51, p)
        ]
    );
}

#[gpui::test]
fn constants_properties_calls_and_macros_colour(cx: &mut TestAppContext) {
    let marks = coloured(cx, "```rust\nconst MAX\np.x\nv.len()\nprintln!(\n```\n");

    let (function, dot, p) = (
        ColorToken::SyntaxFunction,
        ColorToken::SyntaxOperator,
        ColorToken::SyntaxPunctuation,
    );
    assert_eq!(
        marks,
        [
            (8, 13, K),
            (14, 17, ColorToken::SyntaxConstant),
            (19, 20, dot),
            (20, 21, ColorToken::SyntaxProperty),
            (23, 24, dot),
            (24, 27, function),
            (27, 28, p),
            (28, 29, p),
            (30, 38, function),
            (38, 39, p)
        ]
    );
}

#[gpui::test]
fn attributes_punctuation_and_operators_colour(cx: &mut TestAppContext) {
    let marks = coloured(cx, "```rust\n#[derive(Debug)]\na -> b;\n```\n");

    let attribute = ColorToken::SyntaxAttribute;
    assert_eq!(
        marks,
        [
            (8, 10, attribute),
            (10, 16, attribute),
            (16, 17, attribute),
            (17, 22, attribute),
            (22, 23, attribute),
            (23, 24, attribute),
            (27, 29, ColorToken::SyntaxOperator),
            (31, 32, ColorToken::SyntaxPunctuation)
        ]
    );
}

#[gpui::test]
fn a_list_item_block_with_an_empty_line_colours_its_content_not_its_indent(
    cx: &mut TestAppContext,
) {
    let marks = coloured(cx, "- a\n\n  ```rust\n  let\n\n  mut\n  ```\n");

    assert_eq!(marks, [(17, 20, K), (24, 27, K)]);
}

#[gpui::test]
fn an_indented_fence_colours_its_content(cx: &mut TestAppContext) {
    let marks = coloured(cx, "  ```rust\n  let\n  ```\n");

    assert_eq!(marks, [(12, 15, K)]);
}

#[gpui::test]
fn no_known_language_means_no_colour(cx: &mut TestAppContext) {
    let marks = coloured(cx, "```nope\nlet\n```\n\n```\nlet\n```\n\n    let\n");

    assert_eq!(marks, []);
}

#[gpui::test]
fn the_info_word_matches_in_any_case(cx: &mut TestAppContext) {
    let marks = coloured(cx, "```RS\nlet\n```\n");

    assert_eq!(marks, [(6, 9, K)]);
}

#[gpui::test]
fn the_fence_text_is_never_lexed(cx: &mut TestAppContext) {
    let (_, window, mut visual) = opened(cx, &CATALOG, "```rs mut\nlet\n```\n");

    assert_eq!(marks(window, &mut visual), [(10, 13, K)]);
    visual.simulate_keystrokes("cmd-up");
    let editor = editor(&window, &mut visual);
    let (shown, runs, marker) = visual.update(|_, cx| {
        let (shown, runs) = editor.read(cx).line_colors(0);
        (shown, runs, Hsla::from(theme::current(cx).colors.md_marker))
    });
    assert_eq!(shown, "```rs mut");
    assert!(runs.iter().all(|(_, color)| *color == marker), "{runs:?}");
}

#[gpui::test]
fn typing_recolours_the_block(cx: &mut TestAppContext) {
    let (_, window, mut visual) = opened(cx, &CATALOG, "```rust\nle\n```\n");
    assert_eq!(marks(window, &mut visual), []);

    visual.simulate_keystrokes("cmd-up down right right");
    visual.simulate_input("t");
    visual.run_until_parked();

    assert_eq!(marks(window, &mut visual), [(8, 11, K)]);
}

/// The keystroke recolours one `let`, so the publish's range holds its line only.
#[gpui::test]
fn typing_in_a_large_block_with_colours_rebuilds_one_line(cx: &mut TestAppContext) {
    let text = format!("a\n\n```rust\n{}```\n\nb\n", "let x = 1;\n".repeat(50));
    let (_, window, mut visual) = opened(cx, &CATALOG, &text);
    visual.simulate_keystrokes("cmd-up down down down down right");
    visual.run_until_parked();
    let coloured = marks(window, &mut visual).len();

    let before = line_build_count();
    visual.simulate_input("y");
    visual.run_until_parked();

    assert_eq!(line_build_count() - before, 1);
    assert_eq!(
        marks(window, &mut visual).len(),
        coloured - 1,
        "`lyet` is no keyword"
    );
}

/// The quote recolours every line below it to the block's end; only its own line's text changed,
/// so only it goes back to `shape_text` (incremental layout spec, D13).
#[gpui::test]
fn a_quote_in_a_block_hands_only_its_line_to_shape_text(cx: &mut TestAppContext) {
    let text = format!("```rust\n{}```\n", "let x = 1;\n".repeat(20));
    let (_, window, mut visual) = opened(cx, &CATALOG, &text);
    visual.simulate_keystrokes("cmd-up down");
    visual.run_until_parked();
    let coloured = marks(window, &mut visual);

    let before = line_shape_count();
    visual.simulate_input("\"");
    visual.run_until_parked();

    assert_eq!(line_shape_count() - before, 1);
    assert_ne!(marks(window, &mut visual), coloured, "the string recolours");
}

#[gpui::test]
fn a_changed_info_word_clears_the_block(cx: &mut TestAppContext) {
    let (_, window, mut visual) = opened(cx, &CATALOG, "```rust\nlet\n```\n");
    assert_eq!(marks(window, &mut visual), [(8, 11, K)]);

    let buffer =
        editor(&window, &mut visual).read_with(&visual, |editor, _| editor.buffer().clone());
    buffer.update(&mut visual, |buffer, cx| {
        buffer.transact_at(Instant::now(), |buffer| buffer.delete(at(6)..at(7)));
        cx.notify();
    });
    visual.run_until_parked();

    assert_eq!(marks(window, &mut visual), []);
}

#[gpui::test]
fn each_block_colours_and_the_prose_between_stays_plain(cx: &mut TestAppContext) {
    let marks = coloured(cx, "```rust\nlet\n```\nfn prose\n```rust\nmut\n```\n");

    assert_eq!(marks, [(8, 11, K), (33, 36, K)]);
}

#[gpui::test]
fn switching_the_feature_off_clears_the_colours_and_on_restores_them(cx: &mut TestAppContext) {
    let (fs, window, mut visual) = opened(cx, &CATALOG, "```rust\nlet\n```\n");
    let editor = editor(&window, &mut visual);
    let runs = |visual: &mut VisualTestContext| {
        editor.read_with(visual, |editor, _| editor.line_colors(1).1)
    };
    let code = visual.update(|_, cx| Hsla::from(theme::current(cx).colors.md_code_block));
    let coloured = runs(&mut visual);
    assert_eq!(marks(window, &mut visual), [(8, 11, K)]);

    switch(&fs, "highlighting", false, &mut visual);
    assert_eq!(marks(window, &mut visual), []);
    assert_eq!(runs(&mut visual), [(3, code)]);

    switch(&fs, "highlighting", true, &mut visual);
    assert_eq!(marks(window, &mut visual), [(8, 11, K)]);
    assert_eq!(runs(&mut visual), coloured);
}

/// Highlighting's switch as `settings.json` gives it.
fn highlighting_on(on: bool) -> Switches {
    let fs = MemFs::new();
    let file = format!(r#"{{"features":{{"highlighting":{on}}}}}"#);
    fs.insert_file("/vault/.inkra/settings.json", file);
    vault_switches(&fs)
}

/// The shell's switch, applied now, with no task run after it.
fn apply(window: WindowHandle<AppShell>, on: bool, cx: &mut VisualTestContext) {
    window
        .update(cx, |shell, window, cx| {
            shell.apply_switches(&highlighting_on(on), window, cx);
        })
        .unwrap();
}

/// A block over the main thread's budget, coloured, then edited so that its lex is in flight: the
/// typed `fn` at 12..14 waits for the task. Returns the text.
fn lexing(
    cx: &mut TestAppContext,
) -> (
    Arc<MemFs>,
    WindowHandle<AppShell>,
    VisualTestContext,
    String,
) {
    let note = format!(
        "```rust\n{}```\n",
        "let x = 1;\n".repeat(MAIN_THREAD_BUDGET / 11)
    );
    let (fs, window, mut visual) = opened(cx, &CATALOG, &note);
    let buffer =
        editor(&window, &mut visual).read_with(&visual, |editor, _| editor.buffer().clone());
    buffer.update(&mut visual, |buffer, cx| {
        buffer.transact_at(Instant::now(), |buffer| buffer.insert(at(12), "fn "));
        cx.notify();
    });
    assert!(!marks(window, &mut visual).contains(&(12, 14, K)));
    let text = visual.update(|_, cx| buffer.read(cx).text().to_owned());
    (fs, window, visual, text)
}

/// A task that outlived its feature would land on an off layer: in a debug build its landing
/// panics, in release it relexes forever.
#[gpui::test]
fn switching_off_while_a_block_lexes_ends_its_task(cx: &mut TestAppContext) {
    let (_, window, mut visual, _) = lexing(cx);

    apply(window, false, &mut visual);

    let parked = (0..1_000).any(|_| !visual.executor().tick());
    assert!(parked, "a task outlived its feature");
    assert_eq!(marks(window, &mut visual), []);
}

/// Coloured as the same text opened afresh in another note of the shell.
#[gpui::test]
fn switching_off_and_on_while_a_block_lexes_colours_it_once_settled(cx: &mut TestAppContext) {
    let (fs, window, mut visual, text) = lexing(cx);

    apply(window, false, &mut visual);
    apply(window, true, &mut visual);
    visual.run_until_parked();

    let coloured = marks(window, &mut visual);
    assert!(coloured.contains(&(12, 14, K)));
    let notes = window
        .update(&mut visual, |shell, _, _| shell.notes.clone())
        .unwrap();
    fs.insert_file("/vault/b.md", text);
    visual.run_until_parked();
    let b = test_support::entry_id(&notes, &mut visual, "b");
    open(&window, &mut visual, b);
    visual.run_until_parked();
    assert_eq!(coloured, marks(window, &mut visual));
}
