use std::path::Path;

use futures::executor::block_on;
use inkra_vault::mem_fs::MemFs;
use serde_json::{Value, json};

use super::{Loaded, QUOTED, Settings, SettingsStore, Switches, load, quoted, write_theme};
use crate::theme::builtin;
use crate::theme::store::{Choice, Chosen, MAX_CONFIG_BYTES};

const SETTINGS: &str = "/v/.inkra/settings.json";

fn vault(settings: Option<&str>) -> MemFs {
    let fs = MemFs::new();
    fs.insert_file("/v/a.md", "a");
    if let Some(settings) = settings {
        fs.insert_file(SETTINGS, settings);
    }
    fs
}

fn with(settings: &str) -> MemFs {
    vault(Some(settings))
}

fn loaded(fs: &MemFs, base: &Settings) -> Loaded {
    block_on(load(fs, Path::new("/v"), base))
}

fn named(name: &str) -> Chosen {
    Chosen {
        choice: Choice::Named(name.to_owned().into()),
        theme: Some(builtin::named(name).expect("a built-in").clone()),
    }
}

fn dark() -> Chosen {
    named("Flexoki Dark")
}

fn switches(pairs: &[(&str, bool)]) -> Switches {
    Switches(pairs.iter().map(|&(id, on)| (id.to_owned(), on)).collect())
}

/// No `..`: a new field does not compile until the table covers it.
fn last() -> Settings {
    Settings {
        theme: dark(),
        code_block_wrap: true,
        features: switches(&[("x", false)]),
    }
}

fn wrap_only() -> Settings {
    Settings {
        code_block_wrap: true,
        ..Settings::default()
    }
}

fn features_only(pairs: &[(&str, bool)]) -> Settings {
    Settings {
        features: switches(pairs),
        ..Settings::default()
    }
}

fn theme_only(theme: Chosen) -> Settings {
    Settings {
        theme,
        ..Settings::default()
    }
}

/// `json` with spaces before its closing brace, `over` bytes past the cap.
fn padded(json: &str, over: usize) -> String {
    let cap = usize::try_from(MAX_CONFIG_BYTES).expect("the cap fits in memory");
    let body = json.strip_suffix('}').expect("an object");
    let pad = (cap + over).saturating_sub(json.len());
    format!("{body}{}}}", " ".repeat(pad))
}

#[test]
fn a_value_that_does_not_read_keeps_the_base() {
    let kept = || [Settings::default(), last()];
    let unreadable = with("{}");
    unreadable.make_unreadable(SETTINGS);
    let not_utf8 = vault(None);
    not_utf8.insert_bytes(SETTINGS, vec![b'{', 0xff, b'}']);
    let solar = |theme: &str| {
        let fs = with(r#"{"theme":"solar"}"#);
        fs.insert_file("/v/.inkra/themes/solar.json", theme);
        fs
    };
    // Each row: from the defaults (the launch), then from `last()` (a reload).
    let rows = [
        ("{", with("{"), kept(), 1),
        ("empty", with(""), kept(), 1),
        ("[1]", with("[1]"), kept(), 1),
        ("a string", with(r#""x""#), kept(), 1),
        ("null", with("null"), kept(), 1),
        ("over the cap", with(&padded("{}", 1)), kept(), 1),
        ("not UTF-8", not_utf8, kept(), 1),
        ("unreadable", unreadable, kept(), 1),
        ("missing", vault(None), kept(), 0),
        (
            "{}",
            with("{}"),
            [Settings::default(), Settings::default()],
            0,
        ),
        (
            "wrap \"yes\"",
            with(r#"{"code_block_wrap":"yes"}"#),
            [Settings::default(), wrap_only()],
            1,
        ),
        (
            "features true",
            with(r#"{"features":true}"#),
            [Settings::default(), features_only(&[("x", false)])],
            1,
        ),
        (
            "a switch \"on\"",
            with(r#"{"features":{"x":"on","y":true}}"#),
            [
                features_only(&[("y", true)]),
                features_only(&[("x", false), ("y", true)]),
            ],
            1,
        ),
        (
            "theme 3",
            with(r#"{"theme":3}"#),
            [Settings::default(), theme_only(dark())],
            1,
        ),
        (
            "theme null",
            with(r#"{"theme":null}"#),
            [Settings::default(), Settings::default()],
            0,
        ),
        (
            "a theme not found",
            with(r#"{"theme":"Flexo"}"#),
            [Settings::default(), theme_only(dark())],
            1,
        ),
        (
            "a half-saved theme file",
            solar(r#"{"appearance":"da"#),
            [Settings::default(), theme_only(dark())],
            1,
        ),
        (
            "a theme file with no appearance",
            solar(r##"{"colors":{"accent":"#ff0000"}}"##),
            [Settings::default(), theme_only(dark())],
            1,
        ),
    ];
    for (row, fs, expected, notices) in rows {
        for ((from, base), expected) in [("the defaults", Settings::default()), ("last()", last())]
            .into_iter()
            .zip(expected)
        {
            let loaded = loaded(&fs, &base);
            assert_eq!(loaded.settings, expected, "{row}, from {from}");
            assert_eq!(
                loaded.notices.len(),
                notices,
                "{row}, from {from}: {:?}",
                loaded.notices
            );
        }
    }
}

fn clean(settings: Settings) -> Loaded {
    Loaded {
        settings,
        notices: Vec::new(),
    }
}

#[test]
fn adopt_changes_only_what_the_file_changed() {
    let light = named("Flexoki Light");
    let mut store = SettingsStore {
        file: last(),
        adopted: last(),
        ..SettingsStore::default()
    };
    // As `pick` does.
    store.adopted.theme = light.clone();

    store.adopt(clean(last()), None);
    assert_eq!(store.adopted().theme, light, "a stale or broken read");

    let switched = Settings {
        features: switches(&[("x", true)]),
        ..last()
    };
    store.adopt(clean(switched.clone()), None);
    assert_eq!(store.adopted().features, switched.features);
    assert_eq!(store.adopted().theme, light, "another key's edit");

    let echo = Settings {
        theme: light.clone(),
        ..switched
    };
    store.adopt(clean(echo.clone()), None);
    assert_eq!(*store.file(), echo);
    assert_eq!(*store.adopted(), echo);

    store.adopt(
        clean(Settings {
            theme: Chosen::default(),
            ..echo
        }),
        None,
    );
    assert_eq!(store.adopted().theme, Chosen::default(), "the file's theme");
}

#[test]
fn code_block_wrap_reads_true_false_and_missing() {
    for (text, expected) in [
        (r#"{"code_block_wrap":true}"#, true),
        (r#"{"code_block_wrap":false}"#, false),
        ("{}", false),
    ] {
        let loaded = loaded(&with(text), &last());
        assert_eq!(loaded.settings.code_block_wrap, expected, "{text}");
        assert!(loaded.notices.is_empty(), "{text}");
    }
}

#[test]
fn broken_settings_fall_back_with_their_line() {
    let loaded = loaded(&with("{"), &Settings::default());
    assert_eq!(loaded.settings, Settings::default());
    let [notice] = loaded.notices.as_slice() else {
        panic!("one notice: {:?}", loaded.notices);
    };
    assert!(
        notice.starts_with(".inkra/settings.json: line 1: "),
        "{notice}"
    );
}

#[test]
fn a_wrong_type_names_the_file_and_the_key() {
    for (text, notice) in [
        (
            r#"{"code_block_wrap":"yes"}"#,
            r#".inkra/settings.json: "code_block_wrap" is not true or false"#,
        ),
        (
            r#"{"features":{"x":"on"}}"#,
            r#".inkra/settings.json: "features.x" is not true or false"#,
        ),
    ] {
        assert_eq!(loaded(&with(text), &last()).notices, [notice]);
    }
}

/// Both fault paths that name a switch: a line break in its id stays escaped, on the banner's one line.
#[test]
fn a_key_with_a_line_break_is_written_escaped() {
    for (text, notice) in [
        (
            r#"{"features":{"a\nb":"on"}}"#,
            r#".inkra/settings.json: "features.a\nb" is not true or false"#,
        ),
        (
            r#"{"features":{"a\nb":true}}"#,
            r#".inkra/settings.json: "features.a\nb" names no feature"#,
        ),
    ] {
        let mut loaded = loaded(&with(text), &Settings::default());
        loaded.tell_undeclared(|_| false);
        assert_eq!(loaded.notices, [notice], "{text}");
    }
}

/// Each prefix shifts the cut, so at least two of the three fall inside an `é` written as two chars.
#[test]
fn a_key_of_the_quoted_width_stays_whole_and_one_char_more_is_clipped() {
    let whole = "k".repeat(QUOTED);
    assert_eq!(quoted(&whole), format!("\"{whole}\""));
    assert_eq!(quoted(&format!("{whole}k")), format!("\"{whole}…\""));
}

#[test]
fn a_long_key_is_clipped_by_grapheme_and_keeps_the_cause() {
    for prefix in ["", "x", "xx"] {
        let id = format!("{prefix}{}", "e\u{301}".repeat(200));
        let mut loaded = loaded(
            &with(&json!({"features": {id.clone(): true}}).to_string()),
            &Settings::default(),
        );
        loaded.tell_undeclared(|_| false);
        let [notice] = loaded.notices.as_slice() else {
            panic!("one notice: {:?}", loaded.notices);
        };
        assert!(
            notice.ends_with(r#"e\u{301}…" names no feature"#),
            "{prefix:?}: {notice}"
        );
    }
}

#[test]
fn features_keeps_bools_and_reports_the_rest() {
    let loaded = loaded(
        &with(r#"{"features":{"on":true,"off":false,"word":"yes","number":1,"null":null}}"#),
        &Settings::default(),
    );
    assert_eq!(loaded.notices.len(), 2, "{:?}", loaded.notices);
    let switches = loaded.settings.features;
    assert_eq!(switches.get("on"), Some(true));
    assert_eq!(switches.get("off"), Some(false));
    for ignored in ["word", "number", "null", "absent"] {
        assert_eq!(switches.get(ignored), None, "{ignored}");
    }
}

#[test]
fn features_not_an_object_keeps_the_base() {
    for text in [
        r#"{"features":true}"#,
        r#"{"features":["on"]}"#,
        r#"{"features":"on"}"#,
    ] {
        let loaded = loaded(&with(text), &last());
        assert_eq!(loaded.settings.features, last().features, "{text}");
        assert_eq!(loaded.notices.len(), 1, "{text}");
    }
}

#[test]
fn no_choice_follows_the_system_silently() {
    for settings in [None, Some(r#"{"theme":"system"}"#), Some("{}")] {
        let loaded = loaded(&vault(settings), &Settings::default());
        assert_eq!(loaded.settings.theme, Chosen::default(), "{settings:?}");
        assert!(loaded.notices.is_empty(), "{settings:?}");
    }
}

#[test]
fn a_key_no_setting_declares_is_told_and_changes_nothing() {
    let loaded = loaded(
        &with(r#"{"code_wrap":"Flexoki Dark","code_block_wrap":true}"#),
        &Settings::default(),
    );
    assert_eq!(loaded.settings, wrap_only());
    assert_eq!(
        loaded.notices,
        [r#".inkra/settings.json: "code_wrap" names no setting"#]
    );
}

#[test]
fn settings_at_the_cap_load_and_one_byte_over_fall_back_with_a_notice() {
    let dark_json = r#"{"theme":"Flexoki Dark"}"#;

    let at = loaded(&with(&padded(dark_json, 0)), &Settings::default());
    assert_eq!(at.settings.theme, dark(), "a file of exactly the cap loads");
    assert!(at.notices.is_empty());

    let over = loaded(&with(&padded(dark_json, 1)), &Settings::default());
    assert_eq!(over.settings.theme, Chosen::default());
    assert_eq!(over.notices.len(), 1);
    assert!(
        over.notices[0].contains("settings.json"),
        "{:?}",
        over.notices
    );
}

fn settings(fs: &MemFs) -> Option<String> {
    fs.read_to_string(Path::new(SETTINGS))
}

fn write(fs: &MemFs, choice: &Choice) -> Result<(), String> {
    block_on(write_theme(fs, Path::new("/v"), choice))
}

#[test]
fn writing_the_choice_keeps_other_keys() {
    let solar = Choice::Named("solar".into());
    for (before, after) in [
        (None, json!({"theme": "solar"})),
        (Some(r#"{"font":3}"#), json!({"font": 3, "theme": "solar"})),
    ] {
        let fs = vault(before);
        assert_eq!(write(&fs, &solar), Ok(()), "{before:?}");
        let written = settings(&fs).expect("written");
        assert!(written.ends_with('\n'), "{written:?}");
        let value: Value = serde_json::from_str(&written).expect("JSON");
        assert_eq!(value, after, "{before:?}");
    }
}

#[test]
fn write_choice_keeps_code_block_wrap() {
    let fs = with(r#"{"code_block_wrap":true}"#);
    assert_eq!(write(&fs, &Choice::Named("solar".into())), Ok(()));
    let value: Value = serde_json::from_str(&settings(&fs).expect("written")).expect("JSON");
    assert_eq!(value, json!({"code_block_wrap": true, "theme": "solar"}));
}

#[test]
fn the_system_choice_is_written_as_system() {
    let fs = with(r#"{"theme":"solar"}"#);
    assert_eq!(write(&fs, &Choice::System), Ok(()));
    let value: Value = serde_json::from_str(&settings(&fs).expect("written")).expect("JSON");
    assert_eq!(value, json!({"theme": "system"}));
}

#[test]
fn settings_that_are_not_an_object_are_left_alone() {
    for (before, reason) in [
        ("[1]", ".inkra/settings.json is not a JSON object"),
        ("{", ".inkra/settings.json: line 1: "),
    ] {
        let fs = with(before);
        let written = write(&fs, &Choice::Named("solar".into()));
        let refusal = written.expect_err("refused");
        assert!(
            refusal.starts_with(&format!("Couldn't save the theme choice: {reason}")),
            "{refusal}"
        );
        assert_eq!(settings(&fs).as_deref(), Some(before));
    }
}

#[test]
fn a_choice_is_not_written_into_settings_over_the_cap() {
    let big = padded(r#"{"theme":"Flexoki Dark"}"#, 1);
    let fs = with(&big);

    let written = write(&fs, &Choice::System);

    assert!(written.is_err());
    assert_eq!(settings(&fs), Some(big));
}
