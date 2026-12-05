//! A committed list command or `⌘L` hands its parse to `Parses`: with highlighting on, no caller
//! parses after it (list editing spec, D10, the seed).

use gpui::{TestAppContext, VisualTestContext, WindowHandle};

use super::decorations::opened;
use super::{at, editor};
use crate::editor::parses;
use crate::feature::Catalog;
use crate::highlighting;
use crate::shell::AppShell;
use crate::text_input::InputHost;

static CATALOG: Catalog = Catalog::new(&[&highlighting::MANIFEST]);

/// The misses `keys` cost, and whether the cached parse is a fresh parse of the text.
fn after(
    window: WindowHandle<AppShell>,
    cx: &mut VisualTestContext,
    keys: &str,
) -> (usize, bool, String) {
    let parsed = parses::parse_count();
    cx.simulate_keystrokes(keys);
    cx.run_until_parked();
    let misses = parses::parse_count() - parsed;
    let buffer = editor(&window, cx).read_with(cx, |editor, _| editor.buffer().clone());
    cx.update(|_, cx| {
        let cached = parses::parsed(&buffer, cx);
        let text = buffer.read(cx).text().to_owned();
        (misses, *cached == inkra_markdown::parse(&text), text)
    })
}

#[gpui::test]
fn a_committed_list_command_parses_nothing_after_it(cx: &mut TestAppContext) {
    let note = "```rust\nlet x\n```\n\n- a";
    let (_, window, mut visual) = opened(cx, &CATALOG, note);
    let editor = editor(&window, &mut visual);
    editor.update_in(&mut visual, |view, window, cx| {
        let snap = view.snap();
        view.move_cursor(window, cx, |state, buffer| {
            state.move_to(buffer, at(note.len()), false, snap);
        });
    });
    let fence = "```rust\nlet x\n```\n\n";
    for (keys, want) in [
        ("enter", "- a\n- "),
        ("tab", "- a\n  - "),
        ("shift-tab", "- a\n- "),
        ("cmd-l", "- a\n- [ ] "),
        ("cmd-l", "- a\n- [x] "),
    ] {
        let want = (0, true, format!("{fence}{want}"));
        assert_eq!(after(window, &mut visual, keys), want, "{keys:?}");
    }
}

/// A refusal seeds nothing: its plain key parses as any keystroke does.
#[gpui::test]
fn a_refused_enter_parses_once(cx: &mut TestAppContext) {
    let note = "10. a\n\t# h\n\t9. a";
    let (_, window, mut visual) = opened(cx, &CATALOG, note);
    let editor = editor(&window, &mut visual);
    editor.update_in(&mut visual, |view, window, cx| {
        let snap = view.snap();
        view.move_cursor(window, cx, |state, buffer| {
            state.move_to(buffer, at(8), false, snap);
        });
    });
    let want = (1, true, "10. a\n\t#\n h\n\t9. a".to_owned());
    assert_eq!(after(window, &mut visual, "enter"), want);
}
