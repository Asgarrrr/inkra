//! One keystroke's or one caret move's `shape_document` on notes of 300 to 630 KB, and each key of
//! a quoted `x` typed in a lone code block, and a bind of 4.2 MB, and a dense note's bind with its
//! shapes cached, real text system (incremental layout spec, D11).
//!
//!   cargo bench -p inkra-app --features bench --bench layout -- --quick

use std::cell::RefCell;
use std::fmt;
use std::rc::Rc;

use gpui::{App, BenchAppContext, Task, Window};
use inkra_app::bench::Typing;

const CODE: &str = include_str!("../../highlight/benches/fixtures/rust-5000.txt");

const PROSE: &str = "## A section heading\n\nPlain prose with **strong**, *emphasis* and `code`, then a [link](https://example.com) and a [[Wiki Page|wikilink]].\nA second line of the same paragraph, long enough to wrap once at seventy columns or so.\n\n> A quote with *emphasis*.\n\n- a bullet with **bold**\n- [ ] a task\n\n";

/// A quarter of a dense line: ten hidden ranges in about 100 B.
const DENSE: &str = "Some **strong** and *em* with `code`, a [link](https://example.com) and [[Wiki Page|alias]] then ";

struct Case {
    name: String,
    text: String,
    caret: usize,
    colours: bool,
    /// The caret moves between `caret` and this byte rather than typing.
    jump: Option<usize>,
}

impl fmt::Display for Case {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let colours = if self.colours { "colours" } else { "plain" };
        write!(formatter, "{}/{colours}", self.name)
    }
}

impl Case {
    /// The caret sits inside the first `needle` past `fraction` of the text.
    ///
    /// # Panics
    ///
    /// If no `needle` follows that point.
    fn new(name: String, text: String, needle: &str, fraction: usize, colours: bool) -> Self {
        Self {
            caret: inside(&name, &text, needle, fraction),
            name,
            text,
            colours,
            jump: None,
        }
    }

    /// The caret moves between its byte and the first `needle` past `fraction` of the text.
    ///
    /// # Panics
    ///
    /// If no `needle` follows that point.
    fn jumping(self, needle: &str, fraction: usize) -> Self {
        Self {
            jump: Some(inside(&self.name, &self.text, needle, fraction)),
            ..self
        }
    }
}

/// The middle of the first `needle` past `fraction` of `text`.
///
/// # Panics
///
/// If no `needle` follows that point.
fn inside(name: &str, text: &str, needle: &str, fraction: usize) -> usize {
    let from = text.ceil_char_boundary(text.len() * fraction / 100);
    let found = from
        + text[from..]
            .find(needle)
            .unwrap_or_else(|| panic!("no {needle:?} past {fraction}% of {name}"));
    found + needle.len() / 2
}

/// Whole fixture lines from `*from`, at least `bytes` long, wrapping round.
fn code(from: &mut usize, bytes: usize) -> String {
    let mut out = String::new();
    while out.len() < bytes {
        if *from >= CODE.len() {
            *from = 0;
        }
        let end = CODE[*from..]
            .find('\n')
            .map_or(CODE.len(), |at| *from + at + 1);
        out.push_str(&CODE[*from..end]);
        *from = end;
    }
    out
}

/// A title, then `blocks` × (a prose section, a Rust block): about 528 B each.
fn many_blocks(blocks: usize) -> String {
    let mut text = String::from("# Title\n\n");
    let mut from = 0;
    for _ in 0..blocks {
        text.push_str(PROSE);
        text.push_str("```rust\n");
        text.push_str(&code(&mut from, 500 - PROSE.len() - 12));
        text.push_str("```\n\n");
    }
    text
}

/// About 200 KB of prose, then one Rust block of at least `kib` KiB of code, under `BLOCK_LIMIT`.
fn one_block(kib: usize) -> String {
    let mut text = String::from("# Title\n\n");
    while text.len() < 200_000 {
        text.push_str(PROSE);
    }
    text.push_str("```rust\n");
    text.push_str(&code(&mut 0, kib << 10));
    text.push_str("```\n");
    text
}

/// About 500 KB of prose alone: about 30,000 conceals, none in a block.
fn prose() -> String {
    let mut text = String::from("# Title\n\n");
    while text.len() < 500_000 {
        text.push_str(PROSE);
    }
    text
}

/// `lines` lines of four `DENSE` each, about 390 B and 40 hidden ranges, each ending with its number
/// so that no two repeat.
fn dense(lines: usize) -> String {
    let line = DENSE.repeat(4);
    let mut text = String::new();
    for number in 0..lines {
        text.push_str(&line);
        text.push_str(&number.to_string());
        text.push('\n');
    }
    text
}

fn cases() -> Vec<Case> {
    [true, false]
        .into_iter()
        .flat_map(|colours| {
            let blocks = [100, 250].into_iter().flat_map(move |kib| {
                [
                    Case::new(
                        format!("one-block-{kib}k-prose"),
                        one_block(kib),
                        "Plain prose",
                        20,
                        colours,
                    ),
                    Case::new(
                        format!("one-block-{kib}k-code"),
                        one_block(kib),
                        "fn ",
                        70,
                        colours,
                    ),
                    Case::new(
                        format!("one-block-{kib}k-caret"),
                        one_block(kib),
                        "Plain prose",
                        20,
                        colours,
                    )
                    .jumping("fn ", 70),
                ]
            });
            let sections = Case::new(
                "1000-blocks-prose".to_owned(),
                many_blocks(1000),
                "Plain prose",
                50,
                colours,
            );
            let caret = Case::new(
                "prose-caret".to_owned(),
                prose(),
                "Plain prose",
                20,
                colours,
            )
            .jumping("Plain prose", 70);
            let dense = Case::new(
                "1600-dense-lines".to_owned(),
                dense(1600),
                "strong",
                50,
                colours,
            );
            [sections, caret, dense].into_iter().chain(blocks)
        })
        .collect()
}

/// Draws two empty frames, so gpui's line cache holds only the shapes the note still holds: in the
/// app, a line shaped two frames ago that nothing holds is gone from it, and else every iteration
/// after the first would time cache hits.
fn forget_shapes(window: &mut Window, cx: &mut App) {
    for _ in 0..2 {
        window.draw(cx).clear(cx);
    }
}

#[gpui::bench(inputs = cases(), input_name = "case", group = "layout/frame", sample_size = 10)]
fn frame(case: &Case, cx: &mut BenchAppContext) {
    let mut window = cx.add_empty_window();
    let typing =
        window.update(|window, _| Typing::new(case.text.clone(), case.caret, case.colours, window));
    let typing = Rc::new(RefCell::new(typing));
    let mut away = case.jump;
    cx.bench_batched_task(
        {
            let (typing, mut window) = (Rc::clone(&typing), window.clone());
            move |_| {
                let mut typing = typing.borrow_mut();
                match away.as_mut() {
                    Some(away) => *away = typing.move_caret(*away),
                    None => typing.keystroke("x"),
                }
                window.update(forget_shapes);
            }
        },
        move |(), _| {
            window.update(|window, _| typing.borrow_mut().shape(window));
            Task::ready(())
        },
    );
}

/// The keys typed at the start of a lone block's code: a quote that opens a string to the block's
/// end, a letter inside it, and the quote that closes it.
const QUOTED: [(&str, &str); 3] = [("open", "\""), ("inside", "x"), ("close", "\"")];

const LONE_HEAD: &str = "# Title\n\n```rust\n";

/// The key at `step` of `QUOTED`, typed into a title and one Rust block of at least `kib` KiB.
struct Quoted {
    kib: usize,
    step: usize,
    text: String,
}

impl fmt::Display for Quoted {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}k-block/{}", self.kib, QUOTED[self.step].0)
    }
}

impl Quoted {
    /// The note, coloured and shaped after the keys before `step`, with the key at `step` typed.
    fn typed(&self, window: &mut Window) -> Typing {
        let mut typing = Typing::new(self.text.clone(), LONE_HEAD.len(), true, window);
        for (_, key) in &QUOTED[..self.step] {
            typing.keystroke(key);
            typing.shape(window);
        }
        typing.keystroke(QUOTED[self.step].1);
        typing
    }
}

fn quoted() -> Vec<Quoted> {
    [8, 64]
        .into_iter()
        .flat_map(|kib| {
            let text = format!("{LONE_HEAD}{}```\n", code(&mut 0, kib << 10));
            (0..QUOTED.len()).map(move |step| Quoted {
                kib,
                step,
                text: text.clone(),
            })
        })
        .collect()
}

/// The frame after one key whose colours have landed: the quotes recolour every line below them.
#[gpui::bench(inputs = quoted(), input_name = "case", group = "layout/quote", sample_size = 10)]
fn quote(case: &Quoted, cx: &mut BenchAppContext) {
    let mut window = cx.add_empty_window();
    cx.bench_batched_task(
        {
            let mut window = window.clone();
            move |_| {
                window.update(|window, cx| {
                    let typing = case.typed(window);
                    forget_shapes(window, cx);
                    typing
                })
            }
        },
        move |typing, _| {
            window.update(|window, _| typing.shape(window));
            Task::ready(())
        },
    );
}

/// 7100 blocks, about 4.2 MB, whose lines repeat no more than a real note's: gpui shapes a repeated
/// line once a frame. Each prose line ends with its number. A code line ends with one space for each
/// earlier pass over the fixture, which adds no token; within a pass, lines repeat as code does.
fn bound() -> Vec<Case> {
    let (mut text, mut code, mut fenced) = (String::new(), 0, false);
    for (number, line) in many_blocks(7100).lines().enumerate() {
        text.push_str(line);
        if line.starts_with("```") {
            fenced = !fenced;
        } else if fenced {
            code += line.len() + 1;
            text.extend(std::iter::repeat_n(' ', code / CODE.len()));
        } else if !line.is_empty() {
            text.push(' ');
            text.push_str(&number.to_string());
        }
        text.push('\n');
    }
    vec![Case::new(
        "7100-blocks-distinct".to_owned(),
        text,
        "Plain prose",
        50,
        true,
    )]
}

/// A bind's first frame: the note laid out from scratch, as after opening it or switching to its tab.
#[gpui::bench(inputs = bound(), input_name = "case", group = "layout/bind", sample_size = 10)]
fn bind(case: &Case, cx: &mut BenchAppContext) {
    rebind(case, cx, forget_shapes);
}

fn walked() -> Vec<Case> {
    vec![Case::new(
        "1600-dense-lines".to_owned(),
        dense(1600),
        "strong",
        50,
        true,
    )]
}

/// A bind whose every shape hits gpui's line cache: the walk over the note without CoreText.
#[gpui::bench(inputs = walked(), input_name = "case", group = "layout/walk", sample_size = 10)]
fn walk(case: &Case, cx: &mut BenchAppContext) {
    rebind(case, cx, |_, _| {});
}

/// Lays the note out from scratch on each iteration, after `forget` on the window.
fn rebind(case: &Case, cx: &mut BenchAppContext, forget: fn(&mut Window, &mut App)) {
    let mut window = cx.add_empty_window();
    let typing =
        window.update(|window, _| Typing::new(case.text.clone(), case.caret, case.colours, window));
    let typing = Rc::new(RefCell::new(typing));
    cx.bench_batched_task(
        {
            let (typing, mut window) = (Rc::clone(&typing), window.clone());
            move |_| {
                typing.borrow_mut().unbind();
                window.update(forget);
            }
        },
        move |(), _| {
            window.update(|window, _| typing.borrow_mut().shape(window));
            Task::ready(())
        },
    );
}

gpui::bench_group!(benches, frame, quote, bind, walk);
gpui::bench_main!(benches);
