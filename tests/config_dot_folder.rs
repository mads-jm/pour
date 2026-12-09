//! A module `path` with `%.f`, `%.3f`, `%.6f` or `%.9f` at the start of a
//! folder level fails to load: the folder's name would start with `.`, and
//! Obsidian hides every note in it (#62).

mod common;

use common::{EnvGuard, StateHome};
use pour::config::{Config, ConfigError, ModuleUpdates};

/// `value` as a quoted TOML string, so `\` stays valid TOML.
fn toml_str(value: &str) -> String {
    toml::Value::String(value.to_string()).to_string()
}

/// Two create modules; only `bad` takes `path`.
fn config_with_module_path(path: &str) -> String {
    format!(
        r#"
[vault]
base_path = "/tmp/vault"

[modules.good]
mode = "create"
path = "good/note.md"

[[modules.good.fields]]
name = "title"
field_type = "text"
prompt = "Title"

[modules.bad]
mode = "create"
path = {}

[[modules.bad.fields]]
name = "title"
field_type = "text"
prompt = "Title"
"#,
        toml_str(path)
    )
}

fn validation_errors(toml: &str) -> Vec<String> {
    match Config::from_toml(toml) {
        Err(ConfigError::ValidationError(errors)) => errors,
        other => panic!("expected a validation error, got {other:?}"),
    }
}

#[test]
fn a_fraction_specifier_starting_a_folder_fails_to_load() {
    for (path, spec) in [
        ("Log/%.3f/n.md", "%.3f"),
        ("Log/%.f/n.md", "%.f"),
        ("%.9f/n.md", "%.9f"),
        ("Log\\%.6f\\n.md", "%.6f"),
        ("Log/%Y\\%.3f/n.md", "%.3f"),
    ] {
        let errors = validation_errors(&config_with_module_path(path));
        assert_eq!(errors.len(), 1, "{path:?}: {errors:?}");
        let error = &errors[0];
        assert!(
            error.starts_with("module 'bad', path: ")
                && error.contains(&format!("'{path}'"))
                && error.contains(spec)
                && error.contains("Obsidian"),
            "{path:?}: {error}"
        );
    }
}

#[test]
fn a_fraction_specifier_anywhere_else_still_loads() {
    for path in [
        "Log/t%.3f/n.md",
        "Log/%3f/n.md",
        "Log/%.q/n.md",
        "Log/%%.3f/n.md",
        "Log/%Y/%.3f.md",
        "Log/%S%.3f/n.md",
        "Log\\%Y\\n.md",
    ] {
        let config = Config::from_toml(&config_with_module_path(path))
            .unwrap_or_else(|e| panic!("{path:?} should load: {e}"));
        assert_eq!(config.modules["bad"].path, path);
    }
}

/// The configure screen saves a module's path through
/// `update_module_on_disk`, which restores the file on a validation error.
#[test]
fn a_refused_module_path_save_leaves_the_config_unchanged() {
    let _home = StateHome::new_blocking();
    let dir = tempfile::tempdir().unwrap();
    let config_path = dir.path().join("config.toml");
    let original = config_with_module_path("bad/note.md");
    std::fs::write(&config_path, &original).unwrap();
    let _config = EnvGuard::set("POUR_CONFIG", config_path.to_str().unwrap());

    let result = Config::update_module_on_disk(
        "bad",
        &ModuleUpdates {
            path: Some("Log/%.3f/n.md".to_string()),
            display_name: None,
            mode: None,
            append_under_header: None,
            callout_type: None,
            icon: None,
            daily_link: None,
            append_shallow: None,
            mobile_visible: None,
        },
    );

    match result {
        Err(ConfigError::ValidationError(errors)) => assert!(
            errors
                .iter()
                .any(|e| e.starts_with("module 'bad', path: ") && e.contains("'Log/%.3f/n.md'")),
            "{errors:?}"
        ),
        other => panic!("expected a validation error, got {other:?}"),
    }
    assert_eq!(std::fs::read_to_string(&config_path).unwrap(), original);
}
