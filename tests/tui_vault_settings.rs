//! Saving the vault settings screen, over a stand-in Obsidian.

mod common;
#[path = "support/obsidian.rs"]
mod obsidian;

use pour::app::App;
use pour::config::Config;
use pour::data::field_presets::FieldPresets;
use pour::data::history::History;
use pour::data::presets::Presets;
use pour::transport::fs::FsWriter;
use pour::transport::{Transport, TransportMode};
use pour::tui::handle_save;

use common::{EnvGuard, StateHome};
use obsidian::Obsidian;

/// Each test sets `POUR_CONFIG`, which also keeps `secrets.toml` beside the
/// temp config, so each holds `StateHome` for the lock.
#[tokio::test]
async fn after_a_save_notes_move_under_the_new_base_path() {
    let _home = StateHome::new().await;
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
    let _config = EnvGuard::set("POUR_CONFIG", config_path.to_str().unwrap());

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

/// #87: the load check refuses a `~` base path, or one padded with whitespace,
/// so the save is refused, the status line says why, and `config.toml` is not
/// rewritten.
#[tokio::test]
async fn a_tilde_or_padded_base_path_is_refused_on_save() {
    let _home = StateHome::new().await;
    let dir = tempfile::tempdir().unwrap();
    let toml = format!(
        r####"
[vault]
base_path = '{}'

[modules.test]
mode = "create"
path = "test.md"

[[modules.test.fields]]
name = "title"
field_type = "text"
prompt = "Title"
"####,
        dir.path().display(),
    );
    let config_path = dir.path().join("config.toml");
    std::fs::write(&config_path, &toml).unwrap();
    let _config = EnvGuard::set("POUR_CONFIG", config_path.to_str().unwrap());

    let config = Config::from_toml(&toml).unwrap();
    let mut app = App::new(
        config,
        Transport::Fs(FsWriter::new(dir.path().to_path_buf())),
        History::load_from(dir.path().join("history.json")),
        Presets::empty(),
        FieldPresets::empty(),
    );
    let refused = [
        (
            "~/Vault".to_string(),
            "must be an absolute path — '~' is not expanded",
        ),
        (
            format!(" {}", dir.path().join("new").display()),
            "path must not have leading or trailing whitespace",
        ),
    ];
    for (value, reason) in refused {
        let mut settings = app.init_vault_configure();
        let base_path = settings.settings.iter_mut().find(|s| s.key == "base_path");
        base_path.unwrap().value = value.clone();
        app.configure_state = Some(settings);

        handle_save(&mut app).await;

        let status = app.configure_state.as_ref().unwrap().status_message.clone();
        let expected = format!("Validation: [vault] base_path: {reason}");
        assert_eq!(status.as_deref(), Some(expected.as_str()), "{value:?}");
        assert_eq!(std::fs::read_to_string(&config_path).unwrap(), toml);
        assert_eq!(app.config.vault.base_path, dir.path().display().to_string());
    }
}
