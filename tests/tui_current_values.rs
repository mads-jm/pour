//! `fetch_current_values` on a note whose frontmatter values carry a trailing
//! YAML comment (#72): what the update form shows and seeds, and what the
//! first save does to the comment.

use pour::app::App;
use pour::config::Config;
use pour::data::field_presets::FieldPresets;
use pour::data::history::History;
use pour::data::presets::Presets;
use pour::transport::Transport;
use pour::transport::fs::FsWriter;

/// A habit module over a dateless path, so nothing here reads the clock's
/// date. `title` and `ref` are text fields, there to show which `#` is a
/// comment.
const TOML: &str = r####"
[vault]
base_path = "/replaced/at/runtime"

[modules.habit]
mode = "update"
path = "daily/today.md"

[[modules.habit.fields]]
name = "done"
field_type = "toggle"
prompt = "Done?"

[[modules.habit.fields]]
name = "glasses"
field_type = "counter"
prompt = "Glasses"
"####;

const NOTE: &str = "---\ndone: true  # checked by hand\nglasses: 3  # water\ntitle: \"a # b\"\nref: Market#2\n---\n\nbody\n";

/// A habit form over a temp vault holding `NOTE`, with its current values
/// fetched.
async fn fetched(dir: &tempfile::TempDir) -> App {
    fetched_from(dir, NOTE).await
}

/// A habit form over a temp vault holding `note`, with its current values
/// fetched.
async fn fetched_from(dir: &tempfile::TempDir, note: &str) -> App {
    std::fs::create_dir_all(dir.path().join("daily")).unwrap();
    std::fs::write(dir.path().join("daily/today.md"), note).unwrap();
    let toml = TOML.replace(
        "/replaced/at/runtime",
        &dir.path().to_string_lossy().replace('\\', "\\\\"),
    );
    let config = Config::from_toml(&toml).expect("fixture config must validate");
    let mut app = App::new(
        config,
        Transport::Fs(FsWriter::new(dir.path().to_path_buf())),
        History::load_from(dir.path().join("history.json")),
        Presets::empty(),
        FieldPresets::empty(),
    );
    app.selected_module = app.module_keys.iter().position(|k| k == "habit").unwrap();
    app.form_state = app.init_form("habit");
    app.screen = pour::app::Screen::Form;
    pour::tui::fetch_current_values(&mut app, "habit").await;
    app
}

#[tokio::test]
async fn a_commented_toggle_is_seeded_and_a_commented_counter_reads_its_number() {
    let dir = tempfile::tempdir().unwrap();
    let app = fetched(&dir).await;

    let fs = app.form_state.as_ref().unwrap();
    assert_eq!(fs.field_values["done"], "true");
    assert_eq!(fs.current_values["done"], "true");
    assert_eq!(fs.current_values["glasses"], "3");
    // A `#` inside quotes, or with no space before it, is not a comment.
    assert_eq!(fs.current_values["title"], "a # b");
    assert_eq!(fs.current_values["ref"], "Market#2");
}

#[tokio::test]
async fn the_first_save_drops_the_seeded_toggles_comment() {
    // A seeded toggle is rewritten on every submit, so its comment goes even
    // when only the counter changed (user decision 2).
    let dir = tempfile::tempdir().unwrap();
    let mut app = fetched(&dir).await;

    let fs = app.form_state.as_mut().unwrap();
    fs.field_values
        .insert("glasses".to_string(), "1".to_string());
    let field_values = fs.field_values.clone();
    pour::output::write_update(
        &app.transport,
        &app.config.modules["habit"],
        &field_values,
        None,
        &dir.path().to_string_lossy(),
        chrono::TimeZone::with_ymd_and_hms(&chrono::Local, 2026, 12, 9, 8, 5, 3).unwrap(),
    )
    .await
    .expect("the capture lands");

    let after = std::fs::read_to_string(dir.path().join("daily/today.md")).unwrap();
    assert_eq!(
        after,
        NOTE.replace("done: true  # checked by hand", "done: true")
            .replace("glasses: 3  # water", "glasses: 4")
    );
}

/// The bare `true` and `3` create writes since #83 seed and show the same
/// values as the quoted forms older notes hold.
#[tokio::test]
async fn a_bare_or_quoted_toggle_and_counter_read_alike() {
    for (done, glasses) in [("true", "3"), ("\"true\"", "\"3\""), ("false", "3")] {
        let dir = tempfile::tempdir().unwrap();
        let note = format!("---\ndone: {done}\nglasses: {glasses}\n---\n");
        let app = fetched_from(&dir, &note).await;

        let fs = app.form_state.as_ref().unwrap();
        let flag = done.trim_matches('"');
        assert_eq!(fs.field_values["done"], flag, "{note}");
        assert_eq!(fs.current_values["done"], flag, "{note}");
        assert_eq!(fs.current_values["glasses"], "3", "{note}");
    }
}
