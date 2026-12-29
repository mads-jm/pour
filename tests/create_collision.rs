//! A create never replaces a note already at its path, and says so with one
//! typed error, `NoteExists`, on either transport (#65, #66, #68).
//!
//! The API cases run over the stand-in Obsidian (tests/support/obsidian.rs),
//! where `create_file` is a plain PUT that would replace the note, so the read
//! before it is the only guard. Names and dates are invented.

mod common;
#[path = "support/obsidian.rs"]
mod obsidian;

use std::collections::HashMap;
use std::path::Path;

use chrono::{Local, TimeZone};
use pour::app::{App, Screen};
use pour::autocreate::create_new_note;
use pour::config::Config;
use pour::data::cache::Cache;
use pour::data::field_presets::FieldPresets;
use pour::data::history::History;
use pour::data::presets::Presets;
use pour::output::{CompositeData, write_create};
use pour::transport::fs::FsWriter;
use pour::transport::{NoteExists, Transport};

use common::StateHome;
use obsidian::Obsidian;

const CONFIG: &str = r#"
[vault]
base_path = "{base}"

[modules.brew]
mode = "create"
path = "Brews/brew.md"

[[modules.brew.fields]]
name = "bean"
field_type = "dynamic_select"
prompt = "Bean"
source = "Beans"
allow_create = true
"#;

const NOTE: &str = "---\nroaster: Lantern Hill\n---\nmine\n";

fn config(vault: &Path) -> Config {
    let base = vault.to_string_lossy().replace('\\', "/");
    Config::from_toml(&CONFIG.replace("{base}", &base)).expect("fixture config should load")
}

/// A vault holding `NOTE` at `path`.
fn vault_with(path: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join(path);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, NOTE).unwrap();
    dir
}

/// The decoded paths the stand-in saw a PUT for.
fn puts(obsidian: &Obsidian) -> Vec<String> {
    obsidian
        .requests()
        .into_iter()
        .filter(|r| r.method == "PUT")
        .map(|r| obsidian::percent_decode(&r.path))
        .collect()
}

fn note_exists(err: &anyhow::Error) -> &NoteExists {
    err.downcast_ref::<NoteExists>()
        .unwrap_or_else(|| panic!("expected NoteExists, got: {err:#}"))
}

// ── create_new_note ──────────────────────────────────────────────────────────

#[tokio::test]
async fn create_new_note_refusal_is_typed_over_the_filesystem() {
    let vault = vault_with("Beans/Kenya.md");
    let transport = Transport::Fs(FsWriter::new(vault.path().to_path_buf()));

    let err = create_new_note(&transport, "Beans/Kenya.md", "stub")
        .await
        .unwrap_err();

    assert_eq!(note_exists(&err).vault_path, "Beans/Kenya.md");
    assert_eq!(err.to_string(), "a note already exists at Beans/Kenya.md");
    let on_disk = std::fs::read_to_string(vault.path().join("Beans/Kenya.md")).unwrap();
    assert_eq!(on_disk, NOTE);
}

#[tokio::test]
async fn create_new_note_refusal_is_typed_over_the_api() {
    let vault = vault_with("Beans/Kenya.md");
    let obsidian = Obsidian::over(vault.path(), |_| None);

    let err = create_new_note(&obsidian.transport(vault.path()), "Beans/Kenya.md", "stub")
        .await
        .unwrap_err();

    assert_eq!(note_exists(&err).vault_path, "Beans/Kenya.md");
    assert_eq!(obsidian.methods(), ["GET"]);
    let on_disk = std::fs::read_to_string(vault.path().join("Beans/Kenya.md")).unwrap();
    assert_eq!(on_disk, NOTE);
}

// ── #66 over the API: write_create ───────────────────────────────────────────

#[tokio::test]
async fn write_create_never_replaces_the_note_at_its_path_over_the_api() {
    let vault = vault_with("Brews/brew.md");
    let obsidian = Obsidian::over(vault.path(), |_| None);
    let config = config(vault.path());
    let values = HashMap::from([("bean".to_string(), "Kenya".to_string())]);
    let now = Local.with_ymd_and_hms(2026, 3, 2, 8, 15, 0).unwrap();

    let err = write_create(
        &obsidian.transport(vault.path()),
        &config.modules["brew"],
        &values,
        &CompositeData::new(),
        None,
        &HashMap::new(),
        &HashMap::new(),
        now,
    )
    .await
    .unwrap_err();

    assert_eq!(note_exists(&err).vault_path, "Brews/brew.md");
    assert_eq!(err.to_string(), "a note already exists at Brews/brew.md");
    assert!(puts(&obsidian).is_empty(), "{:?}", obsidian.requests());
    let on_disk = std::fs::read_to_string(vault.path().join("Brews/brew.md")).unwrap();
    assert_eq!(on_disk, NOTE);
}

// ── #65 over the API: the TUI's autocreate ───────────────────────────────────

/// The form's option list for `bean` is empty, so `Kenya` reads as novel while
/// `Beans/Kenya.md` is in the vault. The stub must not be PUT over it, and the
/// capture still saves.
#[tokio::test]
async fn tui_autocreate_never_replaces_a_note_the_option_list_missed_over_the_api() {
    let _home = StateHome::new().await;
    let vault = vault_with("Beans/Kenya.md");
    // The stand-in's PUT, unlike Obsidian's, doesn't create folders.
    std::fs::create_dir_all(vault.path().join("Brews")).unwrap();
    let obsidian = Obsidian::over(vault.path(), |_| None);
    let state = tempfile::tempdir().unwrap();

    let mut app = App::new(
        config(vault.path()),
        obsidian.transport(vault.path()),
        History::load_from(state.path().join("history.json")),
        Presets::empty(),
        FieldPresets::empty(),
    );
    let mut cache = Cache::load_from(state.path().join("cache.json"));
    app.selected_module = app.module_keys.iter().position(|k| k == "brew").unwrap();
    let mut form = app.init_form("brew").expect("form opens");
    assert!(form.field_options.get("bean").is_none_or(Vec::is_empty));
    form.field_values
        .insert("bean".to_string(), "Kenya".to_string());
    app.form_state = Some(form);

    pour::tui::handle_submit(&mut app, &mut cache).await;

    assert_eq!(app.screen, Screen::Summary);
    let summary = app.summary_state.as_ref().unwrap();
    assert_eq!(summary.file_path.as_deref(), Some("Brews/brew.md"));
    assert!(summary.auto_created_notes.is_empty());
    assert_eq!(
        app.deferred_stderr,
        ["pour: auto-create failed for 'Beans/Kenya.md': a note already exists at Beans/Kenya.md"]
    );
    assert_eq!(puts(&obsidian), ["/vault/Brews/brew.md"]);
    let on_disk = std::fs::read_to_string(vault.path().join("Beans/Kenya.md")).unwrap();
    assert_eq!(on_disk, NOTE);
}
