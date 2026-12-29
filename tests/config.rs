use pour::config::Config;
use pour::config::{
    ConfigError, FieldTarget, FieldType, SubFieldType, TemplateFieldType, WriteMode,
};

/// A representative config string that exercises every struct and enum variant.
const SAMPLE_TOML: &str = r#####"
[vault]
base_path = "C:/Users/Joseph/obsidian-vault"
api_port = 27124
api_key = "secret-token"

[modules.me]
mode = "append"
path = "Journal/%Y/%Y-%m-%d.md"
append_under_header = "## Log"
append_template = "#### {{time}}\n> [!note] {{title}}\n> {{body}}"
display_name = "Journal"

[[modules.me.fields]]
name = "title"
field_type = "text"
prompt = "Title (optional)"
target = "body"

[[modules.me.fields]]
name = "body"
field_type = "textarea"
prompt = "What's on your mind?"
required = true
target = "body"

[modules.coffee]
mode = "create"
path = "Coffee/%Y/%Y-%m-%d-%H%M%S.md"
display_name = "Coffee"

[[modules.coffee.fields]]
name = "brew_method"
field_type = "static_select"
prompt = "Brew method"
required = true
options = ["V60", "AeroPress", "Espresso", "French Press"]
target = "frontmatter"

[[modules.coffee.fields]]
name = "bean"
field_type = "dynamic_select"
prompt = "Bean"
source = "Coffee/Beans"

[[modules.coffee.fields]]
name = "rating"
field_type = "number"
prompt = "Rating (1-5)"
default = "3"

[[modules.coffee.fields]]
name = "notes"
field_type = "textarea"
prompt = "Tasting notes"
target = "body"
"#####;

#[test]
fn round_trip_sample_config() {
    // Hold the env lock to prevent POUR_API_KEY leaking from concurrent tests.
    let _lock = SECRETS_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let config = Config::from_toml(SAMPLE_TOML).expect("should parse sample TOML");

    // Vault
    assert_eq!(config.vault.base_path, "C:/Users/Joseph/obsidian-vault");
    assert_eq!(config.vault.api_port, Some(27124));
    assert_eq!(config.vault.api_key.as_deref(), Some("secret-token"));

    // Modules exist
    assert!(config.modules.contains_key("me"));
    assert!(config.modules.contains_key("coffee"));

    // Module: me
    let me = &config.modules["me"];
    assert_eq!(me.mode, WriteMode::Append);
    assert_eq!(me.append_under_header.as_deref(), Some("## Log"));
    assert!(me.append_template.is_some());
    assert_eq!(me.fields.len(), 2);
    assert_eq!(me.fields[0].field_type, FieldType::Text);
    assert_eq!(me.fields[0].target, Some(FieldTarget::Body));
    assert_eq!(me.fields[1].field_type, FieldType::Textarea);
    assert_eq!(me.fields[1].target, Some(FieldTarget::Body));

    // Module: coffee
    let coffee = &config.modules["coffee"];
    assert_eq!(coffee.mode, WriteMode::Create);
    assert_eq!(coffee.fields.len(), 4);

    // static_select field
    let brew = &coffee.fields[0];
    assert_eq!(brew.field_type, FieldType::StaticSelect);
    assert_eq!(brew.options.as_ref().unwrap().len(), 4);

    // dynamic_select field
    let bean = &coffee.fields[1];
    assert_eq!(bean.field_type, FieldType::DynamicSelect);
    assert_eq!(bean.source.as_deref(), Some("Coffee/Beans"));

    // number field with default
    let rating = &coffee.fields[2];
    assert_eq!(rating.field_type, FieldType::Number);
    assert_eq!(rating.default.as_deref(), Some("3"));

    // textarea field
    let notes = &coffee.fields[3];
    assert_eq!(notes.field_type, FieldType::Textarea);
    assert_eq!(notes.target, Some(FieldTarget::Body));
}

#[test]
fn api_port_defaults_when_omitted() {
    let toml_str = r####"
[vault]
base_path = "/tmp/vault"

[modules.test]
mode = "create"
path = "test.md"

[[modules.test.fields]]
name = "title"
field_type = "text"
prompt = "Title"
"####;
    let config = Config::from_toml(toml_str).expect("should parse");
    assert_eq!(config.vault.api_port, Some(27124));
}

#[test]
fn minimal_config_parses() {
    let toml_str = r####"
[vault]
base_path = "/tmp/vault"

[modules.quick]
mode = "create"
path = "quick.md"

[[modules.quick.fields]]
name = "note"
field_type = "text"
prompt = "Note"
"####;
    let config = Config::from_toml(toml_str).expect("should parse minimal config");
    assert_eq!(config.modules.len(), 1);
    assert!(config.modules.contains_key("quick"));
}

#[test]
fn valid_config_parses_via_from_str() {
    let result = Config::from_toml(SAMPLE_TOML);
    assert!(result.is_ok(), "valid config should parse: {result:?}");
}

#[test]
fn module_with_no_fields_fails_validation() {
    let toml_str = r####"
[vault]
base_path = "/tmp/vault"

[modules.empty]
mode = "create"
path = "empty.md"
fields = []
"####;
    let result = Config::from_toml(toml_str);
    assert!(result.is_err());
    let err = result.unwrap_err();
    let msg = err.to_string();
    assert!(
        msg.contains("at least one field"),
        "expected 'at least one field' error, got: {msg}"
    );
}

#[test]
fn append_mode_without_header_fails_validation() {
    let toml_str = r####"
[vault]
base_path = "/tmp/vault"

[modules.journal]
mode = "append"
path = "journal.md"

[[modules.journal.fields]]
name = "body"
field_type = "textarea"
prompt = "Write"
"####;
    let result = Config::from_toml(toml_str);
    assert!(result.is_err());
    let msg = result.unwrap_err().to_string();
    assert!(
        msg.contains("append_under_header"),
        "expected append_under_header error, got: {msg}"
    );
}

#[test]
fn static_select_without_options_fails_validation() {
    let toml_str = r####"
[vault]
base_path = "/tmp/vault"

[modules.test]
mode = "create"
path = "test.md"

[[modules.test.fields]]
name = "choice"
field_type = "static_select"
prompt = "Pick one"
"####;
    let result = Config::from_toml(toml_str);
    assert!(result.is_err());
    let msg = result.unwrap_err().to_string();
    assert!(
        msg.contains("static_select requires 'options'"),
        "expected options error, got: {msg}"
    );
}

#[test]
fn static_select_with_empty_options_fails_validation() {
    let toml_str = r####"
[vault]
base_path = "/tmp/vault"

[modules.test]
mode = "create"
path = "test.md"

[[modules.test.fields]]
name = "choice"
field_type = "static_select"
prompt = "Pick one"
options = []
"####;
    let result = Config::from_toml(toml_str);
    assert!(result.is_err());
    let msg = result.unwrap_err().to_string();
    assert!(
        msg.contains("must not be empty"),
        "expected empty options error, got: {msg}"
    );
}

#[test]
fn dynamic_select_without_source_fails_validation() {
    let toml_str = r####"
[vault]
base_path = "/tmp/vault"

[modules.test]
mode = "create"
path = "test.md"

[[modules.test.fields]]
name = "item"
field_type = "dynamic_select"
prompt = "Select item"
"####;
    let result = Config::from_toml(toml_str);
    assert!(result.is_err());
    let msg = result.unwrap_err().to_string();
    assert!(
        msg.contains("dynamic_select requires 'source'"),
        "expected source error, got: {msg}"
    );
}

#[test]
fn dynamic_select_source_with_path_traversal_fails_validation() {
    let toml_str = r####"
[vault]
base_path = "/tmp/vault"

[modules.test]
mode = "create"
path = "test.md"

[[modules.test.fields]]
name = "item"
field_type = "dynamic_select"
prompt = "Select item"
source = "../../etc/secrets"
"####;
    let result = Config::from_toml(toml_str);
    assert!(result.is_err());
    let msg = result.unwrap_err().to_string();
    assert!(
        msg.contains("must not contain '..'"),
        "expected path traversal error, got: {msg}"
    );
}

#[test]
fn invalid_toml_produces_parse_error() {
    let result = Config::from_toml("this is not valid toml {{{{");
    assert!(result.is_err());
    let msg = result.unwrap_err().to_string();
    assert!(
        msg.contains("failed to parse config"),
        "expected parse error, got: {msg}"
    );
}

#[test]
fn api_key_env_var_overrides_config() {
    use tempfile::tempdir;
    // Shares SECRETS_ENV_LOCK to prevent racing with other env-var tests.
    let _lock = SECRETS_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());

    let dir = tempdir().unwrap();
    let config_path = dir.path().join("config.toml");
    std::fs::write(&config_path, SAMPLE_TOML).unwrap();

    // SAFETY: serialized by SECRETS_ENV_LOCK mutex.
    unsafe {
        std::env::set_var("POUR_CONFIG", &config_path);
        std::env::set_var("POUR_API_KEY", "env-secret");
    }
    let result = Config::load();
    // Clean up before asserting so a panic cannot leak state.
    unsafe {
        std::env::remove_var("POUR_API_KEY");
        std::env::remove_var("POUR_CONFIG");
    }

    let config = result.expect("should parse");
    assert_eq!(config.vault.api_key.as_deref(), Some("env-secret"));
}

#[test]
fn load_with_pour_config_env_var_nonexistent_file() {
    let _lock = SECRETS_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    unsafe {
        std::env::set_var("POUR_CONFIG", "/nonexistent/path/config.toml");
    }
    let result = Config::load();
    unsafe {
        std::env::remove_var("POUR_CONFIG");
    }

    assert!(result.is_err());
    let msg = result.unwrap_err().to_string();
    assert!(
        msg.contains("not found"),
        "expected not found error, got: {msg}"
    );
}

#[test]
fn load_from_pour_config_env_var() {
    let _lock = SECRETS_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    // Write a temp config file and point POUR_CONFIG at it
    let dir = std::env::temp_dir().join("pour_test_load");
    std::fs::create_dir_all(&dir).unwrap();
    let config_path = dir.join("config.toml");
    std::fs::write(
        &config_path,
        r####"
[vault]
base_path = "/tmp/vault"

[modules.test]
mode = "create"
path = "test.md"

[[modules.test.fields]]
name = "title"
field_type = "text"
prompt = "Title"
"####,
    )
    .unwrap();

    unsafe {
        std::env::set_var("POUR_CONFIG", config_path.to_str().unwrap());
    }
    let result = Config::load();
    unsafe {
        std::env::remove_var("POUR_CONFIG");
    }
    let _ = std::fs::remove_dir_all(&dir);

    let config = result.expect("should load from POUR_CONFIG");
    assert_eq!(config.vault.base_path, "/tmp/vault");
    assert!(config.modules.contains_key("test"));
}

// --- Path validation tests ---

/// Helper: build a minimal config TOML with the given module path.
fn config_with_module_path(path: &str) -> String {
    format!(
        r#"
[vault]
base_path = "/tmp/vault"

[modules.test]
mode = "create"
path = "{path}"

[[modules.test.fields]]
name = "title"
field_type = "text"
prompt = "Title"
"#
    )
}

/// Helper: build a minimal config TOML with a dynamic_select source path.
fn config_with_source_path(source: &str) -> String {
    format!(
        r#"
[vault]
base_path = "/tmp/vault"

[modules.test]
mode = "create"
path = "valid/path.md"

[[modules.test.fields]]
name = "item"
field_type = "dynamic_select"
prompt = "Select"
source = "{source}"
"#
    )
}

#[test]
fn module_path_rejects_unix_absolute() {
    let result = Config::from_toml(&config_with_module_path("/etc/passwd"));
    assert!(result.is_err());
    let msg = result.unwrap_err().to_string();
    assert!(msg.contains("vault-relative"), "got: {msg}");
}

#[test]
fn module_path_rejects_windows_drive() {
    let result = Config::from_toml(&config_with_module_path("C:\\\\Users\\\\vault\\\\note.md"));
    assert!(result.is_err());
    let msg = result.unwrap_err().to_string();
    assert!(msg.contains("drive-qualified"), "got: {msg}");
}

#[test]
fn module_path_rejects_windows_drive_forward_slash() {
    let result = Config::from_toml(&config_with_module_path("D:/vault/note.md"));
    assert!(result.is_err());
    let msg = result.unwrap_err().to_string();
    assert!(msg.contains("drive-qualified"), "got: {msg}");
}

#[test]
fn module_path_rejects_unc_backslash() {
    let result = Config::from_toml(&config_with_module_path(
        "\\\\\\\\server\\\\share\\\\note.md",
    ));
    assert!(result.is_err());
    let msg = result.unwrap_err().to_string();
    assert!(msg.contains("UNC"), "got: {msg}");
}

#[test]
fn module_path_rejects_unc_forward_slash() {
    // //server/share starts with '/' so it's caught as absolute — correct behavior
    let result = Config::from_toml(&config_with_module_path("//server/share/note.md"));
    assert!(result.is_err());
    let msg = result.unwrap_err().to_string();
    assert!(msg.contains("vault-relative"), "got: {msg}");
}

#[test]
fn module_path_rejects_traversal() {
    let result = Config::from_toml(&config_with_module_path("Journal/../../etc/passwd"));
    assert!(result.is_err());
    let msg = result.unwrap_err().to_string();
    assert!(msg.contains("traversal"), "got: {msg}");
}

#[test]
fn module_path_rejects_leading_traversal() {
    let result = Config::from_toml(&config_with_module_path("../outside.md"));
    assert!(result.is_err());
    let msg = result.unwrap_err().to_string();
    assert!(msg.contains("traversal"), "got: {msg}");
}

#[test]
fn module_path_accepts_vault_relative() {
    let result = Config::from_toml(&config_with_module_path("Journal/%Y/%Y-%m-%d.md"));
    assert!(result.is_ok(), "vault-relative path should be accepted");
}

#[test]
fn source_path_rejects_absolute() {
    let result = Config::from_toml(&config_with_source_path("/etc/secrets"));
    assert!(result.is_err());
    let msg = result.unwrap_err().to_string();
    assert!(msg.contains("vault-relative"), "got: {msg}");
}

#[test]
fn source_path_rejects_windows_drive() {
    let result = Config::from_toml(&config_with_source_path("C:\\\\Data\\\\beans"));
    assert!(result.is_err());
    let msg = result.unwrap_err().to_string();
    assert!(msg.contains("drive-qualified"), "got: {msg}");
}

#[test]
fn source_path_rejects_traversal() {
    let result = Config::from_toml(&config_with_source_path("../../etc/secrets"));
    assert!(result.is_err());
    let msg = result.unwrap_err().to_string();
    assert!(msg.contains("traversal"), "got: {msg}");
}

// --- composite_array tests ---

const COMPOSITE_TOML: &str = r####"
[vault]
base_path = "/tmp/vault"

[modules.coffee]
mode = "create"
path = "Coffee/log.md"

[[modules.coffee.fields]]
name = "bean"
field_type = "text"
prompt = "Bean"

[[modules.coffee.fields]]
name = "recipe"
field_type = "composite_array"
prompt = "Brew stages"

[[modules.coffee.fields.sub_fields]]
name = "pour"
field_type = "number"
prompt = "Pour (g)"

[[modules.coffee.fields.sub_fields]]
name = "time"
field_type = "number"
prompt = "Time (s)"

[[modules.coffee.fields.sub_fields]]
name = "technique"
field_type = "static_select"
prompt = "Technique"
options = ["Bloom", "Spiral", "Center", "Pulse"]
"####;

#[test]
fn composite_array_parses() {
    let config = Config::from_toml(COMPOSITE_TOML).expect("should parse composite_array config");
    let coffee = &config.modules["coffee"];
    assert_eq!(coffee.fields.len(), 2);

    let recipe = &coffee.fields[1];
    assert_eq!(recipe.field_type, FieldType::CompositeArray);
    assert_eq!(recipe.name, "recipe");

    let subs = recipe
        .sub_fields
        .as_ref()
        .expect("sub_fields should be Some");
    assert_eq!(subs.len(), 3);

    assert_eq!(subs[0].name, "pour");
    assert_eq!(subs[0].field_type, SubFieldType::Number);

    assert_eq!(subs[1].name, "time");
    assert_eq!(subs[1].field_type, SubFieldType::Number);

    assert_eq!(subs[2].name, "technique");
    assert_eq!(subs[2].field_type, SubFieldType::StaticSelect);
    assert_eq!(subs[2].options.as_ref().unwrap().len(), 4);
}

#[test]
fn composite_array_without_sub_fields_fails() {
    let toml_str = r####"
[vault]
base_path = "/tmp/vault"

[modules.test]
mode = "create"
path = "test.md"

[[modules.test.fields]]
name = "recipe"
field_type = "composite_array"
prompt = "Stages"
"####;
    let result = Config::from_toml(toml_str);
    assert!(result.is_err());
    let msg = result.unwrap_err().to_string();
    assert!(
        msg.contains("composite_array requires 'sub_fields'"),
        "got: {msg}"
    );
}

#[test]
fn composite_array_with_empty_sub_fields_fails() {
    let toml_str = r####"
[vault]
base_path = "/tmp/vault"

[modules.test]
mode = "create"
path = "test.md"

[[modules.test.fields]]
name = "recipe"
field_type = "composite_array"
prompt = "Stages"
sub_fields = []
"####;
    let result = Config::from_toml(toml_str);
    assert!(result.is_err());
    let msg = result.unwrap_err().to_string();
    assert!(msg.contains("must not be empty"), "got: {msg}");
}

#[test]
fn composite_array_select_sub_field_without_options_fails() {
    let toml_str = r####"
[vault]
base_path = "/tmp/vault"

[modules.test]
mode = "create"
path = "test.md"

[[modules.test.fields]]
name = "recipe"
field_type = "composite_array"
prompt = "Stages"

[[modules.test.fields.sub_fields]]
name = "technique"
field_type = "static_select"
prompt = "Technique"
"####;
    let result = Config::from_toml(toml_str);
    assert!(result.is_err());
    let msg = result.unwrap_err().to_string();
    assert!(
        msg.contains("sub_field 'technique': static_select requires 'options'"),
        "got: {msg}"
    );
}

#[test]
fn composite_array_duplicate_sub_field_names_fails() {
    let toml_str = r####"
[vault]
base_path = "/tmp/vault"

[modules.test]
mode = "create"
path = "test.md"

[[modules.test.fields]]
name = "recipe"
field_type = "composite_array"
prompt = "Stages"

[[modules.test.fields.sub_fields]]
name = "pour"
field_type = "number"
prompt = "Pour"

[[modules.test.fields.sub_fields]]
name = "pour"
field_type = "number"
prompt = "Pour again"
"####;
    let result = Config::from_toml(toml_str);
    assert!(result.is_err());
    let msg = result.unwrap_err().to_string();
    assert!(
        msg.contains("duplicate sub_field name 'pour'"),
        "got: {msg}"
    );
}

#[test]
fn validate_rejects_duplicate_module_field_names() {
    let toml_str = r####"
[vault]
base_path = "/tmp/vault"

[modules.brew]
mode = "create"
path = "brew.md"

[[modules.brew.fields]]
name = "grind"
field_type = "text"
prompt = "Grind size"

[[modules.brew.fields]]
name = "grind"
field_type = "number"
prompt = "Grind size (duplicate)"
"####;
    let result = Config::from_toml(toml_str);
    assert!(result.is_err());
    let msg = result.unwrap_err().to_string();
    assert!(
        msg.contains("module 'brew': duplicate field name 'grind'"),
        "got: {msg}"
    );
}

#[test]
fn existing_sample_toml_still_parses_with_composite_array() {
    // Regression guard: the original SAMPLE_TOML must still parse.
    let config = Config::from_toml(SAMPLE_TOML).expect("SAMPLE_TOML should still parse");
    assert!(config.modules.contains_key("me"));
    assert!(config.modules.contains_key("coffee"));
}

#[test]
fn callout_type_parses_on_module() {
    let toml = r###"
[vault]
base_path = "/tmp"

[modules.journal]
mode = "append"
path = "Journal/daily.md"
append_under_header = "## Log"
callout_type = "tip"

[[modules.journal.fields]]
name = "body"
field_type = "textarea"
prompt = "Body"
"###;
    let config = Config::from_toml(toml).unwrap();
    let module = &config.modules["journal"];
    assert_eq!(module.callout_type.as_deref(), Some("tip"));
}

#[test]
fn callout_parses_on_field() {
    let toml = r#"
[vault]
base_path = "/tmp"

[modules.test]
mode = "create"
path = "Test/note.md"

[[modules.test.fields]]
name = "notes"
field_type = "textarea"
prompt = "Notes"
callout = "warning"
"#;
    let config = Config::from_toml(toml).unwrap();
    let field = &config.modules["test"].fields[0];
    assert_eq!(field.callout.as_deref(), Some("warning"));
}

// --- allow_create tests ---

#[test]
fn allow_create_on_dynamic_select_is_valid() {
    let toml_str = r####"
[vault]
base_path = "/tmp/vault"

[modules.test]
mode = "create"
path = "test.md"

[[modules.test.fields]]
name = "bean"
field_type = "dynamic_select"
prompt = "Select bean"
source = "Coffee/Beans"
allow_create = true
"####;
    let config =
        Config::from_toml(toml_str).expect("allow_create on dynamic_select should be valid");
    let field = &config.modules["test"].fields[0];
    assert_eq!(field.allow_create, Some(true));
}

#[test]
fn allow_create_on_text_field_fails_validation() {
    let toml_str = r####"
[vault]
base_path = "/tmp/vault"

[modules.test]
mode = "create"
path = "test.md"

[[modules.test.fields]]
name = "title"
field_type = "text"
prompt = "Title"
allow_create = true
"####;
    let result = Config::from_toml(toml_str);
    assert!(result.is_err());
    let msg = result.unwrap_err().to_string();
    assert!(
        msg.contains("allow_create is only valid on dynamic_select"),
        "expected allow_create type restriction error, got: {msg}"
    );
}

#[test]
fn allow_create_false_on_non_dynamic_select_fails_validation() {
    let toml_str = r####"
[vault]
base_path = "/tmp/vault"

[modules.test]
mode = "create"
path = "test.md"

[[modules.test.fields]]
name = "title"
field_type = "text"
prompt = "Title"
allow_create = false
"####;
    let result = Config::from_toml(toml_str);
    assert!(result.is_err());
    let msg = result.unwrap_err().to_string();
    assert!(
        msg.contains("allow_create is only valid on dynamic_select"),
        "expected allow_create type restriction error, got: {msg}"
    );
}

#[test]
fn allow_create_absent_defaults_to_none() {
    // Backward compat: existing configs without allow_create must parse identically.
    let config = Config::from_toml(SAMPLE_TOML).expect("SAMPLE_TOML should parse");
    let bean = &config.modules["coffee"].fields[1];
    assert_eq!(bean.field_type, FieldType::DynamicSelect);
    assert_eq!(
        bean.allow_create, None,
        "allow_create should default to None"
    );
}

#[test]
fn callout_fields_default_to_none() {
    let config = Config::from_toml(SAMPLE_TOML).unwrap();
    let me = &config.modules["me"];
    assert!(
        me.callout_type.is_none(),
        "callout_type should default to None"
    );
    assert!(
        me.fields[0].callout.is_none(),
        "field callout should default to None"
    );
}

// --- Template tests ---

/// Helper: build a minimal valid config with a template section appended.
fn config_with_template(template_toml: &str) -> String {
    format!(
        r#"
[vault]
base_path = "/tmp/vault"

[modules.test]
mode = "create"
path = "Test/{{{{title}}}}.md"

[[modules.test.fields]]
name = "title"
field_type = "text"
prompt = "Title"

{template_toml}
"#
    )
}

#[test]
fn config_with_templates_parses() {
    let toml = config_with_template(
        r#"
[templates.bean_template]
path = "Coffee/Beans/{{name}}.md"

[[templates.bean_template.fields]]
name = "origin"
field_type = "text"
prompt = "Origin country"

[[templates.bean_template.fields]]
name = "roast"
field_type = "static_select"
prompt = "Roast level"
options = ["Light", "Medium", "Dark"]
"#,
    );
    let config = Config::from_toml(&toml).unwrap();
    let templates = config.templates.as_ref().expect("templates should be Some");
    let bean = &templates["bean_template"];
    assert_eq!(bean.fields.len(), 2);
    assert_eq!(bean.path, "Coffee/Beans/{{name}}.md");
    assert_eq!(bean.fields[0].field_type, TemplateFieldType::Text);
    assert_eq!(bean.fields[1].field_type, TemplateFieldType::StaticSelect);
}

#[test]
fn config_without_templates_parses() {
    let config = Config::from_toml(SAMPLE_TOML).unwrap();
    assert!(config.templates.is_none());
}

#[test]
fn template_path_without_name_placeholder_fails() {
    let toml = config_with_template(
        r#"
[templates.bad]
path = "Coffee/Beans/test.md"

[[templates.bad.fields]]
name = "origin"
field_type = "text"
prompt = "Origin"
"#,
    );
    let err = Config::from_toml(&toml).unwrap_err().to_string();
    assert!(
        err.contains("path must contain"),
        "expected path placeholder error, got: {err}"
    );
}

#[test]
fn template_path_with_a_field_token_loads() {
    let toml = config_with_template(
        r#"
[templates.brewer]
path = "Brewers/{{category}}/{{name}}.md"

[[templates.brewer.fields]]
name = "category"
field_type = "text"
prompt = "Category"
"#,
    );
    Config::from_toml(&toml).expect("a token naming a template field is valid");
}

#[test]
fn template_path_with_an_unknown_token_fails() {
    for path in [
        "Brewers/{{categroy}}/{{name}}.md",
        "Brewers/{{ category }}/{{name}}.md",
        "Brewers/{{category/{{name}}.md",
    ] {
        let toml = config_with_template(&format!(
            r#"
[templates.brewer]
path = "{path}"

[[templates.brewer.fields]]
name = "category"
field_type = "text"
prompt = "Category"
"#
        ));
        let err = Config::from_toml(&toml).unwrap_err().to_string();
        assert!(
            err.contains("template 'brewer': path token"),
            "{path}: {err}"
        );
    }
}

#[test]
fn template_path_with_traversal_fails() {
    let toml = config_with_template(
        r#"
[templates.bad]
path = "Coffee/../Beans/{{name}}.md"

[[templates.bad.fields]]
name = "origin"
field_type = "text"
prompt = "Origin"
"#,
    );
    let err = Config::from_toml(&toml).unwrap_err().to_string();
    assert!(
        err.contains(".."),
        "expected path traversal error, got: {err}"
    );
}

#[test]
fn template_with_no_fields_fails() {
    let toml = config_with_template(
        r#"
[templates.bad]
path = "Coffee/Beans/{{name}}.md"
fields = []
"#,
    );
    let err = Config::from_toml(&toml).unwrap_err().to_string();
    assert!(
        err.contains("must have at least one field"),
        "expected empty fields error, got: {err}"
    );
}

#[test]
fn template_with_duplicate_field_names_fails() {
    let toml = config_with_template(
        r#"
[templates.bad]
path = "Coffee/Beans/{{name}}.md"

[[templates.bad.fields]]
name = "origin"
field_type = "text"
prompt = "Origin"

[[templates.bad.fields]]
name = "origin"
field_type = "number"
prompt = "Origin again"
"#,
    );
    let err = Config::from_toml(&toml).unwrap_err().to_string();
    assert!(
        err.contains("duplicate field name"),
        "expected duplicate field error, got: {err}"
    );
}

#[test]
fn template_static_select_without_options_fails() {
    let toml = config_with_template(
        r#"
[templates.bad]
path = "Coffee/Beans/{{name}}.md"

[[templates.bad.fields]]
name = "roast"
field_type = "static_select"
prompt = "Roast level"
"#,
    );
    let err = Config::from_toml(&toml).unwrap_err().to_string();
    assert!(
        err.contains("static_select requires"),
        "expected missing options error, got: {err}"
    );
}

#[test]
fn template_static_select_with_empty_options_fails() {
    let toml = config_with_template(
        r#"
[templates.bad]
path = "Coffee/Beans/{{name}}.md"

[[templates.bad.fields]]
name = "roast"
field_type = "static_select"
prompt = "Roast level"
options = []
"#,
    );
    let err = Config::from_toml(&toml).unwrap_err().to_string();
    assert!(
        err.contains("must not be empty"),
        "expected empty options error, got: {err}"
    );
}

// --- create_template cross-reference validation tests ---

/// Helper: config with a dynamic_select field and optionally a template section.
fn config_with_create_template(field_extra: &str, template_section: &str) -> String {
    format!(
        r#"
[vault]
base_path = "/tmp/vault"

[modules.test]
mode = "create"
path = "Test/test.md"

[[modules.test.fields]]
name = "bean"
field_type = "dynamic_select"
prompt = "Bean"
source = "Coffee/Beans"
{field_extra}

{template_section}
"#
    )
}

const VALID_TEMPLATE: &str = r#"
[templates.bean_template]
path = "Coffee/Beans/{{name}}.md"

[[templates.bean_template.fields]]
name = "origin"
field_type = "text"
prompt = "Origin"
"#;

#[test]
fn create_template_on_non_dynamic_select_fails() {
    let toml = format!(
        r#"
[vault]
base_path = "/tmp/vault"

[modules.test]
mode = "create"
path = "Test/test.md"

[[modules.test.fields]]
name = "title"
field_type = "text"
prompt = "Title"
allow_create = true
create_template = "bean_template"

{VALID_TEMPLATE}
"#
    );
    let err = Config::from_toml(&toml).unwrap_err().to_string();
    assert!(
        err.contains("create_template is only valid on dynamic_select"),
        "expected field type error, got: {err}"
    );
}

#[test]
fn create_template_without_allow_create_fails() {
    let toml = config_with_create_template(r#"create_template = "bean_template""#, VALID_TEMPLATE);
    let err = Config::from_toml(&toml).unwrap_err().to_string();
    assert!(
        err.contains("create_template requires allow_create = true"),
        "expected allow_create requirement error, got: {err}"
    );
}

#[test]
fn create_template_referencing_nonexistent_template_fails() {
    let toml = config_with_create_template(
        r#"allow_create = true
create_template = "nonexistent""#,
        VALID_TEMPLATE,
    );
    let err = Config::from_toml(&toml).unwrap_err().to_string();
    assert!(
        err.contains("create_template references unknown template 'nonexistent'"),
        "expected unknown template error, got: {err}"
    );
}

#[test]
fn post_create_command_without_create_template_fails() {
    let toml = config_with_create_template(
        r#"allow_create = true
post_create_command = "templater:run""#,
        VALID_TEMPLATE,
    );
    let err = Config::from_toml(&toml).unwrap_err().to_string();
    assert!(
        err.contains("post_create_command requires create_template to be set"),
        "expected post_create_command error, got: {err}"
    );
}

#[test]
fn valid_create_template_with_allow_create_and_existing_template_passes() {
    let toml = config_with_create_template(
        r#"allow_create = true
create_template = "bean_template""#,
        VALID_TEMPLATE,
    );
    Config::from_toml(&toml).expect("valid create_template config should pass");
}

#[test]
fn template_field_named_date_is_rejected() {
    let toml = config_with_template(
        r#"
[templates.bad]
path = "Beans/{{name}}.md"

[[templates.bad.fields]]
name = "date"
field_type = "text"
prompt = "Date"
"#,
    );
    let err = Config::from_toml(&toml).unwrap_err().to_string();
    assert!(
        err.contains("'date' is reserved"),
        "expected reserved field name error, got: {err}"
    );
}

#[test]
fn template_field_named_name_is_rejected() {
    let toml = config_with_template(
        r#"
[templates.bad]
path = "Beans/{{name}}.md"

[[templates.bad.fields]]
name = "name"
field_type = "text"
prompt = "Name"
"#,
    );
    let err = Config::from_toml(&toml).unwrap_err().to_string();
    assert!(
        err.contains("'name' is reserved"),
        "expected reserved field name error, got: {err}"
    );
}

#[test]
fn valid_create_template_with_post_create_command_passes() {
    let toml = config_with_create_template(
        r#"allow_create = true
create_template = "bean_template"
post_create_command = "templater:run""#,
        VALID_TEMPLATE,
    );
    Config::from_toml(&toml).expect("valid create_template + post_create_command should pass");
}

// --- show_when tests ---

/// Helper: minimal config with a show_when clause on the second field.
fn config_with_show_when(show_when_toml: &str) -> String {
    format!(
        r#"
[vault]
base_path = "/tmp/vault"

[modules.test]
mode = "create"
path = "test.md"

[[modules.test.fields]]
name = "brew_method"
field_type = "static_select"
prompt = "Brew method"
options = ["Espresso", "AeroPress", "V60"]

[[modules.test.fields]]
name = "pressure"
field_type = "number"
prompt = "Pressure (bar)"
{show_when_toml}
"#
    )
}

#[test]
fn show_when_equals_deserializes_correctly() {
    let toml =
        config_with_show_when(r#"show_when = { field = "brew_method", equals = "Espresso" }"#);
    let config = Config::from_toml(&toml).expect("show_when equals should parse");
    let field = &config.modules["test"].fields[1];
    let sw = field.show_when.as_ref().expect("show_when should be Some");
    assert_eq!(sw.field, "brew_method");
    assert_eq!(sw.equals.as_deref(), Some("Espresso"));
    assert!(sw.one_of.is_none());
}

#[test]
fn show_when_one_of_deserializes_correctly() {
    let toml = config_with_show_when(
        r#"show_when = { field = "brew_method", one_of = ["Espresso", "AeroPress"] }"#,
    );
    let config = Config::from_toml(&toml).expect("show_when one_of should parse");
    let field = &config.modules["test"].fields[1];
    let sw = field.show_when.as_ref().expect("show_when should be Some");
    assert_eq!(sw.field, "brew_method");
    assert!(sw.equals.is_none());
    let one_of = sw.one_of.as_ref().expect("one_of should be Some");
    assert_eq!(one_of, &["Espresso", "AeroPress"]);
}

#[test]
fn show_when_neither_equals_nor_one_of_fails_validation() {
    let toml = config_with_show_when(r#"show_when = { field = "brew_method" }"#);
    let result = Config::from_toml(&toml);
    assert!(result.is_err());
    let msg = result.unwrap_err().to_string();
    assert!(
        msg.contains("show_when on field 'pressure': must specify 'equals' or 'one_of'"),
        "expected missing condition error, got: {msg}"
    );
}

#[test]
fn show_when_both_equals_and_one_of_fails_validation() {
    let toml = config_with_show_when(
        r#"show_when = { field = "brew_method", equals = "Espresso", one_of = ["Espresso", "AeroPress"] }"#,
    );
    let result = Config::from_toml(&toml);
    assert!(result.is_err());
    let msg = result.unwrap_err().to_string();
    assert!(
        msg.contains(
            "show_when on field 'pressure': specify either 'equals' or 'one_of', not both"
        ),
        "expected conflicting condition error, got: {msg}"
    );
}

#[test]
fn show_when_absent_defaults_to_none() {
    let config = Config::from_toml(SAMPLE_TOML).expect("SAMPLE_TOML should parse");
    for field in &config.modules["coffee"].fields {
        assert!(
            field.show_when.is_none(),
            "field '{}' show_when should default to None",
            field.name
        );
    }
}

// --- show_when cross-field reference validation tests ---

/// Helper: build a multi-field module config for show_when reference tests.
fn config_with_show_when_ref(fields_toml: &str) -> String {
    format!(
        r#"
[vault]
base_path = "/tmp/vault"

[modules.test]
mode = "create"
path = "test.md"

{fields_toml}
"#
    )
}

#[test]
fn show_when_valid_backward_reference_passes() {
    // Field B references field A which appears earlier — valid.
    let toml = config_with_show_when_ref(
        r#"
[[modules.test.fields]]
name = "brew_method"
field_type = "static_select"
prompt = "Brew method"
options = ["Espresso", "V60"]

[[modules.test.fields]]
name = "pressure"
field_type = "number"
prompt = "Pressure"
show_when = { field = "brew_method", equals = "Espresso" }
"#,
    );
    let result = Config::from_toml(&toml);
    assert!(
        result.is_ok(),
        "backward reference should be valid: {result:?}"
    );
}

#[test]
fn show_when_valid_forward_reference_passes() {
    // Field A references field B which appears later — forward reference is allowed.
    let toml = config_with_show_when_ref(
        r#"
[[modules.test.fields]]
name = "pressure"
field_type = "number"
prompt = "Pressure"
show_when = { field = "brew_method", equals = "Espresso" }

[[modules.test.fields]]
name = "brew_method"
field_type = "static_select"
prompt = "Brew method"
options = ["Espresso", "V60"]
"#,
    );
    let result = Config::from_toml(&toml);
    assert!(
        result.is_ok(),
        "forward reference should be allowed: {result:?}"
    );
}

#[test]
fn show_when_unknown_field_reference_fails() {
    let toml = config_with_show_when_ref(
        r#"
[[modules.test.fields]]
name = "pressure"
field_type = "number"
prompt = "Pressure"
show_when = { field = "nonexistent", equals = "Espresso" }
"#,
    );
    let result = Config::from_toml(&toml);
    assert!(result.is_err());
    let msg = result.unwrap_err().to_string();
    assert!(
        msg.contains("Field 'pressure' in module 'test' has show_when referencing unknown field 'nonexistent'"),
        "expected unknown field error, got: {msg}"
    );
}

#[test]
fn show_when_self_reference_fails() {
    let toml = config_with_show_when_ref(
        r#"
[[modules.test.fields]]
name = "brew_method"
field_type = "static_select"
prompt = "Brew method"
options = ["Espresso", "V60"]
show_when = { field = "brew_method", equals = "Espresso" }
"#,
    );
    let result = Config::from_toml(&toml);
    assert!(result.is_err());
    let msg = result.unwrap_err().to_string();
    assert!(
        msg.contains("Field 'brew_method' in module 'test' has show_when referencing itself"),
        "expected self-reference error, got: {msg}"
    );
}

#[test]
fn show_when_composite_array_reference_fails() {
    let toml = config_with_show_when_ref(
        r#"
[[modules.test.fields]]
name = "shots"
field_type = "composite_array"
prompt = "Shots"

[[modules.test.fields.sub_fields]]
name = "vol"
field_type = "number"
prompt = "Volume"

[[modules.test.fields]]
name = "notes"
field_type = "text"
prompt = "Notes"
show_when = { field = "shots", equals = "1" }
"#,
    );
    let result = Config::from_toml(&toml);
    assert!(result.is_err());
    let msg = result.unwrap_err().to_string();
    assert!(
        msg.contains("show_when on field 'notes' in module 'test' cannot reference composite_array field 'shots'"),
        "expected composite_array reference error, got: {msg}"
    );
}

#[test]
fn show_when_direct_circular_dependency_fails() {
    // A → B and B → A
    let toml = config_with_show_when_ref(
        r#"
[[modules.test.fields]]
name = "field_a"
field_type = "text"
prompt = "A"
show_when = { field = "field_b", equals = "x" }

[[modules.test.fields]]
name = "field_b"
field_type = "text"
prompt = "B"
show_when = { field = "field_a", equals = "y" }
"#,
    );
    let result = Config::from_toml(&toml);
    assert!(result.is_err());
    let msg = result.unwrap_err().to_string();
    assert!(
        msg.contains("Circular show_when dependency detected in module 'test'"),
        "expected circular dependency error, got: {msg}"
    );
}

#[test]
fn show_when_transitive_circular_dependency_fails() {
    // A → B → C → A
    let toml = config_with_show_when_ref(
        r#"
[[modules.test.fields]]
name = "field_a"
field_type = "text"
prompt = "A"
show_when = { field = "field_b", equals = "x" }

[[modules.test.fields]]
name = "field_b"
field_type = "text"
prompt = "B"
show_when = { field = "field_c", equals = "y" }

[[modules.test.fields]]
name = "field_c"
field_type = "text"
prompt = "C"
show_when = { field = "field_a", equals = "z" }
"#,
    );
    let result = Config::from_toml(&toml);
    assert!(result.is_err());
    let msg = result.unwrap_err().to_string();
    assert!(
        msg.contains("Circular show_when dependency detected in module 'test'"),
        "expected transitive circular dependency error, got: {msg}"
    );
}

// --- config_version tests ---

/// Minimal config helper without any config_version key.
const MINIMAL_TOML_NO_VERSION: &str = r#"
[vault]
base_path = "/tmp/vault"

[modules.test]
mode = "create"
path = "test.md"

[[modules.test.fields]]
name = "title"
field_type = "text"
prompt = "Title"
"#;

#[test]
fn config_without_version_defaults_to_0_1_0() {
    let config = Config::from_toml(MINIMAL_TOML_NO_VERSION)
        .expect("config without config_version should parse successfully");
    assert_eq!(
        config.config_version.as_deref(),
        Some("0.1.0"),
        "missing config_version should resolve to 0.1.0"
    );
}

#[test]
fn config_version_0_1_0_parses_correctly() {
    let toml = format!("config_version = \"0.1.0\"\n{MINIMAL_TOML_NO_VERSION}");
    let config = Config::from_toml(&toml).expect("config_version = 0.1.0 should parse");
    assert_eq!(config.config_version.as_deref(), Some("0.1.0"));
}

#[test]
fn config_version_0_2_0_parses_correctly() {
    let toml = format!("config_version = \"0.2.0\"\n{MINIMAL_TOML_NO_VERSION}");
    let config = Config::from_toml(&toml).expect("config_version = 0.2.0 should parse");
    assert_eq!(config.config_version.as_deref(), Some("0.2.0"));
}

#[test]
fn config_version_unsupported_major_is_rejected() {
    let toml = format!("config_version = \"99.0.0\"\n{MINIMAL_TOML_NO_VERSION}");
    let result = Config::from_toml(&toml);
    assert!(result.is_err());
    let msg = result.unwrap_err().to_string();
    assert!(
        msg.contains("99.0.0") && msg.contains("not supported"),
        "expected unsupported version error, got: {msg}"
    );
}

// --- config_version: the 0.x minor rule ---
//
// The schema track is 0.x on purpose, and semver puts breaking changes on the
// minor segment while major is 0. A guard that compares only majors never fires
// there, which matters because unknown *keys* are silently ignored — an older
// binary reading a newer config drops `post_write_shell` or `goal` without a
// word. These pin the rule against `Config::CURRENT_CONFIG_VERSION` itself, so
// they keep holding when the schema is bumped.

/// Split `CURRENT_CONFIG_VERSION` into (major, minor).
fn current_schema() -> (u32, u32) {
    let mut it = Config::CURRENT_CONFIG_VERSION
        .split('.')
        .map(|s| s.parse::<u32>().unwrap());
    (it.next().unwrap(), it.next().unwrap())
}

#[test]
fn config_version_matching_the_current_schema_is_accepted() {
    let toml = format!(
        "config_version = \"{}\"\n{MINIMAL_TOML_NO_VERSION}",
        Config::CURRENT_CONFIG_VERSION
    );
    Config::from_toml(&toml).expect("the schema this build ships must validate");
}

#[test]
fn config_version_older_minor_is_accepted() {
    let (major, minor) = current_schema();
    if minor == 0 {
        return; // nothing older on this track to test
    }
    let toml = format!(
        "config_version = \"{major}.{}.0\"\n{MINIMAL_TOML_NO_VERSION}",
        minor - 1
    );
    Config::from_toml(&toml).expect("an older config must still load — that is the migration path");
}

#[test]
fn config_version_newer_minor_is_rejected_while_major_is_zero() {
    let (major, minor) = current_schema();
    assert_eq!(major, 0, "this rule only applies while the schema is 0.x");

    let newer = format!("{major}.{}.0", minor + 1);
    let toml = format!("config_version = \"{newer}\"\n{MINIMAL_TOML_NO_VERSION}");
    let result = Config::from_toml(&toml);

    assert!(
        result.is_err(),
        "a 0.x config with a higher minor is newer than this build and must be refused"
    );
    let msg = result.unwrap_err().to_string();
    assert!(
        msg.contains(&newer) && msg.contains("not supported"),
        "the error must name the offending version, got: {msg}"
    );
    assert!(
        msg.contains(Config::CURRENT_CONFIG_VERSION),
        "the error must name the schema this build understands, got: {msg}"
    );
}

#[test]
fn config_version_newer_patch_is_accepted() {
    let (major, minor) = current_schema();
    let toml = format!("config_version = \"{major}.{minor}.99\"\n{MINIMAL_TOML_NO_VERSION}");
    Config::from_toml(&toml)
        .expect("a patch bump carries no schema change and must not be refused");
}

#[test]
fn config_version_higher_major_is_still_rejected() {
    let (major, _) = current_schema();
    let toml = format!(
        "config_version = \"{}.0.0\"\n{MINIMAL_TOML_NO_VERSION}",
        major + 1
    );
    let result = Config::from_toml(&toml);
    assert!(
        result.is_err(),
        "a higher major is newer than this build on any track"
    );
}

#[test]
fn config_version_missing_key_defaults_below_current_and_loads() {
    // No `config_version` resolves to 0.1.0, which must never trip the guard —
    // an unversioned config is old, not new.
    let config =
        Config::from_toml(MINIMAL_TOML_NO_VERSION).expect("an unversioned config must load");
    assert_eq!(config.config_version.as_deref(), Some("0.1.0"));
}

#[test]
fn config_version_constant_is_not_the_crate_version() {
    // These are separate tracks. They were conflated once, at "v1.0.0 :: The
    // Freeze", which left the guard inert for every release after it.
    assert_ne!(
        Config::CURRENT_CONFIG_VERSION,
        env!("CARGO_PKG_VERSION"),
        "the config schema version must not be pinned to the crate version"
    );
}

#[test]
fn shipped_configs_declare_the_current_schema() {
    let default = shipped_default_config();
    for (label, body) in [
        ("default_config.toml", default.as_str()),
        (
            "mads_config.toml",
            include_str!("../resources/mads_config.toml"),
        ),
    ] {
        let config = Config::from_toml(body).unwrap_or_else(|e| panic!("{label} must parse: {e}"));
        assert_eq!(
            config.config_version.as_deref(),
            Some(Config::CURRENT_CONFIG_VERSION),
            "{label} must declare the schema version this build ships"
        );
    }
}

#[test]
fn config_version_empty_string_is_rejected() {
    let toml = format!("config_version = \"\"\n{MINIMAL_TOML_NO_VERSION}");
    let result = Config::from_toml(&toml);
    assert!(result.is_err());
    let msg = result.unwrap_err().to_string();
    assert!(
        msg.contains("config_version") && msg.contains("empty"),
        "expected empty config_version error, got: {msg}"
    );
}

#[test]
fn config_version_leading_zeros_rejected() {
    let toml = format!("config_version = \"00.01.00\"\n{MINIMAL_TOML_NO_VERSION}");
    let result = Config::from_toml(&toml);
    assert!(result.is_err());
    let msg = result.unwrap_err().to_string();
    assert!(
        msg.contains("leading zeros"),
        "expected leading zeros error, got: {msg}"
    );
}

#[test]
fn config_version_two_part_rejected() {
    let toml = format!("config_version = \"1.0\"\n{MINIMAL_TOML_NO_VERSION}");
    let result = Config::from_toml(&toml);
    assert!(result.is_err());
    let msg = result.unwrap_err().to_string();
    assert!(
        msg.contains("1.0") && msg.contains("major.minor.patch"),
        "expected wrong-parts-count error, got: {msg}"
    );
}

#[test]
fn config_version_prefixed_rejected() {
    let toml = format!("config_version = \"v0.1.0\"\n{MINIMAL_TOML_NO_VERSION}");
    let result = Config::from_toml(&toml);
    assert!(result.is_err());
    let msg = result.unwrap_err().to_string();
    assert!(
        msg.contains("v0.1.0") && msg.contains("major.minor.patch"),
        "expected non-numeric segment error, got: {msg}"
    );
}

#[test]
fn show_when_empty_one_of_rejected() {
    let toml = config_with_show_when(r#"show_when = { field = "brew_method", one_of = [] }"#);
    let result = Config::from_toml(&toml);
    assert!(result.is_err());
    let msg = result.unwrap_err().to_string();
    assert!(
        msg.contains("must not be empty"),
        "expected empty one_of error, got: {msg}"
    );
}

#[test]
fn show_when_empty_equals_rejected() {
    let toml = config_with_show_when(r#"show_when = { field = "brew_method", equals = "" }"#);
    let result = Config::from_toml(&toml);
    assert!(result.is_err());
    let msg = result.unwrap_err().to_string();
    assert!(
        msg.contains("must not be empty"),
        "expected empty equals error, got: {msg}"
    );
}

#[test]
fn show_when_two_disjoint_cycles_both_reported() {
    // A↔B and C↔D in the same module — both cycles must appear in the error.
    let toml = config_with_show_when_ref(
        r#"
[[modules.test.fields]]
name = "field_a"
field_type = "text"
prompt = "A"
show_when = { field = "field_b", equals = "x" }

[[modules.test.fields]]
name = "field_b"
field_type = "text"
prompt = "B"
show_when = { field = "field_a", equals = "y" }

[[modules.test.fields]]
name = "field_c"
field_type = "text"
prompt = "C"
show_when = { field = "field_d", equals = "x" }

[[modules.test.fields]]
name = "field_d"
field_type = "text"
prompt = "D"
show_when = { field = "field_c", equals = "y" }
"#,
    );
    let result = Config::from_toml(&toml);
    assert!(result.is_err());
    let msg = result.unwrap_err().to_string();
    // Both cycles must be reported — count occurrences of the cycle error message
    let cycle_count = msg
        .matches("Circular show_when dependency detected in module 'test'")
        .count();
    assert_eq!(
        cycle_count, 2,
        "expected both A↔B and C↔D cycles to be reported, got: {msg}"
    );
}

// --- preset_exclude tests ---

#[test]
fn preset_exclude_true_parses_correctly() {
    let toml = r#"
[vault]
base_path = "/tmp/vault"

[modules.coffee]
mode = "create"
path = "Coffee/log.md"

[[modules.coffee.fields]]
name = "notes"
field_type = "textarea"
prompt = "Tasting notes"
preset_exclude = true
"#;

    let config = Config::from_toml(toml).expect("preset_exclude = true should parse");
    let field = &config.modules["coffee"].fields[0];
    assert_eq!(
        field.preset_exclude,
        Some(true),
        "preset_exclude should be Some(true)"
    );
}

#[test]
fn preset_exclude_absent_defaults_to_none() {
    // Backward compat: existing configs without preset_exclude must parse identically.
    let config = Config::from_toml(SAMPLE_TOML).expect("SAMPLE_TOML should parse");
    for field in &config.modules["coffee"].fields {
        assert_eq!(
            field.preset_exclude, None,
            "preset_exclude should default to None for field '{}'",
            field.name
        );
    }
}

// --- secrets.toml tests ---

/// Minimal config TOML without an api_key (used for secrets isolation tests).
const MINIMAL_TOML_NO_KEY: &str = r####"
[vault]
base_path = "/tmp/vault"

[modules.test]
mode = "create"
path = "test.md"

[[modules.test.fields]]
name = "note"
field_type = "text"
prompt = "Note"
"####;

/// Serialize all secrets tests that mutate POUR_CONFIG/POUR_API_KEY.
/// Without this, parallel test threads race on the env vars.
static SECRETS_ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn secrets_path_is_sibling_of_config() {
    use tempfile::tempdir;
    let _lock = SECRETS_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());

    let dir = tempdir().unwrap();
    let config_path = dir.path().join("config.toml");
    let expected_secrets = dir.path().join("secrets.toml");

    std::fs::write(&config_path, MINIMAL_TOML_NO_KEY).unwrap();

    // Point POUR_CONFIG at our temp config so secrets_path() resolves relative to it.
    // SAFETY: serialized by SECRETS_ENV_LOCK mutex.
    unsafe { std::env::set_var("POUR_CONFIG", &config_path) };
    let secrets = Config::secrets_path();
    unsafe { std::env::remove_var("POUR_CONFIG") };

    assert_eq!(secrets, expected_secrets);
}

#[test]
fn read_secret_api_key_returns_none_when_file_absent() {
    use tempfile::tempdir;
    let _lock = SECRETS_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());

    let dir = tempdir().unwrap();
    let config_path = dir.path().join("config.toml");
    std::fs::write(&config_path, MINIMAL_TOML_NO_KEY).unwrap();

    // SAFETY: serialized by SECRETS_ENV_LOCK mutex.
    unsafe { std::env::set_var("POUR_CONFIG", &config_path) };
    let result = Config::read_secret_api_key();
    unsafe { std::env::remove_var("POUR_CONFIG") };

    assert!(result.is_none());
}

#[test]
fn write_and_read_secret_api_key_round_trips() {
    use tempfile::tempdir;
    let _lock = SECRETS_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());

    let dir = tempdir().unwrap();
    let config_path = dir.path().join("config.toml");
    std::fs::write(&config_path, MINIMAL_TOML_NO_KEY).unwrap();

    // SAFETY: serialized by SECRETS_ENV_LOCK mutex.
    unsafe { std::env::set_var("POUR_CONFIG", &config_path) };

    Config::write_secret_api_key(Some("my-secret-key")).expect("write should succeed");
    let read_back = Config::read_secret_api_key();

    unsafe { std::env::remove_var("POUR_CONFIG") };

    assert_eq!(read_back.as_deref(), Some("my-secret-key"));
}

#[test]
fn write_secret_api_key_none_removes_key() {
    use tempfile::tempdir;
    let _lock = SECRETS_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());

    let dir = tempdir().unwrap();
    let config_path = dir.path().join("config.toml");
    std::fs::write(&config_path, MINIMAL_TOML_NO_KEY).unwrap();

    // SAFETY: serialized by SECRETS_ENV_LOCK mutex.
    unsafe { std::env::set_var("POUR_CONFIG", &config_path) };

    Config::write_secret_api_key(Some("temp-key")).expect("write should succeed");
    Config::write_secret_api_key(None).expect("remove should succeed");
    let result = Config::read_secret_api_key();

    unsafe { std::env::remove_var("POUR_CONFIG") };

    assert!(result.is_none(), "key should be absent after removal");
}

#[test]
fn secrets_toml_overrides_config_toml_api_key() {
    use tempfile::tempdir;
    let _lock = SECRETS_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());

    let dir = tempdir().unwrap();
    let config_path = dir.path().join("config.toml");
    // config.toml has one key value...
    std::fs::write(&config_path, SAMPLE_TOML).unwrap();

    // SAFETY: serialized by SECRETS_ENV_LOCK mutex.
    unsafe { std::env::set_var("POUR_CONFIG", &config_path) };

    // ...secrets.toml has a different value.
    Config::write_secret_api_key(Some("secrets-wins")).expect("write should succeed");
    // Use load() so the secrets.toml overlay is applied.
    let config = Config::load().expect("should load");

    unsafe { std::env::remove_var("POUR_CONFIG") };

    assert_eq!(
        config.vault.api_key.as_deref(),
        Some("secrets-wins"),
        "secrets.toml should override config.toml api_key"
    );
}

#[test]
fn env_var_overrides_secrets_toml() {
    use tempfile::tempdir;
    let _lock = SECRETS_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());

    let dir = tempdir().unwrap();
    let config_path = dir.path().join("config.toml");
    std::fs::write(&config_path, MINIMAL_TOML_NO_KEY).unwrap();

    // SAFETY: serialized by SECRETS_ENV_LOCK mutex.
    unsafe {
        std::env::set_var("POUR_CONFIG", &config_path);
    }
    Config::write_secret_api_key(Some("from-secrets")).expect("write should succeed");
    unsafe {
        std::env::set_var("POUR_API_KEY", "from-env");
    }

    // Use load() so both secrets.toml and env-var overlays are applied.
    let config = Config::load();

    // Always clean up both vars before asserting, so a panic cannot leak state.
    unsafe {
        std::env::remove_var("POUR_API_KEY");
        std::env::remove_var("POUR_CONFIG");
    }

    let config = config.expect("should load");
    assert_eq!(
        config.vault.api_key.as_deref(),
        Some("from-env"),
        "POUR_API_KEY env var should win over secrets.toml"
    );
}

#[test]
fn update_vault_on_disk_writes_api_key_to_secrets() {
    use pour::config::VaultUpdates;
    use tempfile::tempdir;
    let _lock = SECRETS_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());

    let dir = tempdir().unwrap();
    let config_path = dir.path().join("config.toml");
    std::fs::write(&config_path, MINIMAL_TOML_NO_KEY).unwrap();

    // SAFETY: serialized by SECRETS_ENV_LOCK mutex.
    unsafe { std::env::set_var("POUR_CONFIG", &config_path) };

    let updates = VaultUpdates {
        base_path: None,
        api_port: None,
        api_key: Some(Some("written-via-update".to_string())),
        date_format: None,
    };
    Config::update_vault_on_disk(&updates).expect("update should succeed");

    let secret = Config::read_secret_api_key();

    // api_key must NOT appear in config.toml after the update.
    let config_content = std::fs::read_to_string(&config_path).unwrap();
    let doc = config_content.parse::<toml_edit::DocumentMut>().unwrap();
    let key_in_config = doc
        .get("vault")
        .and_then(|v| v.get("api_key"))
        .and_then(|v| v.as_str());

    unsafe { std::env::remove_var("POUR_CONFIG") };

    assert_eq!(secret.as_deref(), Some("written-via-update"));
    assert!(
        key_in_config.is_none(),
        "api_key must not be written to config.toml"
    );
}

#[test]
fn migrate_api_key_moves_key_from_config_to_secrets() {
    use tempfile::tempdir;
    let _lock = SECRETS_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());

    let dir = tempdir().unwrap();
    let config_path = dir.path().join("config.toml");
    // Start with api_key in config.toml only (pre-migration state).
    std::fs::write(&config_path, SAMPLE_TOML).unwrap();

    // SAFETY: serialized by SECRETS_ENV_LOCK mutex.
    unsafe { std::env::set_var("POUR_CONFIG", &config_path) };

    // Ensure secrets.toml doesn't exist yet.
    let secrets_path = Config::secrets_path();
    let _ = std::fs::remove_file(&secrets_path);

    let _ = Config::load().expect("load should succeed");

    let secret = Config::read_secret_api_key();
    let config_content = std::fs::read_to_string(&config_path).unwrap();
    let doc = config_content.parse::<toml_edit::DocumentMut>().unwrap();
    let key_in_config = doc
        .get("vault")
        .and_then(|v| v.get("api_key"))
        .and_then(|v| v.as_str());

    unsafe { std::env::remove_var("POUR_CONFIG") };

    assert_eq!(
        secret.as_deref(),
        Some("secret-token"),
        "api_key should be migrated to secrets.toml"
    );
    assert!(
        key_in_config.is_none(),
        "api_key should be removed from config.toml after migration"
    );
}

// --- Per-OS base_path override ([vault.platform]) ---

/// Build a minimal config with the given `[vault]` body.
fn config_with_vault(vault_body: &str) -> String {
    format!(
        r#"
[vault]
{vault_body}

[modules.test]
mode = "create"
path = "test.md"

[[modules.test.fields]]
name = "title"
field_type = "text"
prompt = "Title"
"#
    )
}

#[test]
fn effective_base_path_falls_back_without_platform_table() {
    let config = Config::from_toml(&config_with_vault("base_path = \"/default/vault\""))
        .expect("should parse");
    assert_eq!(config.vault.effective_base_path(), "/default/vault");
}

#[test]
fn effective_base_path_prefers_current_os_override() {
    // Key off the OS the test is actually running on so the assertion holds on
    // every platform CI exercises.
    let body = format!(
        "base_path = \"/default/vault\"\n\n[vault.platform]\n{} = \"/override/vault\"",
        std::env::consts::OS
    );
    let config = Config::from_toml(&config_with_vault(&body)).expect("should parse");
    assert_eq!(config.vault.effective_base_path(), "/override/vault");
    // The raw field is untouched — the editor still round-trips the default.
    assert_eq!(config.vault.base_path, "/default/vault");
}

#[test]
fn effective_base_path_ignores_non_matching_os_override() {
    // A platform table that lists only a *different* OS must not shadow base_path.
    let other_os = if std::env::consts::OS == "linux" {
        "windows"
    } else {
        "linux"
    };
    let body = format!(
        "base_path = \"/default/vault\"\n\n[vault.platform]\n{other_os} = \"/override/vault\""
    );
    let config = Config::from_toml(&config_with_vault(&body)).expect("should parse");
    assert_eq!(config.vault.effective_base_path(), "/default/vault");
}

// --- The vault root must be absolute (#87) ---

/// The running OS's `[vault.platform]` key and one for another OS. Both are
/// checked at load, so a shared config fails the same way on every machine.
fn platform_keys() -> [&'static str; 2] {
    let other = if std::env::consts::OS == "linux" {
        "windows"
    } else {
        "linux"
    };
    [std::env::consts::OS, other]
}

/// The validation errors `from_toml` gives for `[vault]` body `vault_body`.
fn vault_errors(vault_body: &str) -> Vec<String> {
    match Config::from_toml(&config_with_vault(vault_body)) {
        Err(ConfigError::ValidationError(errors)) => errors,
        other => panic!("{vault_body:?}: expected a validation error, got {other:?}"),
    }
}

/// What each refused root is told, after the `label: ` prefix.
///
/// The padded forms pass once trimmed, but the writer gets them raw, and
/// `" /vault"` is relative there. A padded form that also fails trimmed is told
/// that reason instead, so `" ~/Vault"` keeps the `~` hint.
const REFUSED_ROOTS: [(&str, &str); 9] = [
    ("~/Vault", "must be an absolute path — '~' is not expanded"),
    ("~", "must be an absolute path — '~' is not expanded"),
    ("", "must not be empty"),
    ("vault", "must be an absolute path"),
    ("./vault", "must be an absolute path"),
    (" /vault", WHITESPACE),
    ("\t/vault", WHITESPACE),
    ("/vault ", WHITESPACE),
    (" ~/Vault", "must be an absolute path — '~' is not expanded"),
];

const WHITESPACE: &str = "path must not have leading or trailing whitespace";

#[test]
fn a_relative_vault_base_path_fails_to_load() {
    for (root, reason) in REFUSED_ROOTS {
        let errors = vault_errors(&format!("base_path = {root:?}"));
        assert_eq!(errors, [format!("[vault] base_path: {reason}")], "{root:?}");
    }
}

#[test]
fn a_relative_vault_platform_value_fails_to_load_for_any_os_key() {
    for os in platform_keys() {
        for (root, reason) in REFUSED_ROOTS {
            let body = format!("base_path = \"/vault\"\n\n[vault.platform]\n{os} = {root:?}");
            let errors = vault_errors(&body);
            assert_eq!(
                errors,
                [format!("[vault] platform.{os}: {reason}")],
                "{os} = {root:?}"
            );
        }
    }
}

#[test]
fn absolute_vault_roots_load_on_every_os() {
    // One config.toml describes every machine, so a Windows root must load on
    // Linux and a Unix root on Windows, as `base_path` or as a platform value.
    let roots = [
        r"C:\Users\mads\Vault",
        "C:/Users/mads/Vault",
        r"\\server\share\Vault",
        "/home/mads/Vault",
    ];
    for root in roots {
        let body = format!("base_path = {root:?}");
        if let Err(e) = Config::from_toml(&config_with_vault(&body)) {
            panic!("base_path {root} should load: {e}");
        }
        for os in platform_keys() {
            let body = format!("base_path = \"/vault\"\n\n[vault.platform]\n{os} = {root:?}");
            if let Err(e) = Config::from_toml(&config_with_vault(&body)) {
                panic!("platform.{os} {root} should load: {e}");
            }
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Per-module root override, static frontmatter, and post_write_shell
// ─────────────────────────────────────────────────────────────────────────────

/// A create-mode module `t` whose body is `module_body`, with one text field.
fn config_with_module(module_body: &str) -> String {
    format!(
        r#"
[vault]
base_path = "/default/vault"

[modules.t]
mode = "create"
path = "inbox/note.md"
{module_body}

[[modules.t.fields]]
name = "title"
field_type = "text"
prompt = "Title"
"#
    )
}

// ── root resolution ──────────────────────────────────────────────────────────

#[test]
fn root_override_is_none_when_module_does_not_override() {
    // Absent means today's behavior exactly: use the vault.
    let config = Config::from_toml(&config_with_module("")).expect("should parse");
    assert_eq!(config.modules["t"].root_override(), None);
}

#[test]
fn root_override_returns_module_base_path() {
    let config = Config::from_toml(&config_with_module(r#"base_path = "/srv/inbox""#))
        .expect("should parse");
    assert_eq!(config.modules["t"].root_override(), Some("/srv/inbox"));
}

#[test]
fn module_platform_override_wins_over_module_base_path() {
    let body = format!(
        "base_path = \"/srv/inbox\"\n\n[modules.t.platform]\n{} = \"/srv/override\"",
        std::env::consts::OS
    );
    let config = Config::from_toml(&config_with_module(&body)).expect("should parse");
    assert_eq!(config.modules["t"].root_override(), Some("/srv/override"));
}

#[test]
fn module_platform_for_another_os_falls_back_to_module_base_path() {
    let other_os = if std::env::consts::OS == "linux" {
        "windows"
    } else {
        "linux"
    };
    let body = format!(
        "base_path = \"/srv/inbox\"\n\n[modules.t.platform]\n{other_os} = \"C:\\\\override\""
    );
    let config = Config::from_toml(&config_with_module(&body)).expect("should parse");
    assert_eq!(config.modules["t"].root_override(), Some("/srv/inbox"));
}

#[test]
fn module_platform_for_another_os_alone_falls_back_to_the_vault() {
    // No module base_path at all → the chain continues on to vault.*
    let other_os = if std::env::consts::OS == "linux" {
        "windows"
    } else {
        "linux"
    };
    let body = format!("[modules.t.platform]\n{other_os} = \"C:\\\\override\"");
    let config = Config::from_toml(&config_with_module(&body)).expect("should parse");
    assert_eq!(config.modules["t"].root_override(), None);
}

#[test]
fn module_base_path_with_tilde_fails_validation() {
    // Pour expands `~` nowhere; accepting it here would create a literal `~` dir.
    let msg = Config::from_toml(&config_with_module(r#"base_path = "~/.dotfiles""#))
        .unwrap_err()
        .to_string();
    assert!(
        msg.contains("base_path") && msg.contains("'~' is not expanded"),
        "expected tilde rejection, got: {msg}"
    );
}

#[test]
fn relative_module_base_path_fails_validation() {
    let msg = Config::from_toml(&config_with_module(r#"base_path = "some/dir""#))
        .unwrap_err()
        .to_string();
    assert!(
        msg.contains("must be an absolute path"),
        "expected absolute-path error, got: {msg}"
    );
}

#[test]
fn windows_style_module_base_path_is_absolute_on_every_os() {
    // One config.toml describes every machine, so a Windows root must validate
    // when the config is loaded on Linux (and vice versa).
    for root in [r"C:\Users\mads\.dotfiles", r"\\server\share", "/home/mads"] {
        let body = format!("base_path = {root:?}");
        assert!(
            Config::from_toml(&config_with_module(&body)).is_ok(),
            "{root} should validate as absolute"
        );
    }
}

#[test]
fn module_platform_values_are_validated_too() {
    let body = format!(
        "[modules.t.platform]\n{} = \"~/.dotfiles\"",
        std::env::consts::OS
    );
    let msg = Config::from_toml(&config_with_module(&body))
        .unwrap_err()
        .to_string();
    assert!(
        msg.contains("platform.") && msg.contains("'~' is not expanded"),
        "expected platform tilde rejection, got: {msg}"
    );
}

/// The validation errors `from_toml` gives for module `t` with body `module_body`.
fn module_errors(module_body: &str) -> Vec<String> {
    match Config::from_toml(&config_with_module(module_body)) {
        Err(ConfigError::ValidationError(errors)) => errors,
        other => panic!("{module_body:?}: expected a validation error, got {other:?}"),
    }
}

#[test]
fn a_refused_module_base_path_fails_to_load() {
    for (root, reason) in REFUSED_ROOTS {
        let errors = module_errors(&format!("base_path = {root:?}"));
        assert_eq!(
            errors,
            [format!("module 't', base_path: {reason}")],
            "{root:?}"
        );
    }
}

#[test]
fn a_refused_module_platform_value_fails_to_load_for_any_os_key() {
    for os in platform_keys() {
        for (root, reason) in REFUSED_ROOTS {
            let errors = module_errors(&format!("[modules.t.platform]\n{os} = {root:?}"));
            assert_eq!(
                errors,
                [format!("module 't', platform.{os}: {reason}")],
                "{os} = {root:?}"
            );
        }
    }
}

#[test]
fn module_path_stays_root_relative_even_with_a_base_path_override() {
    // The override moves the root; it does not relax the guard on `path`.
    let toml = r#"
[vault]
base_path = "/default/vault"

[modules.t]
mode = "create"
base_path = "/srv/inbox"
path = "/etc/passwd"

[[modules.t.fields]]
name = "title"
field_type = "text"
prompt = "Title"
"#;
    let msg = Config::from_toml(toml).unwrap_err().to_string();
    assert!(
        msg.contains("path must be vault-relative"),
        "expected relative-path error, got: {msg}"
    );
}

#[test]
fn module_path_traversal_is_rejected_even_with_a_base_path_override() {
    let toml = r#"
[vault]
base_path = "/default/vault"

[modules.t]
mode = "create"
base_path = "/srv/inbox"
path = "../../etc/passwd"

[[modules.t.fields]]
name = "title"
field_type = "text"
prompt = "Title"
"#;
    let msg = Config::from_toml(toml).unwrap_err().to_string();
    assert!(
        msg.contains("must not contain '..'"),
        "expected traversal error, got: {msg}"
    );
}

// ── static frontmatter ───────────────────────────────────────────────────────

#[test]
fn module_frontmatter_parses_scalars_and_arrays() {
    let config = Config::from_toml(&config_with_module(
        "[modules.t.frontmatter]\ntags = [\"lyra\", \"toss\"]\nauthor = \"mads\"",
    ))
    .expect("should parse");

    let fm = config.modules["t"].frontmatter.as_ref().expect("present");
    assert_eq!(fm["author"].as_str(), Some("mads"));
    assert_eq!(fm["tags"].as_array().map(Vec::len), Some(2));
}

#[test]
fn module_frontmatter_date_key_fails_validation() {
    let msg = Config::from_toml(&config_with_module(
        "[modules.t.frontmatter]\ndate = \"2026-01-01\"",
    ))
    .unwrap_err()
    .to_string();
    assert!(
        msg.contains("auto-injected") && msg.contains("frontmatter_date_format"),
        "expected date guidance, got: {msg}"
    );
}

#[test]
fn module_frontmatter_nested_table_fails_validation() {
    let msg = Config::from_toml(&config_with_module(
        "[modules.t.frontmatter]\nnested = { a = 1 }",
    ))
    .unwrap_err()
    .to_string();
    assert!(
        msg.contains("must be a string, number, boolean, or an array"),
        "expected scalar-only error, got: {msg}"
    );
}

#[test]
fn module_frontmatter_on_append_module_fails_validation() {
    // Append mode has no frontmatter block, so silently ignoring it would trap.
    let toml = r####"
[vault]
base_path = "/default/vault"

[modules.t]
mode = "append"
path = "log.md"
append_under_header = "## Log"

[modules.t.frontmatter]
author = "mads"

[[modules.t.fields]]
name = "title"
field_type = "text"
prompt = "Title"
"####;
    let msg = Config::from_toml(toml).unwrap_err().to_string();
    assert!(
        msg.contains("'frontmatter' is only valid on create mode"),
        "expected create-only error, got: {msg}"
    );
}

#[test]
fn frontmatter_date_format_parses() {
    let config = Config::from_toml(&config_with_module(
        r#"frontmatter_date_format = "%Y-%m-%dT%H:%M""#,
    ))
    .expect("should parse");
    assert_eq!(
        config.modules["t"].frontmatter_date_format.as_deref(),
        Some("%Y-%m-%dT%H:%M")
    );
}

// ── post_write_shell ─────────────────────────────────────────────────────────

#[test]
fn post_write_shell_accepts_every_safe_token() {
    let config = Config::from_toml(&config_with_module(
        r#"post_write_shell = "echo {{base_path}} {{rel_path}} {{abs_path}} {{slug}} {{slug_or_time}}""#,
    ))
    .expect("all allowed tokens should validate");
    assert!(config.modules["t"].post_write_shell.is_some());
}

#[test]
fn post_write_shell_rejects_field_tokens() {
    // THE security test. `{{title}}` carries raw user text; interpolating it
    // into a shell string is command injection. Rejected at load, never
    // stripped — a silent strip would read as "user text is supported here".
    let msg = Config::from_toml(&config_with_module(
        r#"post_write_shell = "git commit -m '{{title}}'""#,
    ))
    .unwrap_err()
    .to_string();
    assert!(
        msg.contains("unknown token '{{title}}'"),
        "expected token rejection, got: {msg}"
    );
}

#[test]
fn post_write_shell_rejects_arbitrary_unknown_tokens() {
    let msg = Config::from_toml(&config_with_module(
        r#"post_write_shell = "echo {{field_name}} {{body}}""#,
    ))
    .unwrap_err()
    .to_string();
    assert!(msg.contains("unknown token '{{field_name}}'"), "got: {msg}");
    assert!(msg.contains("unknown token '{{body}}'"), "got: {msg}");
}

#[test]
fn post_write_shell_rejects_padded_token_spelling() {
    // `{{ slug }}` is NOT substituted by hooks::render, so it would survive
    // into the executed command as literal text. Reject rather than tolerate.
    let msg = Config::from_toml(&config_with_module(
        r#"post_write_shell = "echo {{ slug }}""#,
    ))
    .unwrap_err()
    .to_string();
    assert!(msg.contains("unknown token"), "got: {msg}");
}

#[test]
fn post_write_shell_with_no_tokens_is_fine() {
    assert!(Config::from_toml(&config_with_module(r#"post_write_shell = "git push""#)).is_ok());
}

#[test]
fn empty_post_write_shell_fails_validation() {
    let msg = Config::from_toml(&config_with_module(r#"post_write_shell = "   ""#))
        .unwrap_err()
        .to_string();
    assert!(msg.contains("must not be empty"), "got: {msg}");
}

#[test]
fn post_write_shell_on_serve_defaults_to_false() {
    let config =
        Config::from_toml(&config_with_module(r#"post_write_shell = "git push""#)).expect("parses");
    assert!(
        !config.modules["t"].hook_fires_on_serve(),
        "a LAN capture must not fire a hook unless the module opts in"
    );
}

#[test]
fn post_write_shell_on_serve_opts_in_explicitly() {
    let config = Config::from_toml(&config_with_module(
        "post_write_shell = \"git push\"\npost_write_shell_on_serve = true",
    ))
    .expect("parses");
    assert!(config.modules["t"].hook_fires_on_serve());
}

#[test]
fn post_write_shell_on_serve_without_a_hook_fails_validation() {
    let msg = Config::from_toml(&config_with_module("post_write_shell_on_serve = true"))
        .unwrap_err()
        .to_string();
    assert!(msg.contains("requires 'post_write_shell'"), "got: {msg}");
}

// ── shipped resource configs ─────────────────────────────────────────────────
//
// `resources/mads_config.toml` is a seed, not a mirror — nothing else in the
// build parses it, so without these its `[modules.lyra]` preset could ship
// broken and no test would notice.

/// `resources/default_config.toml` with an absolute vault path where `pour
/// init` writes the one it finds or is given. The placeholder itself is not a
/// path, so the raw template fails the vault-root check (#87).
fn shipped_default_config() -> String {
    let raw = include_str!("../resources/default_config.toml");
    assert!(raw.contains("base_path = \"VAULT_PATH_PLACEHOLDER\""));
    raw.replace("VAULT_PATH_PLACEHOLDER", "/vault")
}

#[test]
fn shipped_default_config_is_valid() {
    Config::from_toml(&shipped_default_config())
        .expect("resources/default_config.toml must validate");
}

#[test]
fn shipped_mads_config_is_valid() {
    let _lock = SECRETS_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let config = Config::from_toml(include_str!("../resources/mads_config.toml"))
        .expect("resources/mads_config.toml must validate");

    // The lyra preset is the deliverable of this cycle: a root override, static
    // frontmatter, a datetime stamp, and a delivery hook.
    let lyra = &config.modules["lyra"];
    assert_eq!(lyra.root_override(), Some("/home/mads/.dotfiles"));
    assert_eq!(
        lyra.frontmatter_date_format.as_deref(),
        Some("%Y-%m-%dT%H:%M")
    );
    assert!(
        lyra.path.contains("%S"),
        "untitled tosses collide without seconds"
    );
    assert!(lyra.path.contains("{{slug}}"));
    assert!(lyra.post_write_shell.is_some());
    assert!(
        !lyra.hook_fires_on_serve(),
        "the shipped preset must not fire git from a LAN capture"
    );

    let fm = lyra.frontmatter.as_ref().expect("static frontmatter");
    assert_eq!(fm["tags"].as_array().map(Vec::len), Some(2));
    assert_eq!(fm["author"].as_str(), Some("mads"));
}

// ─── `update` mode, `toggle`, `counter` (habit capture v1) ───────────────────

/// Build a one-module config, substituting the module block wholesale.
fn habit_config(module_block: &str) -> Result<Config, pour::config::ConfigError> {
    Config::from_toml(&format!(
        "[vault]\nbase_path = \"/tmp/vault\"\n\n{module_block}"
    ))
}

const HABIT_MODULE: &str = r####"
[modules.habit]
mode = "update"
path = "daily/%Y%m%d.md"

[[modules.habit.fields]]
name = "cannabis"
field_type = "toggle"
prompt = "Partaken?"

[[modules.habit.fields]]
name = "water"
field_type = "counter"
prompt = "Water"
unit = "oz"
goal = 96
"####;

#[test]
fn update_mode_with_toggle_and_counter_parses() {
    let config = habit_config(HABIT_MODULE).expect("the habit shape must validate");
    let habit = &config.modules["habit"];

    assert_eq!(habit.mode, WriteMode::Update);
    assert_eq!(habit.fields[0].field_type, FieldType::Toggle);
    assert_eq!(habit.fields[1].field_type, FieldType::Counter);
    assert_eq!(habit.fields[1].unit.as_deref(), Some("oz"));
    // A TOML integer must land in the f64 `goal`, not fail to deserialise.
    assert_eq!(habit.fields[1].goal, Some(96.0));
}

#[test]
fn toggle_and_counter_default_to_frontmatter() {
    let config = habit_config(HABIT_MODULE).unwrap();
    for field in &config.modules["habit"].fields {
        assert_eq!(
            field.effective_target(),
            FieldTarget::Frontmatter,
            "{} must default to frontmatter",
            field.name
        );
    }
}

#[test]
fn toggle_and_counter_are_valid_in_any_write_mode() {
    // General primitives, not habit-only: a create module may declare them too.
    let config = habit_config(
        r####"
[modules.log]
mode = "create"
path = "Log/%Y%m%d.md"

[[modules.log.fields]]
name = "done"
field_type = "toggle"
prompt = "Done?"

[[modules.log.fields]]
name = "reps"
field_type = "counter"
prompt = "Reps"
unit = "x"
"####,
    );
    assert!(config.is_ok(), "got {:?}", config.err());
}

#[test]
fn unit_and_goal_are_rejected_off_counter_fields() {
    for extra in ["unit = \"oz\"", "goal = 96"] {
        let result = habit_config(&format!(
            r####"
[modules.habit]
mode = "update"
path = "daily/%Y%m%d.md"

[[modules.habit.fields]]
name = "cannabis"
field_type = "toggle"
prompt = "Partaken?"
{extra}
"####
        ));
        assert!(
            matches!(result, Err(ConfigError::ValidationError(_))),
            "'{extra}' on a toggle must be rejected, got {result:?}"
        );
    }
}

#[test]
fn list_is_rejected_on_toggle_and_counter() {
    for (name, field_type) in [("cannabis", "toggle"), ("water", "counter")] {
        let result = habit_config(&format!(
            r####"
[modules.log]
mode = "create"
path = "Log/%Y%m%d.md"

[[modules.log.fields]]
name = "{name}"
field_type = "{field_type}"
prompt = "P"
list = true
"####
        ));
        assert!(
            matches!(result, Err(ConfigError::ValidationError(_))),
            "list on a {field_type} must be rejected, got {result:?}"
        );
    }
}

#[test]
fn append_only_and_create_only_keys_are_rejected_on_update_modules() {
    for extra in [
        "append_under_header = \"## Log\"",
        "append_template = \"{{title}}\"",
        "append_shallow = true",
        "daily_link = true",
        "frontmatter_date_format = \"%Y-%m-%d\"",
    ] {
        let result = habit_config(&format!(
            r####"
[modules.habit]
mode = "update"
path = "daily/%Y%m%d.md"
{extra}

[[modules.habit.fields]]
name = "cannabis"
field_type = "toggle"
prompt = "Partaken?"
"####
        ));
        assert!(
            matches!(result, Err(ConfigError::ValidationError(_))),
            "'{extra}' on an update module must be rejected, got {result:?}"
        );
    }
}

#[test]
fn static_frontmatter_is_rejected_on_update_modules() {
    let result = habit_config(
        r####"
[modules.habit]
mode = "update"
path = "daily/%Y%m%d.md"

[[modules.habit.fields]]
name = "cannabis"
field_type = "toggle"
prompt = "Partaken?"

[modules.habit.frontmatter]
author = "mads"
"####,
    );
    assert!(
        matches!(result, Err(ConfigError::ValidationError(_))),
        "got {result:?}"
    );
}

#[test]
fn update_modules_reject_fields_that_would_capture_into_the_void() {
    // Body-targeted, textarea (body by default), composite_array, and list all
    // have no single frontmatter line to patch.
    for field_block in [
        "name = \"n\"\nfield_type = \"text\"\nprompt = \"P\"\ntarget = \"body\"",
        "name = \"n\"\nfield_type = \"textarea\"\nprompt = \"P\"",
        "name = \"n\"\nfield_type = \"composite_array\"\nprompt = \"P\"\nsub_fields = [{ name = \"a\", field_type = \"text\", prompt = \"A\" }]",
        "name = \"n\"\nfield_type = \"text\"\nprompt = \"P\"\nlist = true",
    ] {
        let result = habit_config(&format!(
            "[modules.habit]\nmode = \"update\"\npath = \"daily/%Y%m%d.md\"\n\n[[modules.habit.fields]]\n{field_block}\n"
        ));
        assert!(
            matches!(result, Err(ConfigError::ValidationError(_))),
            "field must be rejected on an update module:\n{field_block}\ngot {result:?}"
        );
    }
}

#[test]
fn update_modules_are_checked_for_an_existing_note_like_append() {
    let dir = tempfile::tempdir().unwrap();
    let config = habit_config(
        r####"
[modules.habit]
mode = "update"
path = "daily/today.md"

[[modules.habit.fields]]
name = "cannabis"
field_type = "toggle"
prompt = "Partaken?"
"####,
    )
    .unwrap();

    let warnings = config.check_paths(dir.path());
    assert!(
        warnings.iter().any(|w| w.contains("file not found")),
        "update mode must warn on a missing target note, got {warnings:?}"
    );
}

#[test]
fn shipped_mads_config_has_the_habit_preset() {
    let _lock = SECRETS_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let config = Config::from_toml(include_str!("../resources/mads_config.toml"))
        .expect("resources/mads_config.toml must validate");

    let habit = &config.modules["habit"];
    assert_eq!(habit.mode, WriteMode::Update);
    assert!(
        habit.path.contains("%Y%m%d"),
        "the habit module targets the daily note"
    );
    assert!(
        !habit.is_mobile_visible(),
        "the PWA has no toggle/counter widget yet"
    );

    let water = habit
        .fields
        .iter()
        .find(|f| f.name == "water")
        .expect("water field");
    assert_eq!(water.field_type, FieldType::Counter);
    assert_eq!(water.unit.as_deref(), Some("oz"));
    assert_eq!(water.goal, Some(96.0));

    let cannabis = habit
        .fields
        .iter()
        .find(|f| f.name == "cannabis")
        .expect("cannabis field");
    assert_eq!(cannabis.field_type, FieldType::Toggle);
}

// ── [sound] ──────────────────────────────────────────────────────────────────

/// A minimal valid config with `extra` spliced in ahead of `[vault]`, where a
/// new top-level table can sit without capturing anything after it.
fn config_with_sound(extra: &str) -> String {
    format!(
        r####"{extra}
[vault]
base_path = "/tmp/vault"

[modules.quick]
mode = "create"
path = "quick.md"

[[modules.quick.fields]]
name = "note"
field_type = "text"
prompt = "Note"
"####
    )
}

#[test]
fn sound_is_off_when_the_table_is_absent() {
    let config = Config::from_toml(&config_with_sound("")).expect("should parse");
    assert!(!config.sound.on_save);
}

#[test]
fn sound_is_off_when_the_table_is_empty() {
    let config = Config::from_toml(&config_with_sound("[sound]")).expect("should parse");
    assert!(!config.sound.on_save);
}

#[test]
fn sound_on_save_true_parses() {
    let config =
        Config::from_toml(&config_with_sound("[sound]\non_save = true")).expect("should parse");
    assert!(config.sound.on_save);
}

#[test]
fn sound_on_save_rejects_a_non_boolean() {
    let result = Config::from_toml(&config_with_sound("[sound]\non_save = \"yes\""));
    assert!(result.is_err(), "a string is not a boolean: {result:?}");
}

#[test]
fn shipped_configs_leave_sound_off() {
    let default = shipped_default_config();
    for (name, toml) in [
        ("default_config.toml", default.as_str()),
        (
            "mads_config.toml",
            include_str!("../resources/mads_config.toml"),
        ),
    ] {
        let config = Config::from_toml(toml).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(!config.sound.on_save, "{name} must not turn sound on");
    }
}
