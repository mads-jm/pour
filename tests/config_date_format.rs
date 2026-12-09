//! `[vault].date_format` and `frontmatter_date_format`: config load refuses a
//! strftime string chrono can't format, since every writer formats it with a
//! `to_string()` that would panic (#58).

mod common;

use common::{EnvGuard, StateHome};
use pour::config::{Config, ConfigError, VaultUpdates};

/// `value` as a quoted TOML string, so `"` and `\` candidates stay valid TOML.
fn toml_str(value: &str) -> String {
    toml::Value::String(value.to_string()).to_string()
}

fn config_with_vault_date_format(format: Option<&str>) -> String {
    let line = format
        .map(|f| format!("date_format = {}", toml_str(f)))
        .unwrap_or_default();
    format!(
        r#"
[vault]
base_path = "/tmp/vault"
{line}

[modules.t]
mode = "create"
path = "inbox/note.md"

[[modules.t.fields]]
name = "title"
field_type = "text"
prompt = "Title"
"#
    )
}

/// Two create modules; only `bad` carries the `frontmatter_date_format`.
fn config_with_frontmatter_date_format(format: &str) -> String {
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
path = "bad/note.md"
frontmatter_date_format = {}

[[modules.bad.fields]]
name = "title"
field_type = "text"
prompt = "Title"
"#,
        toml_str(format)
    )
}

fn validation_errors(toml: &str) -> Vec<String> {
    match Config::from_toml(toml) {
        Err(ConfigError::ValidationError(errors)) => errors,
        other => panic!("expected a validation error, got {other:?}"),
    }
}

/// What the writers do, minus the panic: format a `DateTime<Local>` with it.
fn chrono_can_format(format: &str) -> bool {
    use std::fmt::Write;
    let mut out = String::new();
    write!(out, "{}", chrono::Local::now().format(format)).is_ok()
}

/// `%` followed by each printable ASCII character, plus the modifier forms
/// and a lone or trailing `%`.
fn candidates() -> Vec<String> {
    let mut all: Vec<String> = (' '..='~').map(|c| format!("%{c}")).collect();
    for extra in ["%:x", "%::x", "%.3x", "%", "Daily/%"] {
        all.push(extra.to_string());
    }
    all
}

#[test]
fn vault_date_format_chrono_cannot_format_fails_to_load() {
    for bad in ["%:x", "%", "Daily/%"] {
        let errors = validation_errors(&config_with_vault_date_format(Some(bad)));
        assert_eq!(errors.len(), 1, "{bad:?}: {errors:?}");
        assert!(
            errors[0].starts_with("[vault] date_format: ")
                && errors[0].contains(&format!("'{bad}'")),
            "{bad:?}: {errors:?}"
        );
    }
}

#[test]
fn vault_date_format_absent_or_valid_loads() {
    let config = Config::from_toml(&config_with_vault_date_format(None)).expect("no key");
    assert_eq!(config.vault.date_format, None);
    for good in ["%Y%m%d", "%Y-%m-%d", "%Y/%m/%d"] {
        let config = Config::from_toml(&config_with_vault_date_format(Some(good))).expect(good);
        assert_eq!(config.vault.date_format.as_deref(), Some(good));
    }
}

#[test]
fn frontmatter_date_format_chrono_cannot_format_fails_the_whole_config() {
    for bad in ["%:x", "%", "%Y-%m-%dT%"] {
        // `good` is valid on its own, but the config as a whole is refused.
        let errors = validation_errors(&config_with_frontmatter_date_format(bad));
        assert_eq!(errors.len(), 1, "{bad:?}: {errors:?}");
        assert!(
            errors[0].starts_with("module 'bad', frontmatter_date_format: ")
                && errors[0].contains(&format!("'{bad}'")),
            "{bad:?}: {errors:?}"
        );
    }
}

#[test]
fn frontmatter_date_format_with_time_still_loads() {
    let config = Config::from_toml(&config_with_frontmatter_date_format("%Y-%m-%dT%H:%M"))
        .expect("should load");
    assert_eq!(
        config.modules["bad"].frontmatter_date_format.as_deref(),
        Some("%Y-%m-%dT%H:%M")
    );
}

#[test]
fn load_check_agrees_with_a_fallible_format() {
    let mut refused = 0;
    for candidate in candidates() {
        let formats = chrono_can_format(&candidate);
        let vault_loads = Config::from_toml(&config_with_vault_date_format(Some(&candidate)));
        assert_eq!(
            vault_loads.is_ok(),
            formats,
            "[vault] date_format {candidate:?}: {vault_loads:?}"
        );
        let module_loads = Config::from_toml(&config_with_frontmatter_date_format(&candidate));
        assert_eq!(
            module_loads.is_ok(),
            formats,
            "frontmatter_date_format {candidate:?}: {module_loads:?}"
        );
        refused += usize::from(!formats);
    }
    // Neither side is vacuous: some candidates format and some don't.
    assert!(refused > 0 && refused < candidates().len(), "{refused}");
}

/// The configure screen's save path: `update_vault_on_disk` writes the API key
/// to `secrets.toml`, and must not when the config it would write is refused.
#[test]
fn refused_vault_save_writes_neither_config_nor_secrets() {
    let _home = StateHome::new_blocking();
    let dir = tempfile::tempdir().unwrap();
    let config_path = dir.path().join("config.toml");
    let secrets_path = dir.path().join("secrets.toml");
    let original = config_with_vault_date_format(Some("%Y-%m-%d"));
    std::fs::write(&config_path, &original).unwrap();
    let _config = EnvGuard::set("POUR_CONFIG", config_path.to_str().unwrap());

    let result = Config::update_vault_on_disk(&VaultUpdates {
        base_path: None,
        api_port: None,
        api_key: Some(Some("new-key".to_string())),
        date_format: Some(Some("%:x".to_string())),
    });

    match result {
        Err(ConfigError::ValidationError(errors)) => assert!(
            errors
                .iter()
                .any(|e| e.contains("[vault] date_format") && e.contains("'%:x'")),
            "{errors:?}"
        ),
        other => panic!("expected a validation error, got {other:?}"),
    }
    assert_eq!(std::fs::read_to_string(&config_path).unwrap(), original);
    assert!(!secrets_path.exists(), "secrets.toml must not be written");
}

/// A save the config accepts still writes the key, after the reorder.
#[test]
fn accepted_vault_save_writes_the_key_and_the_format() {
    let _home = StateHome::new_blocking();
    let dir = tempfile::tempdir().unwrap();
    let config_path = dir.path().join("config.toml");
    std::fs::write(&config_path, config_with_vault_date_format(None)).unwrap();
    let _config = EnvGuard::set("POUR_CONFIG", config_path.to_str().unwrap());

    Config::update_vault_on_disk(&VaultUpdates {
        base_path: None,
        api_port: None,
        api_key: Some(Some("new-key".to_string())),
        date_format: Some(Some("%Y/%m/%d".to_string())),
    })
    .expect("save should succeed");

    assert_eq!(Config::read_secret_api_key().as_deref(), Some("new-key"));
    let written = std::fs::read_to_string(&config_path).unwrap();
    assert!(written.contains(r#"date_format = "%Y/%m/%d""#), "{written}");
    assert!(!written.contains("api_key"), "{written}");
}
