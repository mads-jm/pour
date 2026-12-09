//! Saving the vault settings screen, over a stand-in Obsidian.

#[path = "support/obsidian.rs"]
mod obsidian;

use pour::app::App;
use pour::config::Config;
use pour::data::field_presets::FieldPresets;
use pour::data::history::History;
use pour::data::presets::Presets;
use pour::transport::{Transport, TransportMode};
use pour::tui::handle_save;

use obsidian::Obsidian;

/// The only test in this binary, so it can set `POUR_CONFIG`, which also keeps
/// `secrets.toml` beside the temp config.
#[tokio::test]
async fn after_a_save_notes_move_under_the_new_base_path() {
    let dir = tempfile::tempdir().unwrap();
    for vault in ["old", "new"] {
        std::fs::create_dir(dir.path().join(vault)).unwrap();
        std::fs::write(dir.path().join(vault).join("note.md"), "note").unwrap();
    }
    let obsidian = Obsidian::serving("note");
    let toml = format!(
        r####"
[vault]
base_path = '{}'
api_port = {}
api_key = "test-key"

[modules.test]
mode = "create"
path = "test.md"

[[modules.test.fields]]
name = "title"
field_type = "text"
prompt = "Title"
"####,
        dir.path().join("old").display(),
        obsidian.port
    );
    let config_path = dir.path().join("config.toml");
    std::fs::write(&config_path, &toml).unwrap();
    // SAFETY: no other test in this binary reads or writes the environment.
    unsafe { std::env::set_var("POUR_CONFIG", &config_path) };

    let config = Config::from_toml(&toml).unwrap();
    let transport = Transport::connect(&config).await;
    let mut app = App::new(
        config,
        transport,
        History::load_from(dir.path().join("history.json")),
        Presets::empty(),
        FieldPresets::empty(),
    );
    let mut settings = app.init_vault_configure();
    let base_path = settings.settings.iter_mut().find(|s| s.key == "base_path");
    base_path.unwrap().value = dir.path().join("new").display().to_string();
    app.configure_state = Some(settings);

    handle_save(&mut app).await;

    assert_eq!(app.transport.mode(), TransportMode::Api);
    app.transport
        .move_note("note.md", "archive/note.md")
        .await
        .unwrap();
    assert!(dir.path().join("new/archive/note.md").exists());
    assert!(dir.path().join("old/note.md").exists());
}
