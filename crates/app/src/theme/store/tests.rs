use std::path::Path;
use std::sync::Arc;

use futures::executor::block_on;
use inkra_vault::RelPath;
use inkra_vault::mem_fs::MemFs;

use super::{Choice, Chosen, MAX_CONFIG_BYTES, concerns, list, resolve};
use crate::theme::{Appearance, builtin};

const SOLAR: &str = r##"{"appearance":"light","colors":{"accent":"#ff0000"}}"##;

fn vault() -> MemFs {
    let fs = MemFs::new();
    fs.insert_file("/v/a.md", "a");
    fs
}

/// What `name` resolves to in `fs`, and the notices.
fn resolved(fs: &MemFs, name: &str) -> (Chosen, Vec<String>) {
    let mut notices = Vec::new();
    let choice = Choice::from_setting(Some(name));
    let chosen = block_on(resolve(fs, Path::new("/v"), &choice, &mut notices));
    (chosen.expect("resolves"), notices)
}

#[test]
fn a_builtin_name_wins_over_a_file_of_that_name() {
    let fs = vault();
    fs.insert_file("/v/.inkra/themes/Flexoki Light.json", SOLAR);
    let (chosen, notices) = resolved(&fs, "Flexoki Light");
    let theme = chosen.theme.expect("the builtin");
    assert!(Arc::ptr_eq(&theme, builtin::of(Appearance::Light)));
    assert!(notices.is_empty());
}

#[test]
fn a_vault_theme_is_read_from_its_file() {
    let fs = vault();
    fs.insert_file("/v/.inkra/themes/solar.json", SOLAR);
    let (chosen, notices) = resolved(&fs, "solar");
    let theme = chosen.theme.expect("solar");
    assert_eq!(theme.appearance, Appearance::Light);
    assert_eq!(theme.colors.accent, gpui::rgba(0xff_00_00_ff));
    assert!(notices.is_empty());
}

#[test]
fn a_missing_theme_falls_back_with_a_notice() {
    let (chosen, notices) = resolved(&vault(), "Gone");
    assert!(chosen.theme.is_none());
    assert_eq!(notices, [r#"theme "Gone" not found"#]);
}

#[test]
fn a_name_is_never_a_path() {
    let fs = vault();
    let (chosen, notices) = resolved(&fs, "../x");
    assert!(chosen.theme.is_none());
    assert_eq!(notices, [r#"theme "../x" not found"#]);
    assert_eq!(fs.reads(Path::new("/v/.inkra/x.json")), 0);
    assert_eq!(fs.reads(Path::new("/v/.inkra/themes/../x.json")), 0);
}

#[test]
fn skipped_keys_are_reported_and_the_theme_still_applies() {
    let fs = vault();
    fs.insert_file(
        "/v/.inkra/themes/solar.json",
        r##"{"appearance":"dark","colors":{"nope":"#fff","accent":"red","text":"#010203"}}"##,
    );
    let (chosen, notices) = resolved(&fs, "solar");
    assert!(chosen.theme.is_some());
    assert_eq!(notices, [r#"theme "solar.json": skipped accent, nope"#]);
}

#[test]
fn a_store_concerns_the_settings_and_only_its_own_theme_file() {
    let paths = [
        ".inkra",
        ".inkra/settings.json",
        ".inkra/themes",
        ".inkra/themes/solar.json",
        ".inkra/themes/other.json",
        ".inkra/settings.json.bak",
    ];
    for (choice, expected) in [
        (Choice::System, [true, true, false, false, false, false]),
        (
            Choice::Named("Flexoki Dark".into()),
            [true, true, false, false, false, false],
        ),
        (
            Choice::Named("solar".into()),
            [true, true, true, true, false, false],
        ),
    ] {
        let concerns =
            paths.map(|path| concerns(&choice, &RelPath::new(Path::new(path)).expect("relative")));
        assert_eq!(concerns, expected, "{choice:?}");
    }
}

#[test]
fn listing_keeps_parsable_json_themes_by_stem_but_not_system_or_other_cases() {
    let fs = vault();
    for (file, text) in [
        ("solar.json", SOLAR),
        ("Amber.JSON", SOLAR),
        ("system.json", SOLAR),
        ("notes.txt", SOLAR),
        ("broken.json", "{"),
        ("Flexoki Dark.json", SOLAR),
    ] {
        fs.insert_file(format!("/v/.inkra/themes/{file}"), text);
    }
    let names: Vec<String> = block_on(list(&fs, Path::new("/v")))
        .into_iter()
        .map(|(name, _)| name.to_string())
        .collect();
    assert_eq!(names, ["solar"]);
    assert!(block_on(list(&vault(), Path::new("/v"))).is_empty());
}

/// `json` with spaces before its closing brace, `over` bytes past the cap.
fn padded(json: &str, over: usize) -> String {
    let cap = usize::try_from(MAX_CONFIG_BYTES).expect("the cap fits in memory");
    let body = json.strip_suffix('}').expect("an object");
    let pad = (cap + over).saturating_sub(json.len());
    format!("{body}{}}}", " ".repeat(pad))
}

#[test]
fn a_theme_file_over_the_cap_is_neither_applied_nor_listed() {
    let fs = vault();
    fs.insert_file("/v/.inkra/themes/solar.json", padded(SOLAR, 1));

    let (chosen, notices) = resolved(&fs, "solar");
    assert!(chosen.theme.is_none());
    assert_eq!(notices.len(), 1);
    assert!(notices[0].contains("solar.json"), "{notices:?}");
    assert!(block_on(list(&fs, Path::new("/v"))).is_empty());
}
