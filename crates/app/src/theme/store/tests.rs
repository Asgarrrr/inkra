use std::path::Path;
use std::sync::Arc;

use futures::executor::block_on;
use inkra_vault::mem_fs::MemFs;

use super::{Choice, Chosen, MAX_CONFIG_BYTES, list, resolve};
use crate::theme::{Appearance, builtin};

const SOLAR: &str = r##"{"appearance":"light","colors":{"accent":"#ff0000"}}"##;

fn vault() -> MemFs {
    let fs = MemFs::new();
    fs.insert_file("/v/a.md", "a");
    fs
}

/// What `name` resolves to in `fs`, and the notices.
fn resolved(fs: &MemFs, name: &str) -> (Result<Chosen, String>, Vec<String>) {
    let mut notices = Vec::new();
    let choice = Choice::from_setting(Some(name));
    let chosen = block_on(resolve(fs, Path::new("/v"), &choice, &mut notices));
    (chosen, notices)
}

#[test]
fn a_builtin_name_wins_over_a_file_of_that_name() {
    let fs = vault();
    fs.insert_file("/v/.inkra/themes/Flexoki Light.json", SOLAR);
    let (chosen, notices) = resolved(&fs, "Flexoki Light");
    let theme = chosen.expect("resolves").theme.expect("the builtin");
    assert!(Arc::ptr_eq(&theme, builtin::of(Appearance::Light)));
    assert_eq!(notices, Vec::<String>::new());
}

#[test]
fn a_vault_theme_is_read_from_its_file() {
    let fs = vault();
    fs.insert_file("/v/.inkra/themes/solar.json", SOLAR);
    let (chosen, notices) = resolved(&fs, "solar");
    let theme = chosen.expect("resolves").theme.expect("solar");
    assert_eq!(theme.appearance, Appearance::Light);
    assert_eq!(theme.colors.accent, gpui::rgba(0xff_00_00_ff));
    assert_eq!(notices, Vec::<String>::new());
}

#[test]
fn a_missing_theme_falls_back_with_a_notice() {
    let (chosen, notices) = resolved(&vault(), "Gone");
    assert_eq!(chosen, Err(r#"theme "Gone" not found"#.to_owned()));
    assert_eq!(notices, Vec::<String>::new());
}

#[test]
fn a_name_is_never_a_path() {
    let fs = vault();
    let (chosen, notices) = resolved(&fs, "../x");
    assert_eq!(chosen, Err(r#"theme "../x" not found"#.to_owned()));
    assert_eq!(notices, Vec::<String>::new());
    assert_eq!(fs.reads(Path::new("/v/.inkra/x.json")), 0);
    assert_eq!(fs.reads(Path::new("/v/.inkra/themes/../x.json")), 0);
    // Each name trips one clause of the guard, with a theme file behind it.
    for (name, file) in [("", ".json"), ("a/b", "a/b.json"), (".x", ".x.json")] {
        fs.insert_file(format!("/v/.inkra/themes/{file}"), SOLAR);
        let (chosen, _) = resolved(&fs, name);
        assert_eq!(
            chosen,
            Err(format!(r#"theme "{name}" not found"#)),
            "{name:?}"
        );
    }
}

#[test]
fn skipped_keys_are_reported_and_the_theme_still_applies() {
    let fs = vault();
    fs.insert_file(
        "/v/.inkra/themes/solar.json",
        r##"{"appearance":"dark","colors":{"nope":"#fff","accent":"red","text":"#010203"}}"##,
    );
    let (chosen, notices) = resolved(&fs, "solar");
    assert!(chosen.expect("resolves").theme.is_some());
    assert_eq!(
        notices,
        [
            r#"theme "solar.json": skipped "accent""#,
            r#"theme "solar.json": skipped "nope""#
        ]
    );
}

/// The banner is one line: a line break in a theme's name stays escaped.
#[test]
fn a_missing_theme_name_with_a_line_break_is_written_escaped() {
    let (chosen, _) = resolved(&vault(), "a\nb");
    assert_eq!(chosen, Err(r#"theme "a\nb" not found"#.to_owned()));
}

#[test]
fn a_skipped_key_with_a_line_break_is_written_escaped() {
    let fs = vault();
    fs.insert_file(
        "/v/.inkra/themes/solar.json",
        r##"{"appearance":"dark","colors":{"a\nb":"#fff"}}"##,
    );
    let (_, notices) = resolved(&fs, "solar");
    assert_eq!(notices, [r#"theme "solar.json": skipped "a\nb""#]);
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
    assert_eq!(block_on(list(&vault(), Path::new("/v"))), []);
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
    let refusal = chosen.expect_err("over the cap");
    assert!(refusal.contains("solar.json"), "{refusal}");
    assert_eq!(notices, Vec::<String>::new());
    assert_eq!(block_on(list(&fs, Path::new("/v"))), []);
}
