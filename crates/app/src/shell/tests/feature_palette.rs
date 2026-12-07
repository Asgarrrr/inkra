//! The palette's feature rows: each enabled built-in's commands and pane moves, in the palette's
//! order, each with its key (feature registry spec, D8).

use std::sync::Arc;

use gpui::{TestAppContext, VisualTestContext, WindowHandle};
use inkra_vault::mem_fs::MemFs;

use super::features::{focus_root, switch};
use super::shell_focused;
use crate::shell::AppShell;

/// Every feature row the built-in catalog gives with every feature on.
const ALL_ON: [&str; 3] = [
    "Move backlinks to other dock",
    "Quick open, ⌘P",
    "Search vault, ⇧⌘F",
];

/// The open palette's rows that are feature rows, the palette closed again.
fn feature_rows(window: WindowHandle<AppShell>, cx: &mut VisualTestContext) -> Vec<String> {
    focus_root(window, cx);
    cx.simulate_keystrokes("cmd-shift-p");
    cx.run_until_parked();
    let rows = window
        .update(cx, |shell, _, cx| shell.palette_names(cx))
        .unwrap()
        .expect("the palette is open");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    let name = |row: &str| {
        row.split_once(", ")
            .map_or(row, |(name, _)| name)
            .to_owned()
    };
    let features: Vec<String> = ALL_ON.iter().map(|row| name(row)).collect();
    rows.into_iter()
        .filter(|row| features.contains(&name(row)))
        .collect()
}

#[gpui::test]
fn the_palette_lists_each_enabled_feature_s_rows_with_their_keys(cx: &mut TestAppContext) {
    let fs = Arc::new(MemFs::new());
    fs.insert_file("/vault/a.md", "alpha");
    let (window, _notes, mut visual) = shell_focused(cx, &fs);
    assert_eq!(feature_rows(window, &mut visual), ALL_ON);

    for (off, rows) in [
        (
            "quick_open",
            &["Move backlinks to other dock", "Search vault, ⇧⌘F"][..],
        ),
        (
            "vault_search",
            &["Move backlinks to other dock", "Quick open, ⌘P"],
        ),
        ("backlinks", &["Quick open, ⌘P", "Search vault, ⇧⌘F"]),
        ("highlighting", &ALL_ON),
    ] {
        switch(&fs, off, false, &mut visual);
        assert_eq!(feature_rows(window, &mut visual), rows, "{off} off");
    }
}
