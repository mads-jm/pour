use pour::config::{Config, WriteMode};
use pour::init::generate_config;

fn minimal_template(vault_path: &str) -> String {
    format!(
        r#"
config_version = "0.2.0"
[vault]
base_path = "{vault_path}"
[modules.custom]
mode = "create"
path = "Notes/{{{{title}}}}.md"
[[modules.custom.fields]]
name = "title"
field_type = "text"
prompt = "Title"
required = true
target = "frontmatter"
"#
    )
}

#[test]
fn custom_template_without_placeholder_parses() {
    let content = minimal_template("/my/real/vault");
    let config = Config::from_toml(&content).expect("custom template should parse");
    assert_eq!(config.vault.base_path, "/my/real/vault");
    assert!(config.modules.contains_key("custom"));
    assert!(!config.modules.contains_key("me"));
}

#[test]
fn template_with_placeholder_substitutes_vault() {
    let template = minimal_template("VAULT_PATH_PLACEHOLDER");
    assert!(template.contains("VAULT_PATH_PLACEHOLDER"));

    // Simulate the substitution logic from load_template
    let content = template.replace("VAULT_PATH_PLACEHOLDER", r"C:\\Users\\Test\\vault");
    let config = Config::from_toml(&content).expect("substituted template should parse");
    assert_eq!(config.vault.base_path, r"C:\Users\Test\vault");
}

#[test]
fn generated_config_is_valid_toml() {
    let content = generate_config("/tmp/test-vault");
    let config = Config::from_toml(&content).expect("generated config should parse and validate");
    assert_eq!(config.vault.base_path, "/tmp/test-vault");
    assert!(config.modules.contains_key("me"));
    assert!(config.modules.contains_key("todo"));
    assert!(config.modules.contains_key("note"));
    assert!(config.modules.contains_key("coffee"));
}

#[test]
fn windows_path_escaping() {
    let content = generate_config(r"C:\Users\Joseph\vault");
    let config = Config::from_toml(&content).expect("windows path should be escaped correctly");
    assert_eq!(config.vault.base_path, r"C:\Users\Joseph\vault");
}

#[test]
fn vault_path_with_quotes() {
    let content = generate_config(r#"C:\Users\My "Vault"\notes"#);
    let config = Config::from_toml(&content).expect("quoted path should be escaped correctly");
    assert_eq!(config.vault.base_path, r#"C:\Users\My "Vault"\notes"#);
}

#[test]
fn default_modules_structure() {
    let content = generate_config("/vault");
    let config = Config::from_toml(&content).unwrap();

    let me = &config.modules["me"];
    assert_eq!(me.mode, WriteMode::Append);
    assert!(me.append_under_header.is_some());
    assert_eq!(me.fields.len(), 2);

    let todo = &config.modules["todo"];
    assert_eq!(todo.mode, WriteMode::Append);
    assert!(todo.append_under_header.is_some());
    assert_eq!(todo.fields.len(), 1);

    let note = &config.modules["note"];
    assert_eq!(note.mode, WriteMode::Create);
    assert_eq!(note.fields.len(), 2);

    let coffee = &config.modules["coffee"];
    assert_eq!(coffee.mode, WriteMode::Create);
    assert_eq!(coffee.fields.len(), 20);
}

/// Run `pour init` with `typed` at the `Vault path:` prompt. `HOME` is an empty
/// temp dir, so no vault is detected and the prompt is the first thing read.
/// Returns the output and whether the config was written.
#[cfg(unix)]
fn init_with_typed_path(typed: &str) -> (std::process::Output, bool) {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let state = dir.path().join("state");
    std::fs::create_dir(&home).unwrap();
    let config = dir.path().join("config.toml");

    let mut child = Command::new(env!("CARGO_BIN_EXE_pour"))
        .arg("init")
        .env("HOME", &home)
        .env("POUR_HOME", &state)
        .env("POUR_CONFIG", &config)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn pour init");
    writeln!(child.stdin.take().unwrap(), "{typed}").unwrap();
    let out = child.wait_with_output().unwrap();
    (out, config.exists())
}

/// #87: a typed `~` or relative path is refused at the prompt, before a config
/// is generated, and nothing is written.
#[cfg(unix)]
#[test]
fn init_refuses_a_typed_relative_vault_path() {
    for (typed, reason) in [
        ("~/Vault", "must be an absolute path — '~' is not expanded"),
        ("vault", "must be an absolute path"),
        ("./vault", "must be an absolute path"),
    ] {
        let (out, written) = init_with_typed_path(typed);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{typed:?}: {stderr}");
        assert!(
            stderr.contains(&format!("pour init: vault path: {reason}\n")),
            "{typed:?}: {stderr}"
        );
        assert!(!stderr.contains("generated config"), "{typed:?}: {stderr}");
        assert!(!written, "{typed:?}: a config was written");
    }
}

/// The same run with an absolute path writes the config, so the refusals above
/// come from the path and not from the harness.
#[cfg(unix)]
#[test]
fn init_accepts_a_typed_absolute_vault_path() {
    let (out, written) = init_with_typed_path("/nonexistent/vault");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{stderr}");
    assert!(written);
}
