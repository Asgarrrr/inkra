//! A note's buffer is born with its parse: its first read parses nothing on the main thread,
//! whether `open_note` parsed it in its load task, with or without a layer, or a launch by path
//! parsed it before the window (decoration layer spec, deviation 19).

use std::sync::Arc;

use gpui::TestAppContext;
use inkra_vault::mem_fs::MemFs;

use super::decorations::opened;
use crate::editor::parses;
use crate::feature::Catalog;
use crate::feature::fakes::{self, TODO_CATALOG};

static NO_LAYER: Catalog = Catalog::new(&[]);

#[gpui::test]
fn a_note_open_runs_its_open_function_once_and_parses_nothing_on_the_main_thread(
    cx: &mut TestAppContext,
) {
    let (opens, misses) = (fakes::open_count(), parses::parse_count());

    let _opened = opened(cx, &TODO_CATALOG, "TODO a\n\n# b\n");

    assert_eq!(
        (fakes::open_count() - opens, parses::parse_count() - misses),
        (1, 0),
        "open functions run, main-thread parses"
    );
}

#[gpui::test]
fn a_note_opened_with_no_layer_parses_nothing_on_the_main_thread(cx: &mut TestAppContext) {
    let misses = parses::parse_count();

    let _opened = opened(cx, &NO_LAYER, "# a\n\nb\n");

    assert_eq!(parses::parse_count() - misses, 0);
}

#[gpui::test]
fn a_note_launched_by_path_is_read_at_its_first_version_without_a_miss(cx: &mut TestAppContext) {
    let fs = Arc::new(MemFs::new());
    fs.insert_file("/notes/a.md", "# a\n\nb\n");
    let misses = parses::parse_count();

    let _launched = super::detached(cx, &fs);

    assert_eq!(parses::parse_count() - misses, 0);
}
