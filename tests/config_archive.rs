//! `[templates.<n>.archive]`: what loads, the defaults, the header row, which
//! fields it enables, the rules config load enforces, and the source-mismatch
//! warning.

use pour::config::Config;
use std::io::Write;
use std::sync::Mutex;

/// Serializes the test that points `POUR_CONFIG` at a temp file.
static ENV_LOCK: Mutex<()> = Mutex::new(());

/// A valid config whose `stock` template carries `archive` as its archive
/// table (empty for none). One module field points at the template.
fn config_with_archive(archive: &str) -> String {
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

[templates.stock]
path = "Pantry/Stock/{{{{name}}}}.md"

[[templates.stock.fields]]
name = "roast_date"
field_type = "text"
prompt = "Roast date"
format = "date"

[[templates.stock.fields]]
name = "bag_weight_g"
field_type = "number"
prompt = "Weight"

[[templates.stock.fields]]
name = "price"
field_type = "number"
prompt = "Price"

[[templates.stock.fields]]
name = "source"
field_type = "text"
prompt = "Bought from"

{archive}
"#
    )
}

/// The §5 example's table, minus `order`, on the `stock` template.
const SPEC_EXAMPLE: &str = r###"
[templates.stock.archive]
folder  = "archive"
restock = ["roast_date", "bag_weight_g", "price", "source"]
heading = "## Bags"
labels  = { roast_date = "roast", bag_weight_g = "g", price = "$" }

[templates.stock.archive.keys]
status       = "status"
shelf        = "shelf"
archived     = "archived"
count        = "bags"
last_added   = "last_added"
last_removed = "last_removed"
"###;

/// A minimal table with `extra` lines appended inside `[templates.stock.archive]`.
fn table(extra: &str) -> String {
    format!(
        "[templates.stock.archive]\nfolder = \"archive\"\nrestock = [\"roast_date\", \"price\"]\n{extra}"
    )
}

fn load(archive: &str) -> Config {
    Config::from_toml(&config_with_archive(archive)).expect("should load")
}

fn load_err(archive: &str) -> String {
    Config::from_toml(&config_with_archive(archive))
        .expect_err("should fail to load")
        .to_string()
}

fn assert_err(archive: &str, needles: &[&str]) {
    let err = load_err(archive);
    for needle in needles {
        assert!(err.contains(needle), "expected {needle:?} in: {err}");
    }
}

fn archive(config: &Config) -> &pour::config::ArchiveConfig {
    config.templates.as_ref().unwrap()["stock"]
        .archive
        .as_ref()
        .expect("archive table")
}

// --- Parsing ---------------------------------------------------------------

#[test]
fn spec_example_loads_with_its_values() {
    let config = load(SPEC_EXAMPLE);
    let a = archive(&config);
    assert_eq!(a.folder(), "archive");
    assert_eq!(
        a.restock(),
        ["roast_date", "bag_weight_g", "price", "source"]
    );
    assert_eq!(a.heading(), "## Bags");
    assert_eq!(a.labels()["price"], "$");
    assert_eq!(a.keys().count(), "bags");
}

#[test]
fn spec_example_header_row() {
    let config = load(SPEC_EXAMPLE);
    assert_eq!(
        archive(&config).header_row().join(" | "),
        "added | roast | g | $ | source | removed"
    );
}

#[test]
fn template_without_archive_table_has_none() {
    let config = load("");
    assert!(config.templates.unwrap()["stock"].archive.is_none());
}

#[test]
fn unknown_keys_in_the_table_are_ignored() {
    let config = load(&format!(
        "{}future_key = 3\n\n[templates.stock.archive.keys]\nfuture = \"x\"\n",
        table("")
    ));
    assert_eq!(archive(&config).folder(), "archive");
}

#[test]
fn defaults_fill_in_heading_and_every_key() {
    let config = load(&table(""));
    let a = archive(&config);
    assert_eq!(a.heading(), "## Log");
    assert!(a.labels().is_empty());
    let keys = a.keys();
    assert_eq!(keys.status(), "status");
    assert_eq!(keys.shelf(), "shelf");
    assert_eq!(keys.archived(), "archived");
    assert_eq!(keys.count(), "stocked");
    assert_eq!(keys.last_added(), "last_added");
    assert_eq!(keys.last_removed(), "last_removed");
}

#[test]
fn a_keys_subtable_with_some_entries_defaults_the_rest() {
    let config = load(&format!(
        "{}\n[templates.stock.archive.keys]\ncount = \"bags\"\n",
        table("")
    ));
    let keys = archive(&config).keys();
    assert_eq!(keys.count(), "bags");
    assert_eq!(keys.status(), "status");
    assert_eq!(keys.last_removed(), "last_removed");
}

#[test]
fn header_row_uses_field_names_without_labels() {
    let config = load(&table(""));
    assert_eq!(
        archive(&config).header_row(),
        ["added", "roast_date", "price", "removed"]
    );
}

#[test]
fn empty_restock_gives_added_and_removed_only() {
    let config = load("[templates.stock.archive]\nfolder = \"archive\"\nrestock = []\n");
    assert_eq!(archive(&config).header_row(), ["added", "removed"]);
}

#[test]
fn labels_can_rename_added_and_removed() {
    let config = load(&table("labels = { added = \"in\", removed = \"out\" }\n"));
    assert_eq!(
        archive(&config).header_row(),
        ["in", "roast_date", "price", "out"]
    );
}

// --- Archive-enabled fields ------------------------------------------------

/// Two modules whose fields share `stock` (archived), a field on a template
/// without a table, and a field with no `create_template`.
const ENABLED_FIELDS: &str = r#"
[vault]
base_path = "/tmp/vault"

[modules.a]
mode = "create"
path = "A/log.md"

[[modules.a.fields]]
name = "item"
field_type = "dynamic_select"
prompt = "Item"
source = "Pantry/Stock"
allow_create = true
create_template = "stock"

[[modules.a.fields]]
name = "tool"
field_type = "dynamic_select"
prompt = "Tool"
source = "Tools"
allow_create = true
create_template = "tool"

[[modules.a.fields]]
name = "place"
field_type = "dynamic_select"
prompt = "Place"
source = "Places"

[modules.b]
mode = "create"
path = "B/log.md"

[[modules.b.fields]]
name = "also_item"
field_type = "dynamic_select"
prompt = "Item"
source = "Pantry/Stock"
allow_create = true
create_template = "stock"

[templates.stock]
path = "Pantry/Stock/{{name}}.md"

[[templates.stock.fields]]
name = "price"
field_type = "number"
prompt = "Price"

[templates.stock.archive]
folder = "archive"
restock = ["price"]

[templates.tool]
path = "Tools/{{name}}.md"

[[templates.tool.fields]]
name = "brand"
field_type = "text"
prompt = "Brand"
"#;

#[test]
fn fields_sharing_an_archived_template_both_get_its_table() {
    let config = Config::from_toml(ENABLED_FIELDS).expect("should load");
    let a = config.field_archive(&config.modules["a"].fields[0]);
    let b = config.field_archive(&config.modules["b"].fields[0]);
    assert_eq!(a.expect("a is archive-enabled").restock(), ["price"]);
    assert_eq!(b.expect("b is archive-enabled").restock(), ["price"]);
}

#[test]
fn field_whose_template_has_no_table_is_not_archive_enabled() {
    let config = Config::from_toml(ENABLED_FIELDS).expect("should load");
    assert!(
        config
            .field_archive(&config.modules["a"].fields[1])
            .is_none()
    );
}

#[test]
fn field_without_create_template_is_not_archive_enabled() {
    let config = Config::from_toml(ENABLED_FIELDS).expect("should load");
    assert!(
        config
            .field_archive(&config.modules["a"].fields[2])
            .is_none()
    );
}

// --- folder ----------------------------------------------------------------

#[test]
fn missing_folder_is_rejected() {
    assert_err(
        "[templates.stock.archive]\nrestock = []\n",
        &["template 'stock', archive.folder: is required"],
    );
}

#[test]
fn folder_that_is_not_one_child_folder_is_rejected() {
    for folder in [
        "", "/", "\\\\", "a/b", "a\\\\b", "..", ".", ".archive", "CON", "con", "a:b", " archive",
        "archive ", "archive-", "a--b", "a?b",
    ] {
        let err = load_err(&format!(
            "[templates.stock.archive]\nfolder = \"{folder}\"\nrestock = []\n"
        ));
        assert!(
            err.contains("template 'stock', archive.folder:"),
            "folder {folder:?} should be rejected, got: {err}"
        );
    }
}

/// #71: the sanitizer the folder check uses now also refuses a trailing dot,
/// a control character and a device name with an extension, and the error
/// says so.
#[test]
fn folder_with_a_trailing_dot_control_character_or_device_extension_is_rejected() {
    // `"a\\tb"` puts `a\tb` in the TOML, which TOML reads as a tab.
    for folder in [
        "archive.",
        "archive .",
        "con.old",
        "Nul.tar",
        "a\\tb",
        "archive\\u0001",
    ] {
        let err = load_err(&format!(
            "[templates.stock.archive]\nfolder = \"{folder}\"\nrestock = []\n"
        ));
        assert!(
            err.contains("template 'stock', archive.folder:"),
            "folder {folder:?} should be rejected, got: {err}"
        );
        for named in ["con.old", "control characters", "trailing '.'"] {
            assert!(err.contains(named), "{folder:?}: {err} should name {named}");
        }
    }
}

#[test]
fn folder_with_inner_spaces_and_dashes_loads() {
    for folder in [
        "archive",
        "Old Stock",
        "old-stock",
        "Archiv é",
        "Console.old",
        "v1.2",
    ] {
        let config = load(&format!(
            "[templates.stock.archive]\nfolder = \"{folder}\"\nrestock = []\n"
        ));
        assert_eq!(archive(&config).folder(), folder);
    }
}

// --- restock ---------------------------------------------------------------

#[test]
fn missing_restock_is_rejected() {
    assert_err(
        "[templates.stock.archive]\nfolder = \"archive\"\nrestok = [\"price\"]\n",
        &["template 'stock', archive.restock: is required"],
    );
}

#[test]
fn restock_entry_that_is_not_a_template_field_is_rejected() {
    assert_err(
        "[templates.stock.archive]\nfolder = \"archive\"\nrestock = [\"price\", \"cost\"]\n",
        &["template 'stock', archive.restock: 'cost' is not a field of this template"],
    );
}

#[test]
fn restock_entry_listed_twice_is_rejected_once() {
    let err = load_err(
        "[templates.stock.archive]\nfolder = \"archive\"\nrestock = [\"price\", \"price\"]\n",
    );
    assert!(
        err.contains("template 'stock', archive.restock: 'price' is listed twice"),
        "got: {err}"
    );
    assert!(
        !err.contains("archive.labels"),
        "a repeated entry is not also a label clash: {err}"
    );
}

// --- heading ---------------------------------------------------------------

#[test]
fn headings_rewrite_note_recognises_load() {
    for heading in ["## Bags", "# Log", "###### Deep", "##\tTabbed", "##"] {
        let config = load(&table(&format!("heading = \"{heading}\"\n")));
        assert_eq!(archive(&config).heading(), heading);
    }
}

#[test]
fn heading_that_is_not_a_markdown_heading_is_rejected() {
    for heading in ["#Bags", "####### Bags", "Bags", "", " ## Bags", "- ## Bags"] {
        let err = load_err(&table(&format!("heading = \"{heading}\"\n")));
        assert!(
            err.contains("template 'stock', archive.heading:")
                && err.contains("is not a Markdown heading"),
            "heading {heading:?} should be rejected, got: {err}"
        );
    }
}

#[test]
fn heading_on_two_lines_is_rejected() {
    assert_err(
        &table("heading = \"## Bags\\n## More\"\n"),
        &["template 'stock', archive.heading: must be one line"],
    );
}

// --- labels ----------------------------------------------------------------

#[test]
fn label_for_something_that_is_not_a_column_is_rejected() {
    assert_err(
        &table("labels = { source = \"from\" }\n"),
        &[
            "template 'stock', archive.labels.source: 'source' is not a restock field, 'added' or 'removed'",
        ],
    );
}

#[test]
fn labels_that_collide_after_trimming_are_rejected() {
    assert_err(
        &table("labels = { roast_date = \"g\", price = \"g \" }\n"),
        &[
            "template 'stock', archive.labels:",
            "'roast_date' and 'price' both get the column header 'g'",
        ],
    );
}

#[test]
fn label_that_collides_with_an_unlabelled_column_is_rejected() {
    assert_err(
        &table("labels = { roast_date = \"price\" }\n"),
        &["'roast_date' and 'price' both get the column header 'price'"],
    );
    assert_err(
        &table("labels = { price = \"removed\" }\n"),
        &["'price' and 'removed' both get the column header 'removed'"],
    );
}

#[test]
fn labels_that_collide_after_escaping_are_rejected() {
    // Newlines become spaces in a cell, so these two headers read the same.
    assert_err(
        &table("labels = { roast_date = \"a b\", price = \"a\\nb\" }\n"),
        &["both get the column header 'a b'"],
    );
}

#[test]
fn restock_field_named_like_a_fixed_column_is_rejected() {
    let toml = config_with_archive("").replace("name = \"source\"", "name = \"added\"")
        + "[templates.stock.archive]\nfolder = \"archive\"\nrestock = [\"added\"]\n";
    let err = Config::from_toml(&toml).unwrap_err().to_string();
    assert!(
        err.contains("'added' and 'added' both get the column header 'added'"),
        "got: {err}"
    );
}

#[test]
fn label_that_is_empty_after_trimming_is_rejected() {
    for label in ["", "   "] {
        assert_err(
            &table(&format!("labels = {{ price = \"{label}\" }}\n")),
            &["template 'stock', archive.labels.price: must not be empty"],
        );
    }
}

// --- keys ------------------------------------------------------------------

fn keys(entries: &str) -> String {
    format!("{}\n[templates.stock.archive.keys]\n{entries}\n", table(""))
}

#[test]
fn empty_key_entries_are_rejected() {
    for key in [
        "status",
        "shelf",
        "archived",
        "count",
        "last_added",
        "last_removed",
    ] {
        for value in ["", "  "] {
            let err = load_err(&keys(&format!("{key} = \"{value}\"")));
            let needle = format!("template 'stock', archive.keys.{key}: must not be empty");
            assert!(err.contains(&needle), "expected {needle:?} in: {err}");
        }
    }
}

#[test]
fn key_entries_with_surrounding_whitespace_are_rejected() {
    // `toml` is the TOML source of the value, `shown` what the message quotes.
    for key in [
        "status",
        "shelf",
        "archived",
        "count",
        "last_added",
        "last_removed",
    ] {
        for (toml, shown) in [
            (" seen", " seen"),
            ("seen ", "seen "),
            ("\\tseen", "\tseen"),
            ("seen\\n", "seen\n"),
        ] {
            let err = load_err(&keys(&format!("{key} = \"{toml}\"")));
            let needle = format!(
                "template 'stock', archive.keys.{key}: '{shown}' must not start or end with whitespace"
            );
            assert!(err.contains(&needle), "expected {needle:?} in: {err}");
        }
    }
}

#[test]
fn padding_does_not_get_a_key_name_past_the_collision_checks() {
    // Each of the four key names, padded, against another key's name, a
    // template field, and both reserved names. Exact comparison alone would
    // let every one of these load.
    for key in ["status", "count", "last_added", "last_removed"] {
        let other = if key == "status" { "count" } else { "status" };
        for target in [other, "price", "date", "name"] {
            for padded in [format!("{target} "), format!(" {target}")] {
                assert_err(
                    &keys(&format!("{key} = \"{padded}\"")),
                    &[&format!(
                        "template 'stock', archive.keys.{key}: '{padded}' must not start or end with whitespace"
                    )],
                );
            }
        }
    }
    assert_err(
        &keys("shelf = \"out\"\narchived = \"out \""),
        &["template 'stock', archive.keys.archived: 'out ' must not start or end with whitespace"],
    );
}

#[test]
fn inner_whitespace_in_a_key_name_is_allowed() {
    let config = load(&keys("count = \"bags left\""));
    assert_eq!(archive(&config).keys().count(), "bags left");
}

/// Key shapes `patch_frontmatter_line` would write and then not find again:
/// (TOML source, as the message quotes it, the problem).
const UNFINDABLE: [(&str, &str, &str); 6] = [
    ("a:b", "a:b", "must not contain ':' or a line break"),
    ("seen:", "seen:", "must not contain ':' or a line break"),
    ("a\\nb", "a\nb", "must not contain ':' or a line break"),
    ("a\\rb", "a\rb", "must not contain ':' or a line break"),
    ("#seen", "#seen", "must not start with '#' or '-'"),
    ("-seen", "-seen", "must not start with '#' or '-'"),
];

#[test]
fn key_names_the_patcher_could_not_find_again_are_rejected() {
    for key in ["status", "count", "last_added", "last_removed"] {
        for (toml, shown, problem) in UNFINDABLE {
            assert_err(
                &keys(&format!("{key} = \"{toml}\"")),
                &[&format!(
                    "template 'stock', archive.keys.{key}: '{shown}' {problem}"
                )],
            );
        }
    }
}

#[test]
fn shelf_and_archived_values_may_hold_any_of_those_shapes() {
    let config = load(&keys("shelf = \"on: shelf\"\narchived = \"#gone\""));
    assert_eq!(archive(&config).keys().shelf(), "on: shelf");
}

/// The fixture config with one more template field, named `name` (TOML
/// source), and `restock` set to `restock`.
fn with_field(name: &str, restock: &str) -> String {
    let field = format!(
        "[[templates.stock.fields]]\nname = \"{name}\"\nfield_type = \"text\"\nprompt = \"Extra\"\n\n"
    );
    config_with_archive(&format!(
        "[templates.stock.archive]\nfolder = \"archive\"\nrestock = {restock}\n"
    ))
    .replace(
        "[templates.stock.archive]",
        &format!("{field}[templates.stock.archive]"),
    )
}

#[test]
fn restock_fields_the_patcher_could_not_find_again_are_rejected() {
    let padded = [
        (" extra", " extra", "must not start or end with whitespace"),
        (
            "extra\\t",
            "extra\t",
            "must not start or end with whitespace",
        ),
    ];
    for (toml, shown, problem) in UNFINDABLE.into_iter().chain(padded) {
        let err = Config::from_toml(&with_field(toml, &format!("[\"price\", \"{toml}\"]")))
            .expect_err("should fail to load")
            .to_string();
        let needle = format!("template 'stock', archive.restock: '{shown}' {problem}");
        assert!(err.contains(&needle), "expected {needle:?} in: {err}");
    }
}

#[test]
fn fields_left_out_of_restock_are_not_checked() {
    for (toml, _, _) in UNFINDABLE {
        Config::from_toml(&with_field(toml, "[\"price\"]"))
            .unwrap_or_else(|e| panic!("{toml:?} outside restock should load: {e}"));
    }
}

#[test]
fn accepted_key_names_are_written_once_and_found_again() {
    use pour::output::frontmatter::patch_frontmatter_line;

    for key in [
        "seen",
        "bags left",
        "last-added",
        "a#b",
        "x-",
        "über",
        "two\tparts",
    ] {
        let toml = key.replace('\t', "\\t");
        load(&keys(&format!("count = \"{toml}\"")));
        Config::from_toml(&with_field(&toml, &format!("[\"{toml}\"]")))
            .unwrap_or_else(|e| panic!("{key:?} as a restock field should load: {e}"));

        let mut note = "---\ndate: 2026-01-01\n---\nbody\n".to_string();
        for value in ["1", "2"] {
            note = patch_frontmatter_line(&note, key, value).unwrap().0;
        }
        let lines: Vec<&str> = note
            .lines()
            .filter(|line| line.split_once(':').is_some_and(|(k, _)| k.trim() == key))
            .collect();
        assert_eq!(lines, [format!("{key}: 2")], "{note}");
    }
}

#[test]
fn two_equal_key_names_are_rejected() {
    assert_err(
        &keys("count = \"status\""),
        &["template 'stock', archive.keys.count: 'status' is also archive.keys.status"],
    );
    assert_err(
        &keys("last_added = \"seen\"\nlast_removed = \"seen\""),
        &["archive.keys.last_removed: 'seen' is also archive.keys.last_added"],
    );
}

#[test]
fn key_name_equal_to_a_template_field_is_rejected() {
    assert_err(
        &keys("count = \"price\""),
        &["template 'stock', archive.keys.count: 'price' is a field of this template"],
    );
}

#[test]
fn key_name_date_or_name_is_rejected() {
    for reserved in ["date", "name"] {
        assert_err(
            &keys(&format!("status = \"{reserved}\"")),
            &[&format!(
                "template 'stock', archive.keys.status: '{reserved}' is reserved"
            )],
        );
    }
}

#[test]
fn shelf_equal_to_archived_is_rejected() {
    assert_err(
        &keys("shelf = \"out\"\narchived = \"out\""),
        &["template 'stock', archive.keys.archived: 'out' is also archive.keys.shelf"],
    );
}

#[test]
fn shelf_and_archived_are_not_checked_against_key_names() {
    let config = load(&keys("shelf = \"status\"\narchived = \"price\""));
    assert_eq!(archive(&config).keys().shelf(), "status");
}

#[test]
fn every_broken_rule_is_reported_together() {
    let err = load_err(
        "[templates.stock.archive]\nfolder = \"..\"\nheading = \"Bags\"\n\n[templates.stock.archive.keys]\ncount = \"\"\n",
    );
    for needle in [
        "archive.folder:",
        "archive.restock: is required",
        "archive.heading:",
        "archive.keys.count: must not be empty",
    ] {
        assert!(err.contains(needle), "expected {needle:?} in: {err}");
    }
}

// --- source ----------------------------------------------------------------

#[test]
fn archive_enabled_field_without_source_is_rejected() {
    let toml = config_with_archive(&table("")).replace("source = \"Pantry/Stock\"\n", "");
    let err = Config::from_toml(&toml).unwrap_err().to_string();
    assert!(
        err.contains("module 'pantry', field 'item': dynamic_select requires 'source'"),
        "got: {err}"
    );
}

// --- Source mismatch warning -----------------------------------------------

fn with_source(source: &str, template_path: &str, archive: &str) -> Config {
    let toml = config_with_archive(archive)
        .replace(
            "source = \"Pantry/Stock\"",
            &format!("source = \"{source}\""),
        )
        .replace(
            "path = \"Pantry/Stock/{{name}}.md\"",
            &format!("path = \"{template_path}\""),
        );
    Config::from_toml(&toml).expect("should load")
}

#[test]
fn mismatched_source_warns_once_naming_module_field_source_and_folder() {
    let config = with_source("Pantry/Shelf", "Pantry/Stock/{{name}}.md", &table(""));
    let warnings = config.archive_source_warnings();
    assert_eq!(warnings.len(), 1, "got: {warnings:?}");
    let w = &warnings[0];
    for needle in [
        "module 'pantry'",
        "field 'item'",
        "source 'Pantry/Shelf'",
        "'Pantry/Stock'",
    ] {
        assert!(w.contains(needle), "expected {needle:?} in: {w}");
    }
}

#[test]
fn mismatch_warning_reaches_the_dashboard_through_check_paths() {
    let config = with_source("Pantry/Shelf", "Pantry/Stock/{{name}}.md", &table(""));
    let vault = tempfile::tempdir().unwrap();
    let warnings = config.check_paths(vault.path());
    assert!(
        warnings
            .iter()
            .any(|w| w.contains("is not the folder of template 'stock'")),
        "got: {warnings:?}"
    );
}

#[test]
fn source_matching_up_to_trailing_slash_or_backslash_does_not_warn() {
    for (source, path) in [
        ("Pantry/Stock/", "Pantry/Stock/{{name}}.md"),
        ("Pantry\\\\Stock", "Pantry/Stock/{{name}}.md"),
        ("Pantry/Stock", "Pantry\\\\Stock\\\\{{name}}.md"),
        ("Pantry\\\\Stock\\\\", "Pantry/Stock/{{name}}.md"),
    ] {
        let config = with_source(source, path, &table(""));
        assert!(
            config.archive_source_warnings().is_empty(),
            "{source:?} vs {path:?} should match"
        );
    }
}

#[test]
fn templated_template_folder_is_skipped() {
    for path in ["Pantry/{{source}}/{{name}}.md", "Pantry/%Y/{{name}}.md"] {
        let config = with_source("Elsewhere", path, &table(""));
        assert!(
            config.archive_source_warnings().is_empty(),
            "{path:?} should be skipped"
        );
    }
}

#[test]
fn templated_source_is_skipped() {
    let config = with_source("Pantry/{{item}}", "Pantry/Stock/{{name}}.md", &table(""));
    assert!(config.archive_source_warnings().is_empty());
}

#[test]
fn field_whose_template_has_no_table_never_warns() {
    let config = with_source("Elsewhere", "Pantry/Stock/{{name}}.md", "");
    assert!(config.archive_source_warnings().is_empty());
}

// --- Template writer -------------------------------------------------------

const ARCHIVE_BLOCK: &str = r###"
# Archive config for stock notes.
[templates.stock.archive]
folder  = "archive"   # child folder
restock = ["roast_date", "price"]
labels  = { roast_date = "roast", price = "$" }   # short headers

# Frontmatter keys.
[templates.stock.archive.keys]
count = "bags"        # renamed
"###;

#[test]
fn template_option_writer_keeps_the_archive_table_byte_for_byte() {
    let _lock = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let toml = config_with_archive(ARCHIVE_BLOCK).replace(
        "name = \"source\"\nfield_type = \"text\"",
        "name = \"source\"\nfield_type = \"static_select\"\noptions = [\"Shop\"]\nallow_create = true",
    );
    Config::from_toml(&toml).expect("fixture should load");

    let mut file = tempfile::NamedTempFile::new().unwrap();
    file.write_all(toml.as_bytes()).unwrap();
    file.flush().unwrap();
    // SAFETY: serialized by ENV_LOCK, and restored below.
    unsafe { std::env::set_var("POUR_CONFIG", file.path()) };
    let result = Config::append_option_to_template_field_on_disk("stock", 3, "Market");
    unsafe { std::env::remove_var("POUR_CONFIG") };
    result.expect("append should succeed");

    let written = std::fs::read_to_string(file.path()).unwrap();
    assert!(
        written.contains(ARCHIVE_BLOCK),
        "archive table changed:\n{written}"
    );
    assert!(
        written.contains("options = [\"Shop\", \"Market\"]"),
        "{written}"
    );
}
