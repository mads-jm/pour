//! `format = "date"` on template fields: where config load accepts it and
//! where it refuses it.

use pour::config::{Config, FieldFormat};

/// A minimal valid config with a `bean` template whose single field carries
/// `field_body` (name, type, prompt and any extra keys).
fn config_with_template_field(field_body: &str) -> String {
    format!(
        r#"
[vault]
base_path = "/tmp/vault"

[modules.test]
mode = "create"
path = "Test/note.md"

[[modules.test.fields]]
name = "title"
field_type = "text"
prompt = "Title"

[templates.bean]
path = "Beans/{{{{name}}}}.md"

[[templates.bean.fields]]
{field_body}
"#
    )
}

fn load_err(toml: &str) -> String {
    Config::from_toml(toml).unwrap_err().to_string()
}

#[test]
fn format_date_on_a_text_template_field_loads() {
    let toml = config_with_template_field(
        r#"name = "roast_date"
field_type = "text"
prompt = "Roast date"
format = "date""#,
    );
    let config = Config::from_toml(&toml).expect("should load");
    let field = &config.templates.as_ref().unwrap()["bean"].fields[0];
    assert_eq!(field.format, Some(FieldFormat::Date));
}

#[test]
fn template_field_without_format_has_none() {
    let toml = config_with_template_field(
        r#"name = "origin"
field_type = "text"
prompt = "Origin""#,
    );
    let config = Config::from_toml(&toml).expect("should load");
    assert_eq!(config.templates.unwrap()["bean"].fields[0].format, None);
}

#[test]
fn format_on_a_number_template_field_is_rejected() {
    let err = load_err(&config_with_template_field(
        r#"name = "rating"
field_type = "number"
prompt = "Rating"
format = "date""#,
    ));
    assert!(
        err.contains("format is only valid on text template fields"),
        "got: {err}"
    );
}

#[test]
fn format_on_a_static_select_template_field_is_rejected() {
    let err = load_err(&config_with_template_field(
        r#"name = "roast"
field_type = "static_select"
prompt = "Roast"
options = ["Light", "Dark"]
format = "date""#,
    ));
    assert!(
        err.contains("format is only valid on text template fields"),
        "got: {err}"
    );
}

#[test]
fn format_value_other_than_date_is_rejected() {
    let err = load_err(&config_with_template_field(
        r#"name = "roast_date"
field_type = "text"
prompt = "Roast date"
format = "datetime""#,
    ));
    assert!(err.contains("datetime"), "got: {err}");
    assert!(err.contains("date"), "got: {err}");
}

#[test]
fn format_on_a_module_field_is_rejected_as_template_only() {
    let toml = r#"
[vault]
base_path = "/tmp/vault"

[modules.test]
mode = "create"
path = "Test/note.md"

[[modules.test.fields]]
name = "roast_date"
field_type = "text"
prompt = "Roast date"
format = "date"
"#;
    let err = load_err(toml);
    assert!(
        err.contains("module 'test', field 'roast_date'")
            && err.contains("only valid on template fields"),
        "got: {err}"
    );
}

#[test]
fn a_default_that_is_not_a_date_is_rejected() {
    let err = load_err(&config_with_template_field(
        r#"name = "roast_date"
field_type = "text"
prompt = "Roast date"
format = "date"
default = "09/11/2026""#,
    ));
    assert!(
        err.contains("default '09/11/2026' is not a valid date"),
        "got: {err}"
    );
}

#[test]
fn a_date_default_loads() {
    let toml = config_with_template_field(
        r#"name = "roast_date"
field_type = "text"
prompt = "Roast date"
format = "date"
default = "2026-09-11""#,
    );
    Config::from_toml(&toml).expect("a valid date default should load");
}

/// The note writes a default untrimmed, so a padded default would land as
/// ` 2026-09-11 ` instead of the ten-character date. Load refuses it.
#[test]
fn a_padded_date_default_is_rejected() {
    for default in [" 2026-09-11 ", "2026-09-11 ", "\t2026-09-11"] {
        let err = load_err(&config_with_template_field(&format!(
            r#"name = "roast_date"
field_type = "text"
prompt = "Roast date"
format = "date"
default = "{default}""#
        )));
        assert!(
            err.contains("is not a valid date") && err.contains("no surrounding spaces"),
            "default {default:?}: got: {err}"
        );
    }
}

/// An empty default would write a bare `roast_date:` line rather than leave
/// the key out, so it is refused too. Leaving `default` unset is the way to
/// say "unknown".
#[test]
fn an_empty_date_default_is_rejected() {
    for default in ["", "   "] {
        let err = load_err(&config_with_template_field(&format!(
            r#"name = "roast_date"
field_type = "text"
prompt = "Roast date"
format = "date"
default = "{default}""#
        )));
        assert!(
            err.contains("is not a valid date"),
            "default {default:?}: got: {err}"
        );
    }
}
