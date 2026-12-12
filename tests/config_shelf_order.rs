//! Step 7a's two config keys (option-archive spec §5): `archive.order` on a
//! template's archive table, its warning for keys Pour can't sort by, and
//! the field `order` key with its defaults and refusals, as step 7b left
//! them. `tests/config_recent_order.rs` covers `"recent"` itself.

use pour::config::{Config, FieldOrder};

/// A config whose `stock` template carries `archive` as its archive table
/// (empty for none). `item` points at the template, `spare` at a template
/// with no archive table, `loose` at no template, and `size` and `note` are
/// a static select and a text field. `item` adds lines to `item`.
fn config(archive: &str, item: &str) -> String {
    format!(
        r#"
[vault]
base_path = "/tmp/vault"

[modules.pantry]
mode = "create"
path = "Pantry/log.md"

[[modules.pantry.fields]]
name = "item"
field_type = "dynamic_select"
prompt = "Item"
source = "Pantry/Stock"
allow_create = true
create_template = "stock"
{item}

[[modules.pantry.fields]]
name = "spare"
field_type = "dynamic_select"
prompt = "Spare"
source = "Pantry/Spare"
allow_create = true
create_template = "plain"

[[modules.pantry.fields]]
name = "loose"
field_type = "dynamic_select"
prompt = "Loose"
source = "Pantry/Loose"

[[modules.pantry.fields]]
name = "size"
field_type = "static_select"
prompt = "Size"
options = ["S", "L"]

[[modules.pantry.fields]]
name = "note"
field_type = "text"
prompt = "Note"

[templates.stock]
path = "Pantry/Stock/{{{{name}}}}.md"

[[templates.stock.fields]]
name = "packed_on"
field_type = "text"
prompt = "Packed on"
format = "date"

[[templates.stock.fields]]
name = "batch"
field_type = "text"
prompt = "Batch"

[templates.plain]
path = "Pantry/Spare/{{{{name}}}}.md"

[[templates.plain.fields]]
name = "batch"
field_type = "text"
prompt = "Batch"

{archive}
"#
    )
}

/// An archive table on `stock` with `extra` lines in it.
fn table(extra: &str) -> String {
    format!("[templates.stock.archive]\nfolder = \"archive\"\nrestock = []\n{extra}")
}

fn load(archive: &str, item: &str) -> Config {
    Config::from_toml(&config(archive, item)).expect("should load")
}

fn load_err(archive: &str, item: &str) -> String {
    Config::from_toml(&config(archive, item))
        .expect_err("should fail to load")
        .to_string()
}

fn order(config: &Config) -> Vec<String> {
    config.templates.as_ref().unwrap()["stock"]
        .archive
        .as_ref()
        .unwrap()
        .order()
        .into_iter()
        .map(str::to_string)
        .collect()
}

fn field_order(config: &Config, name: &str) -> FieldOrder {
    let field = config.modules["pantry"]
        .fields
        .iter()
        .find(|f| f.name == name)
        .unwrap();
    config.field_order(field)
}

// --- archive.order ---------------------------------------------------------

#[test]
fn archive_order_defaults_to_the_last_added_key_then_date() {
    assert_eq!(order(&load(&table(""), "")), ["last_added", "date"]);
    let renamed = load(&table("keys = { last_added = \"stocked_on\" }"), "");
    assert_eq!(order(&renamed), ["stocked_on", "date"]);
}

#[test]
fn archive_order_loads_as_written() {
    let config = load(
        &table("order = [\"packed_on\", \"last_added\", \"date\"]"),
        "",
    );
    assert_eq!(order(&config), ["packed_on", "last_added", "date"]);
}

#[test]
fn an_empty_archive_order_fails_load() {
    let err = load_err(&table("order = []"), "");
    assert!(
        err.contains("template 'stock', archive.order: must not be empty"),
        "{err}"
    );
}

#[test]
fn an_archive_order_entry_listed_twice_fails_load() {
    let err = load_err(&table("order = [\"date\", \"packed_on\", \"date\"]"), "");
    assert!(
        err.contains("template 'stock', archive.order: 'date' is listed twice"),
        "{err}"
    );
}

#[test]
fn an_archive_order_key_pour_cant_sort_by_warns_and_loads() {
    let config = load(
        &table("order = [\"batch\", \"packed_on\", \"best_by\"]"),
        "",
    );
    let warnings = config.archive_order_warnings();
    assert_eq!(warnings.len(), 2, "{warnings:?}");
    for (warning, entry) in warnings.iter().zip(["batch", "best_by"]) {
        assert!(
            warning.contains("template 'stock', archive.order:"),
            "{warning}"
        );
        assert!(warning.contains(&format!("'{entry}'")), "{warning}");
    }
}

#[test]
fn date_keys_in_archive_order_do_not_warn() {
    // `date`, both keys as `archive.keys` renames them, and a date field.
    let config = load(
        &table(
            "order = [\"packed_on\", \"in_on\", \"out_on\", \"date\"]\nkeys = { last_added = \"in_on\", last_removed = \"out_on\" }",
        ),
        "",
    );
    assert!(config.archive_order_warnings().is_empty());
    // The default names the `last_added` key, so it never warns.
    assert!(load(&table(""), "").archive_order_warnings().is_empty());
    // The default names aren't date keys once they're renamed.
    let config = load(
        &table("order = [\"last_added\"]\nkeys = { last_added = \"in_on\" }"),
        "",
    );
    assert_eq!(config.archive_order_warnings().len(), 1);
}

#[test]
fn the_archive_order_warning_reaches_the_dashboard_through_check_paths() {
    let config = load(&table("order = [\"batch\"]"), "");
    let vault = tempfile::tempdir().unwrap();
    let warnings = config.check_paths(vault.path());
    assert!(
        warnings
            .iter()
            .any(|w| w.contains("archive.order: 'batch'")),
        "{warnings:?}"
    );
}

// --- The field `order` key -------------------------------------------------

#[test]
fn field_order_defaults_to_shelf_on_archive_enabled_fields_only() {
    let config = load(&table(""), "");
    assert_eq!(field_order(&config, "item"), FieldOrder::Shelf);
    assert_eq!(field_order(&config, "spare"), FieldOrder::Listing);
    assert_eq!(field_order(&config, "loose"), FieldOrder::Listing);
    // Without the table, `item` lists in listing order too.
    let config = load("", "");
    assert_eq!(field_order(&config, "item"), FieldOrder::Listing);
}

#[test]
fn field_order_shelf_and_listing_load() {
    let shelf = load(&table(""), "order = \"shelf\"");
    assert_eq!(field_order(&shelf, "item"), FieldOrder::Shelf);
    let listing = load(&table(""), "order = \"listing\"");
    assert_eq!(field_order(&listing, "item"), FieldOrder::Listing);
    // `"listing"` needs no archive table.
    let toml = config(&table(""), "").replace(
        "source = \"Pantry/Loose\"",
        "source = \"Pantry/Loose\"\norder = \"listing\"",
    );
    let loose = Config::from_toml(&toml).expect("should load");
    assert_eq!(field_order(&loose, "loose"), FieldOrder::Listing);
}

/// `order = <value>` on the field named `field`, which is in `pantry`.
fn order_on(field: &str, value: &str) -> String {
    let anchor = format!("name = \"{field}\"\n");
    let toml = config(&table(""), "");
    assert!(toml.contains(&anchor));
    let toml = toml.replacen(&anchor, &format!("{anchor}order = \"{value}\"\n"), 1);
    Config::from_toml(&toml)
        .expect_err("should fail to load")
        .to_string()
}

#[test]
fn field_order_shelf_without_an_archive_table_fails_load() {
    for field in ["spare", "loose"] {
        let err = order_on(field, "shelf");
        assert!(
            err.contains(&format!(
                "module 'pantry', field '{field}': order = \"shelf\" needs a create_template whose template has an archive table"
            )),
            "{err}"
        );
    }
}

#[test]
fn field_order_recent_loads_and_replaces_the_shelf_default() {
    let config = load(&table(""), "order = \"recent\"");
    assert_eq!(field_order(&config, "item"), FieldOrder::Recent);
}

#[test]
fn an_unknown_field_order_fails_load() {
    let err = load_err(&table(""), "order = \"newest\"");
    assert!(
        err.contains(
            "module 'pantry', field 'item': order 'newest' is not \"shelf\", \"recent\" or \"listing\""
        ),
        "{err}"
    );
}

#[test]
fn field_order_shelf_on_a_static_select_fails_load() {
    let err = order_on("size", "shelf");
    assert!(
        err.contains(
            "module 'pantry', field 'size': order = \"shelf\" needs a create_template whose template has an archive table"
        ),
        "{err}"
    );
}

#[test]
fn field_order_on_any_other_type_fails_load() {
    let err = order_on("note", "listing");
    assert!(
        err.contains(
            "module 'pantry', field 'note': 'order' is only valid on static_select and dynamic_select fields"
        ),
        "{err}"
    );
}

#[test]
fn neither_key_moves_the_config_version() {
    assert_eq!(Config::CURRENT_CONFIG_VERSION, "0.5.0");
    for file in [
        "resources/default_config.toml",
        "resources/mads_config.toml",
    ] {
        let text = std::fs::read_to_string(file).unwrap();
        assert!(text.contains("config_version = \"0.5.0\""), "{file}");
    }
}
