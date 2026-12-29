//! Step 7b's change to the field `order` key (option-archive spec §5):
//! `"recent"` loads on both select types, `"listing"` loads on a
//! `static_select`, and the refusals that are left name the module and the
//! field. Names are invented.

use pour::config::{Config, FieldOrder};

/// `shelf` points at an archive-enabled template, `loose` at no template,
/// `size` is a static select and `note` a text field. `{shelf}`, `{loose}`,
/// `{size}` and `{note}` take extra lines for that field.
const CONFIG: &str = r#"
[vault]
base_path = "/tmp/vault"

[modules.pantry]
mode = "create"
path = "Pantry/log.md"

[[modules.pantry.fields]]
name = "shelf"
field_type = "dynamic_select"
prompt = "Shelf"
source = "Pantry/Stock"
allow_create = true
create_template = "stock"
{shelf}

[[modules.pantry.fields]]
name = "loose"
field_type = "dynamic_select"
prompt = "Loose"
source = "Pantry/Loose"
{loose}

[[modules.pantry.fields]]
name = "size"
field_type = "static_select"
prompt = "Size"
options = ["Large", "Medium", "Small"]
{size}

[[modules.pantry.fields]]
name = "note"
field_type = "text"
prompt = "Note"
{note}

[[modules.pantry.fields]]
name = "parts"
field_type = "composite_array"
prompt = "Parts"

[[modules.pantry.fields.sub_fields]]
name = "part"
field_type = "text"
prompt = "Part"
order = "recent"

[templates.stock]
path = "Pantry/Stock/{{name}}.md"

[[templates.stock.fields]]
name = "packed_on"
field_type = "text"
prompt = "Packed on"
order = "recent"

[templates.stock.archive]
folder = "archive"
restock = []
"#;

fn toml(field: &str, line: &str) -> String {
    let mut text = CONFIG.to_string();
    for name in ["shelf", "loose", "size", "note"] {
        let extra = if name == field { line } else { "" };
        text = text.replace(&format!("{{{name}}}"), extra);
    }
    text
}

fn load(field: &str, line: &str) -> Config {
    Config::from_toml(&toml(field, line)).expect("should load")
}

fn load_err(field: &str, line: &str) -> String {
    Config::from_toml(&toml(field, line))
        .expect_err("should fail to load")
        .to_string()
}

fn order_of(config: &Config, name: &str) -> FieldOrder {
    let field = config.modules["pantry"]
        .fields
        .iter()
        .find(|f| f.name == name)
        .unwrap();
    config.field_order(field)
}

#[test]
fn recent_loads_on_both_select_types_with_or_without_an_archive_table() {
    for field in ["shelf", "loose", "size"] {
        let config = load(field, "order = \"recent\"");
        assert_eq!(order_of(&config, field), FieldOrder::Recent, "{field}");
    }
}

#[test]
fn without_order_the_defaults_are_unchanged() {
    let config = load("", "");
    assert_eq!(order_of(&config, "shelf"), FieldOrder::Shelf);
    assert_eq!(order_of(&config, "loose"), FieldOrder::Listing);
    assert_eq!(order_of(&config, "size"), FieldOrder::Listing);
}

#[test]
fn listing_loads_on_a_static_select_and_keeps_config_order() {
    let config = load("size", "order = \"listing\"");
    assert_eq!(order_of(&config, "size"), FieldOrder::Listing);
    let size = &config.modules["pantry"].fields[2];
    assert_eq!(
        size.options.as_deref().unwrap(),
        ["Large", "Medium", "Small"]
    );
}

#[test]
fn shelf_on_a_static_select_fails_with_the_no_archive_table_message() {
    let err = load_err("size", "order = \"shelf\"");
    assert!(
        err.contains(
            "module 'pantry', field 'size': order = \"shelf\" needs a create_template whose template has an archive table"
        ),
        "{err}"
    );
}

#[test]
fn an_unknown_value_fails_on_either_select_type() {
    for field in ["loose", "size"] {
        let err = load_err(field, "order = \"newest\"");
        assert!(
            err.contains(&format!(
                "module 'pantry', field '{field}': order 'newest' is not \"shelf\", \"recent\" or \"listing\""
            )),
            "{err}"
        );
    }
}

#[test]
fn order_on_another_field_type_fails_for_every_value() {
    for value in ["recent", "listing", "shelf"] {
        let err = load_err("note", &format!("order = \"{value}\""));
        assert!(
            err.contains(
                "module 'pantry', field 'note': 'order' is only valid on static_select and dynamic_select fields"
            ),
            "{err}"
        );
    }
}

#[test]
fn no_refusal_says_not_available_yet() {
    for (field, line) in [
        ("size", "order = \"shelf\""),
        ("size", "order = \"newest\""),
        ("loose", "order = \"shelf\""),
        ("note", "order = \"recent\""),
    ] {
        let err = load_err(field, line);
        assert!(!err.contains("available yet"), "{err}");
    }
}

#[test]
fn template_fields_and_sub_fields_ignore_order() {
    // The fixture's template field and sub-field both carry `order`.
    let config = load("", "");
    assert_eq!(config.modules["pantry"].fields.len(), 5);
}

#[test]
fn order_on_a_composite_array_module_field_fails_load() {
    let text = toml("", "").replacen(
        "prompt = \"Parts\"\n",
        "prompt = \"Parts\"\norder = \"recent\"\n",
        1,
    );
    let err = Config::from_toml(&text)
        .expect_err("should fail to load")
        .to_string();
    assert!(
        err.contains(
            "module 'pantry', field 'parts': 'order' is only valid on static_select and dynamic_select fields"
        ),
        "{err}"
    );
}
