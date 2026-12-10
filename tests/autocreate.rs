use std::collections::HashMap;

use pour::autocreate::{
    build_note_content, build_templated_note_content, create_new_note, format_accepts,
    invalid_path_fields, invalid_template_fields, is_existing_option, is_iso_date,
    new_note_content, note_vault_path, resolve_template_path, sanitize_filename,
};
use pour::config::{
    Config, FieldConfig, FieldFormat, FieldType, ModuleConfig, TemplateConfig, TemplateFieldConfig,
    TemplateFieldType, WriteMode,
};
use pour::data::cache::Cache;
use pour::transport::{Transport, fs::FsWriter};
use tempfile::tempdir;

// ── Unit tests for pure helpers ──────────────────────────────────────────────

#[test]
fn sanitize_normal_value() {
    assert_eq!(
        sanitize_filename("Ethiopia Guji"),
        Some("Ethiopia Guji".to_string())
    );
}

#[test]
fn sanitize_strips_invalid_chars() {
    assert_eq!(sanitize_filename("foo:bar"), Some("foo-bar".to_string()));
    assert_eq!(sanitize_filename("a?b*c"), Some("a-b-c".to_string()));
    assert_eq!(sanitize_filename("x<y>z"), Some("x-y-z".to_string()));
    assert_eq!(sanitize_filename("a|b"), Some("a-b".to_string()));
    assert_eq!(sanitize_filename(r#"a"b"#), Some("a-b".to_string()));
    assert_eq!(sanitize_filename(r"a\b"), Some("a-b".to_string()));
    assert_eq!(sanitize_filename("a/b"), Some("a-b".to_string()));
}

#[test]
fn sanitize_collapses_consecutive_dashes() {
    assert_eq!(sanitize_filename("a::b"), Some("a-b".to_string()));
    assert_eq!(sanitize_filename("a???b"), Some("a-b".to_string()));
}

#[test]
fn sanitize_trims_whitespace_and_leading_trailing_dashes() {
    assert_eq!(sanitize_filename("  hello  "), Some("hello".to_string()));
    // Leading invalid chars turn into leading dashes that get trimmed
    assert_eq!(sanitize_filename(":hello:"), Some("hello".to_string()));
}

#[test]
fn sanitize_rejects_empty_and_all_invalid() {
    assert_eq!(sanitize_filename(""), None);
    assert_eq!(sanitize_filename("   "), None);
    assert_eq!(sanitize_filename(":::"), None);
    assert_eq!(sanitize_filename("???"), None);
}

#[test]
fn sanitize_never_ends_a_stem_in_a_dot_space_or_dash() {
    for (value, stem) in [
        ("Ethiopia.", "Ethiopia"),
        ("Ethiopia .", "Ethiopia"),
        ("Foo -.", "Foo"),
        ("Foo. - .", "Foo"),
        ("Foo:.", "Foo"),
        ("Foo..", "Foo"),
        ("v1.2", "v1.2"),
    ] {
        assert_eq!(sanitize_filename(value).as_deref(), Some(stem), "{value:?}");
    }
    for value in ["...", ". -", "-."] {
        assert_eq!(sanitize_filename(value), None, "{value:?}");
    }
}

#[test]
fn sanitize_turns_a_control_character_into_a_dash() {
    assert_eq!(sanitize_filename("Foo\tBar").as_deref(), Some("Foo-Bar"));
    assert_eq!(sanitize_filename("Foo\n").as_deref(), Some("Foo"));
    assert_eq!(
        sanitize_filename("Foo\u{1}\u{1f}Bar\u{7}").as_deref(),
        Some("Foo-Bar")
    );
    assert_eq!(sanitize_filename("\u{1}"), None);
}

#[test]
fn sanitize_refuses_a_device_name_with_or_without_an_extension() {
    for value in [
        "CON",
        "con",
        "CON.txt",
        "nul.tar.gz",
        "Com1.md",
        "lpt9.x",
        "CON.",
        "aux .",
        "PRN:",
    ] {
        assert_eq!(sanitize_filename(value), None, "{value:?}");
    }
    for value in [
        "Console.txt",
        "CONFIG",
        "COM10",
        "Icon.png",
        "CON-tent",
        "LPT",
    ] {
        assert_eq!(
            sanitize_filename(value).as_deref(),
            Some(value),
            "{value:?}"
        );
    }
}

#[test]
fn is_existing_option_case_insensitive() {
    let opts = vec!["Ethiopia Guji".to_string(), "Kenya".to_string()];
    assert!(is_existing_option("ethiopia guji", &opts));
    assert!(is_existing_option("KENYA", &opts));
    assert!(is_existing_option("Ethiopia Guji", &opts));
    assert!(!is_existing_option("Colombia", &opts));
}

#[test]
fn is_existing_option_empty_list() {
    assert!(!is_existing_option("anything", &[]));
}

#[test]
fn is_existing_option_trims_whitespace() {
    let opts = vec!["Kenya".to_string()];
    assert!(is_existing_option("  Kenya  ", &opts));
}

#[test]
fn build_note_content_minimal_frontmatter() {
    let content = build_note_content("2026-04-02");
    assert_eq!(content, "---\ndate: 2026-04-02\n---\n");
}

#[test]
fn note_vault_path_joins() {
    assert_eq!(
        note_vault_path("beans", "Ethiopia Guji"),
        "beans/Ethiopia Guji.md"
    );
}

#[test]
fn note_vault_path_strips_trailing_slash() {
    assert_eq!(note_vault_path("beans/", "Kenya"), "beans/Kenya.md");
}

// ── Integration tests for `run()` ────────────────────────────────────────────

/// A config with no templates. `run` reads templates only to find a field's
/// archive table, and these fields have no `create_template`.
fn no_templates() -> Config {
    Config::from_toml(
        "[vault]\nbase_path = \"/tmp/vault\"\n\n[modules.m]\nmode = \"create\"\npath = \"m.md\"\n\n[[modules.m.fields]]\nname = \"t\"\nfield_type = \"text\"\nprompt = \"T\"\n",
    )
    .unwrap()
}

fn make_transport(base: &std::path::Path) -> Transport {
    Transport::Fs(FsWriter::new(base.to_path_buf()))
}

fn make_module_with_field(field: FieldConfig) -> ModuleConfig {
    ModuleConfig {
        mode: WriteMode::Create,
        path: "out/{date}.md".to_string(),
        append_under_header: None,
        append_template: None,
        fields: vec![field],
        display_name: None,
        callout_type: None,
        icon: None,
        daily_link: None,
        append_shallow: None,
        mobile_visible: None,
        preset_axes: Vec::new(),
        base_path: None,
        platform: None,
        frontmatter: None,
        frontmatter_date_format: None,
        post_write_shell: None,
        post_write_shell_on_serve: None,
        priors: None,
    }
}

fn dynamic_field(name: &str, source: &str, allow_create: bool) -> FieldConfig {
    FieldConfig {
        name: name.to_string(),
        field_type: FieldType::DynamicSelect,
        prompt: name.to_string(),
        required: None,
        default: None,
        options: None,
        source: Some(source.to_string()),
        target: None,
        sub_fields: None,
        callout: None,
        callout_title: None,
        allow_create: Some(allow_create),
        wikilink: None,
        create_template: None,
        post_create_command: None,
        show_when: None,
        icon: None,
        preset_exclude: None,
        list: false,
        unit: None,
        goal: None,
        format: None,
        order: None,
    }
}

#[tokio::test]
async fn novel_value_creates_note() {
    let dir = tempdir().unwrap();
    let transport = make_transport(dir.path());
    let mut cache = Cache::load_from(dir.path().join("state.json"));

    let module = make_module_with_field(dynamic_field("bean", "beans", true));

    let mut field_values = HashMap::new();
    field_values.insert("bean".to_string(), "Ethiopia Guji".to_string());

    let field_options: HashMap<String, Vec<String>> = HashMap::new();

    let created = pour::autocreate::run(
        &no_templates(),
        &module,
        &field_values,
        &field_options,
        &transport,
        &mut cache,
        "2026-04-02",
        &mut Vec::new(),
        &mut Vec::new(),
    )
    .await;

    assert_eq!(created.len(), 1);
    assert_eq!(created[0].vault_path, "beans/Ethiopia Guji.md");
    assert_eq!(created[0].value, "Ethiopia Guji");

    // File should exist with correct content
    let file_path = dir.path().join("beans").join("Ethiopia Guji.md");
    assert!(file_path.exists(), "note file should be created");
    let content = std::fs::read_to_string(&file_path).unwrap();
    assert_eq!(content, "---\ndate: 2026-04-02\n---\n");
}

#[tokio::test]
async fn existing_value_does_not_create_note() {
    let dir = tempdir().unwrap();
    let transport = make_transport(dir.path());
    let mut cache = Cache::load_from(dir.path().join("state.json"));

    let module = make_module_with_field(dynamic_field("bean", "beans", true));

    let mut field_values = HashMap::new();
    field_values.insert("bean".to_string(), "Ethiopia Guji".to_string());

    let mut field_options = HashMap::new();
    field_options.insert(
        "bean".to_string(),
        vec!["Ethiopia Guji".to_string(), "Kenya".to_string()],
    );

    let created = pour::autocreate::run(
        &no_templates(),
        &module,
        &field_values,
        &field_options,
        &transport,
        &mut cache,
        "2026-04-02",
        &mut Vec::new(),
        &mut Vec::new(),
    )
    .await;

    assert!(
        created.is_empty(),
        "existing value should not trigger creation"
    );
    let file_path = dir.path().join("beans").join("Ethiopia Guji.md");
    assert!(!file_path.exists());
}

#[tokio::test]
async fn case_insensitive_duplicate_not_created() {
    let dir = tempdir().unwrap();
    let transport = make_transport(dir.path());
    let mut cache = Cache::load_from(dir.path().join("state.json"));

    let module = make_module_with_field(dynamic_field("bean", "beans", true));

    let mut field_values = HashMap::new();
    // User typed lowercase; option stored with title case
    field_values.insert("bean".to_string(), "ethiopia guji".to_string());

    let mut field_options = HashMap::new();
    field_options.insert("bean".to_string(), vec!["Ethiopia Guji".to_string()]);

    let created = pour::autocreate::run(
        &no_templates(),
        &module,
        &field_values,
        &field_options,
        &transport,
        &mut cache,
        "2026-04-02",
        &mut Vec::new(),
        &mut Vec::new(),
    )
    .await;

    assert!(
        created.is_empty(),
        "case-insensitive match should not trigger creation"
    );
}

#[tokio::test]
async fn allow_create_false_does_not_create() {
    let dir = tempdir().unwrap();
    let transport = make_transport(dir.path());
    let mut cache = Cache::load_from(dir.path().join("state.json"));

    let module = make_module_with_field(dynamic_field("bean", "beans", false));

    let mut field_values = HashMap::new();
    field_values.insert("bean".to_string(), "Novel Bean".to_string());

    let field_options: HashMap<String, Vec<String>> = HashMap::new();

    let created = pour::autocreate::run(
        &no_templates(),
        &module,
        &field_values,
        &field_options,
        &transport,
        &mut cache,
        "2026-04-02",
        &mut Vec::new(),
        &mut Vec::new(),
    )
    .await;

    assert!(
        created.is_empty(),
        "allow_create=false should not create notes"
    );
}

#[tokio::test]
async fn cache_updated_after_creation() {
    let dir = tempdir().unwrap();
    let transport = make_transport(dir.path());
    let mut cache = Cache::load_from(dir.path().join("state.json"));
    // Seed the cache with existing values
    cache.set("beans", vec!["Kenya".to_string()]);

    let module = make_module_with_field(dynamic_field("bean", "beans", true));

    let mut field_values = HashMap::new();
    field_values.insert("bean".to_string(), "Ethiopia".to_string());

    let field_options: HashMap<String, Vec<String>> = HashMap::new();

    let created = pour::autocreate::run(
        &no_templates(),
        &module,
        &field_values,
        &field_options,
        &transport,
        &mut cache,
        "2026-04-02",
        &mut Vec::new(),
        &mut Vec::new(),
    )
    .await;

    assert_eq!(created.len(), 1);

    // Cache should now contain both "Kenya" and "Ethiopia"
    let cached = cache
        .get("beans")
        .expect("cache should have entry for 'beans'");
    assert!(cached.contains(&"Kenya".to_string()));
    assert!(cached.contains(&"Ethiopia".to_string()));
}

#[tokio::test]
async fn transport_error_does_not_block_and_returns_empty() {
    // Create a read-only directory to force transport failure.
    // On Windows, read-only on a directory doesn't prevent writes, so instead
    // we test by pointing source at a path with a name that can't be created
    // (e.g. source is empty string — which means no source configured).
    let dir = tempdir().unwrap();
    let transport = make_transport(dir.path());
    let mut cache = Cache::load_from(dir.path().join("state.json"));

    // Field with no source — run() skips it and returns empty
    let field = FieldConfig {
        name: "bean".to_string(),
        field_type: FieldType::DynamicSelect,
        prompt: "bean".to_string(),
        required: None,
        default: None,
        options: None,
        source: None, // no source — should be skipped
        target: None,
        sub_fields: None,
        callout: None,
        callout_title: None,
        allow_create: Some(true),
        wikilink: None,
        create_template: None,
        post_create_command: None,
        show_when: None,
        icon: None,
        preset_exclude: None,
        list: false,
        unit: None,
        goal: None,
        format: None,
        order: None,
    };
    let module = make_module_with_field(field);

    let mut field_values = HashMap::new();
    field_values.insert("bean".to_string(), "Novel".to_string());

    let field_options: HashMap<String, Vec<String>> = HashMap::new();

    let created = pour::autocreate::run(
        &no_templates(),
        &module,
        &field_values,
        &field_options,
        &transport,
        &mut cache,
        "2026-04-02",
        &mut Vec::new(),
        &mut Vec::new(),
    )
    .await;

    // Field with no source is skipped — no panic, no block
    assert!(created.is_empty());
}

#[tokio::test]
async fn empty_value_not_created() {
    let dir = tempdir().unwrap();
    let transport = make_transport(dir.path());
    let mut cache = Cache::load_from(dir.path().join("state.json"));

    let module = make_module_with_field(dynamic_field("bean", "beans", true));

    let mut field_values = HashMap::new();
    field_values.insert("bean".to_string(), "".to_string());

    let field_options: HashMap<String, Vec<String>> = HashMap::new();

    let created = pour::autocreate::run(
        &no_templates(),
        &module,
        &field_values,
        &field_options,
        &transport,
        &mut cache,
        "2026-04-02",
        &mut Vec::new(),
        &mut Vec::new(),
    )
    .await;

    assert!(
        created.is_empty(),
        "empty value should not trigger creation"
    );
}

#[tokio::test]
async fn sanitized_form_matches_existing_option() {
    // If the user types "foo:bar" and "foo-bar" already exists in options,
    // no duplicate note should be created.
    let dir = tempdir().unwrap();
    let transport = make_transport(dir.path());
    let mut cache = Cache::load_from(dir.path().join("state.json"));

    let module = make_module_with_field(dynamic_field("bean", "beans", true));

    let mut field_values = HashMap::new();
    field_values.insert("bean".to_string(), "foo:bar".to_string());

    let mut field_options = HashMap::new();
    field_options.insert("bean".to_string(), vec!["foo-bar".to_string()]);

    let created = pour::autocreate::run(
        &no_templates(),
        &module,
        &field_values,
        &field_options,
        &transport,
        &mut cache,
        "2026-04-02",
        &mut Vec::new(),
        &mut Vec::new(),
    )
    .await;

    assert!(
        created.is_empty(),
        "sanitized form matching existing option should not trigger creation"
    );
    let file_path = dir.path().join("beans").join("foo-bar.md");
    assert!(!file_path.exists());
}

#[tokio::test]
async fn windows_reserved_name_not_created() {
    let dir = tempdir().unwrap();
    let transport = make_transport(dir.path());
    let mut cache = Cache::load_from(dir.path().join("state.json"));

    let module = make_module_with_field(dynamic_field("bean", "beans", true));

    let mut field_values = HashMap::new();
    field_values.insert("bean".to_string(), "CON".to_string());

    let field_options: HashMap<String, Vec<String>> = HashMap::new();

    let created = pour::autocreate::run(
        &no_templates(),
        &module,
        &field_values,
        &field_options,
        &transport,
        &mut cache,
        "2026-04-02",
        &mut Vec::new(),
        &mut Vec::new(),
    )
    .await;

    assert!(
        created.is_empty(),
        "Windows reserved name should not trigger creation"
    );
}

// ── Names that exist today, under the #71 sanitizer ──────────────────────────

/// What `run` does with `value` typed into a `beans` field whose on-shelf
/// options are `options`: the notes it created, the deferred stderr lines, and
/// the vault, which starts empty. The options are an invented listing, so no
/// test here writes the names it lists.
async fn run_on_shelf(
    value: &str,
    options: &[&str],
) -> (
    Vec<pour::autocreate::AutoCreatedNote>,
    Vec<String>,
    tempfile::TempDir,
) {
    let dir = tempdir().unwrap();
    let transport = make_transport(dir.path());
    let mut cache = Cache::load_from(dir.path().join("state.json"));
    let module = make_module_with_field(dynamic_field("bean", "beans", true));
    let field_values = HashMap::from([("bean".to_string(), value.to_string())]);
    let field_options = HashMap::from([(
        "bean".to_string(),
        options.iter().map(|o| o.to_string()).collect::<Vec<_>>(),
    )]);
    let mut stderr = Vec::new();
    let created = pour::autocreate::run(
        &no_templates(),
        &module,
        &field_values,
        &field_options,
        &transport,
        &mut cache,
        "2026-12-09",
        &mut stderr,
        &mut Vec::new(),
    )
    .await;
    (created, stderr, dir)
}

#[tokio::test]
async fn typing_a_name_with_a_trailing_dot_matches_the_note_an_earlier_pour_made() {
    // `Foo..md` on the shelf, which the old sanitizer created for `Foo.`.
    let (created, stderr, dir) = run_on_shelf("Foo.", &["Foo.", "Kenya"]).await;
    assert!(created.is_empty(), "{created:?}");
    assert!(stderr.is_empty(), "{stderr:?}");
    assert!(!dir.path().join("beans").exists());
}

#[tokio::test]
async fn a_trailing_dot_no_longer_makes_a_second_note_beside_its_plain_name() {
    // Before #71 this created `Foo..md` beside `Foo.md`.
    let (created, stderr, dir) = run_on_shelf("Foo.", &["Foo"]).await;
    assert!(created.is_empty(), "{created:?}");
    assert!(stderr.is_empty(), "{stderr:?}");
    assert!(!dir.path().join("beans").exists());
}

#[tokio::test]
async fn selecting_a_listed_device_name_creates_nothing_and_says_nothing() {
    // `CON.txt.md` can exist on Linux. The listed name matches before its
    // stem is refused, so no "auto-create skipped" line goes out.
    let (created, stderr, dir) = run_on_shelf("CON.txt", &["CON.txt"]).await;
    assert!(created.is_empty(), "{created:?}");
    assert!(stderr.is_empty(), "{stderr:?}");
    assert!(!dir.path().join("beans").exists());
}

#[tokio::test]
async fn an_unlisted_device_name_is_skipped_with_a_line() {
    let (created, stderr, _dir) = run_on_shelf("con.txt", &["Kenya"]).await;
    assert!(created.is_empty(), "{created:?}");
    assert_eq!(stderr.len(), 1, "{stderr:?}");
    assert!(stderr[0].contains("auto-create skipped"), "{stderr:?}");
}

#[tokio::test]
async fn a_new_name_with_a_trailing_dot_creates_the_note_without_it() {
    let (created, _stderr, dir) = run_on_shelf("Ethiopia.", &["Kenya"]).await;
    assert_eq!(created.len(), 1);
    assert_eq!(created[0].vault_path, "beans/Ethiopia.md");
    assert_eq!(created[0].value, "Ethiopia.");
    assert!(dir.path().join("beans/Ethiopia.md").exists());
}

#[tokio::test]
async fn a_name_found_only_through_the_old_stem_no_longer_matches() {
    // The old sanitizer turned `Foo:.` into `Foo-.`, the name on the shelf.
    // The new one gives `Foo`, and matching never tries the old stem.
    let (created, _stderr, dir) = run_on_shelf("Foo:.", &["Foo-."]).await;
    assert_eq!(created.len(), 1, "{created:?}");
    assert_eq!(created[0].vault_path, "beans/Foo.md");
    assert!(dir.path().join("beans/Foo.md").exists());
}

// ── build_templated_note_content tests ─────────────────────────────────────

fn make_template() -> TemplateConfig {
    TemplateConfig {
        path: "Coffee/Beans/{{name}}.md".to_string(),
        fields: vec![
            TemplateFieldConfig {
                name: "origin".to_string(),
                field_type: TemplateFieldType::Text,
                prompt: "Origin".to_string(),
                options: None,
                default: None,
                allow_create: None,
                format: None,
            },
            TemplateFieldConfig {
                name: "roast".to_string(),
                field_type: TemplateFieldType::StaticSelect,
                prompt: "Roast level".to_string(),
                options: Some(vec![
                    "Light".to_string(),
                    "Medium".to_string(),
                    "Dark".to_string(),
                ]),
                default: Some("Medium".to_string()),
                allow_create: None,
                format: None,
            },
            TemplateFieldConfig {
                name: "rating".to_string(),
                field_type: TemplateFieldType::Number,
                prompt: "Rating".to_string(),
                options: None,
                default: None,
                allow_create: None,
                format: None,
            },
        ],
        archive: None,
    }
}

#[test]
fn templated_content_all_fields_present() {
    let template = make_template();
    let mut values = HashMap::new();
    values.insert("origin".to_string(), "Guji Zone".to_string());
    values.insert("roast".to_string(), "Light".to_string());
    values.insert("rating".to_string(), "9".to_string());

    let content = build_templated_note_content(&template, "Ethiopia Guji", &values, "2026-04-02");
    // "9" is quoted because format_value quotes numeric-looking strings for YAML safety
    assert_eq!(
        content,
        "---\ndate: 2026-04-02\nname: Ethiopia Guji\norigin: Guji Zone\nroast: Light\nrating: \"9\"\n---\n"
    );
}

#[test]
fn a_template_without_an_archive_table_writes_the_note_it_always_wrote() {
    let template = make_template();
    let mut values = HashMap::new();
    values.insert("origin".to_string(), "Guji Zone".to_string());
    values.insert("rating".to_string(), "9".to_string());

    let content = new_note_content(&template, "Ethiopia Guji", &values, "2026-04-02").unwrap();
    assert_eq!(
        content,
        "---\ndate: 2026-04-02\nname: Ethiopia Guji\norigin: Guji Zone\nroast: Medium\nrating: \"9\"\n---\n"
    );
}

#[test]
fn templated_content_missing_value_uses_default() {
    let template = make_template();
    let mut values = HashMap::new();
    values.insert("origin".to_string(), "Kenya".to_string());
    // roast not provided — should use default "Medium"
    // rating not provided — no default, should be omitted

    let content = build_templated_note_content(&template, "Kenya AA", &values, "2026-04-02");
    assert!(content.contains("roast: Medium"), "should use default");
    assert!(
        !content.contains("rating:"),
        "no-default field should be omitted"
    );
}

#[test]
fn templated_content_missing_value_no_default_omitted() {
    let template = make_template();
    let values = HashMap::new(); // no values at all

    let content = build_templated_note_content(&template, "Test", &values, "2026-04-02");
    assert!(!content.contains("origin:"), "origin should be omitted");
    assert!(content.contains("roast: Medium"), "roast default used");
    assert!(!content.contains("rating:"), "rating should be omitted");
    assert!(content.contains("name: Test"));
    assert!(content.contains("date: 2026-04-02"));
}

#[test]
fn templated_content_empty_value_treated_as_missing() {
    let template = make_template();
    let mut values = HashMap::new();
    values.insert("origin".to_string(), "".to_string()); // empty = missing

    let content = build_templated_note_content(&template, "Test", &values, "2026-04-02");
    assert!(
        !content.contains("origin:"),
        "empty value should be omitted"
    );
}

#[test]
fn templated_content_yaml_special_chars_quoted() {
    let template = make_template();
    let mut values = HashMap::new();
    values.insert("origin".to_string(), "yes".to_string()); // YAML reserved word

    let content = build_templated_note_content(&template, "Test: Bean", &values, "2026-04-02");
    assert!(
        content.contains(r#"name: "Test: Bean""#),
        "colon in name should be quoted: {content}"
    );
    assert!(
        content.contains(r#"origin: "yes""#),
        "YAML reserved word should be quoted: {content}"
    );
}

#[test]
fn templated_content_field_ordering() {
    let template = make_template();
    let mut values = HashMap::new();
    values.insert("origin".to_string(), "A".to_string());
    values.insert("roast".to_string(), "B".to_string());
    values.insert("rating".to_string(), "1".to_string());

    let content = build_templated_note_content(&template, "X", &values, "2026-04-02");
    let date_pos = content.find("date:").unwrap();
    let name_pos = content.find("name:").unwrap();
    let origin_pos = content.find("origin:").unwrap();
    let roast_pos = content.find("roast:").unwrap();
    let rating_pos = content.find("rating:").unwrap();
    assert!(date_pos < name_pos);
    assert!(name_pos < origin_pos);
    assert!(origin_pos < roast_pos);
    assert!(roast_pos < rating_pos);
}

// ── resolve_template_path tests ────────────────────────────────────────────

/// A `brewer` template at `path`, with a `category` select and a `brand` text
/// field that defaults to "Hario".
fn path_template(path: &str) -> TemplateConfig {
    let field = |name: &str, field_type, default: Option<&str>| TemplateFieldConfig {
        name: name.to_string(),
        field_type,
        prompt: name.to_string(),
        options: None,
        default: default.map(str::to_string),
        allow_create: None,
        format: None,
    };
    TemplateConfig {
        path: path.to_string(),
        fields: vec![
            field("category", TemplateFieldType::StaticSelect, None),
            field("brand", TemplateFieldType::Text, Some("Hario")),
        ],
        archive: None,
    }
}

fn values(pairs: &[(&str, &str)]) -> HashMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

fn resolve(path: &str, name: &str, now: chrono::DateTime<chrono::Local>) -> Option<String> {
    resolve_template_path(&path_template(path), name, &HashMap::new(), now)
}

fn resolve_with(path: &str, name: &str, pairs: &[(&str, &str)]) -> Option<String> {
    resolve_template_path(
        &path_template(path),
        name,
        &values(pairs),
        chrono::Local::now(),
    )
}

#[test]
fn resolve_path_basic_substitution() {
    let result = resolve("Beans/{{name}}.md", "Ethiopia Guji", chrono::Local::now());
    assert_eq!(result, Some("Beans/Ethiopia Guji.md".to_string()));
}

#[test]
fn resolve_path_sanitization_applied() {
    let result = resolve("Beans/{{name}}.md", "foo:bar", chrono::Local::now());
    assert_eq!(result, Some("Beans/foo-bar.md".to_string()));
}

#[test]
fn resolve_path_sanitization_failure_returns_none() {
    assert_eq!(
        resolve("Beans/{{name}}.md", "CON", chrono::Local::now()),
        None
    );
}

#[test]
fn resolve_path_empty_name_returns_none() {
    assert_eq!(resolve("Beans/{{name}}.md", "", chrono::Local::now()), None);
}

#[test]
fn resolve_path_strftime_expansion() {
    let now = chrono::Local::now();
    let result = resolve("Beans/%Y/{{name}}.md", "Test", now).unwrap();
    let year = now.format("%Y").to_string();
    assert!(
        result.contains(&year),
        "path should contain current year {year}: {result}"
    );
}

#[test]
fn resolve_path_multiple_name_placeholders() {
    let result = resolve("{{name}}/{{name}}.md", "Test", chrono::Local::now()).unwrap();
    assert_eq!(result, "Test/Test.md");
}

#[test]
fn resolve_path_percent_in_name_not_expanded_as_strftime() {
    // A user typing "Ethiopia %Y Blend" should NOT have %Y expanded to the year
    let result = resolve(
        "Beans/{{name}}.md",
        "Ethiopia %Y Blend",
        chrono::Local::now(),
    )
    .unwrap();
    assert_eq!(result, "Beans/Ethiopia %Y Blend.md");
}

#[test]
fn resolve_path_substitutes_a_field_token() {
    assert_eq!(
        resolve_with(
            "Brewers/{{category}}/{{name}}.md",
            "V60",
            &[("category", "Pour Over")]
        ),
        Some("Brewers/Pour Over/V60.md".to_string())
    );
}

#[test]
fn resolve_path_falls_back_to_the_field_default() {
    for pairs in [&[][..], &[("brand", "")], &[("brand", "  ")]] {
        assert_eq!(
            resolve_with("Brewers/{{brand}}/{{name}}.md", "V60", pairs),
            Some("Brewers/Hario/V60.md".to_string()),
            "{pairs:?}"
        );
    }
}

#[test]
fn resolve_path_sanitizes_field_values_into_one_segment() {
    assert_eq!(
        resolve_with(
            "B/{{category}}/{{name}}.md",
            "V60",
            &[("category", "a/b\\c")]
        ),
        Some("B/a-b-c/V60.md".to_string())
    );
}

#[test]
fn resolve_path_refuses_a_field_value_it_cannot_use() {
    for bad in ["", " ", ".", "..", ".obsidian", "/", "CON"] {
        let pairs = &[("category", bad)];
        assert_eq!(
            resolve_with("B/{{category}}/{{name}}.md", "V60", pairs),
            None,
            "{bad:?}"
        );
        let template = path_template("B/{{category}}/{{name}}.md");
        let names: Vec<&str> = invalid_path_fields(&template, &values(pairs))
            .iter()
            .map(|f| f.name.as_str())
            .collect();
        assert_eq!(names, ["category"], "{bad:?}");
    }
}

#[test]
fn resolve_path_refuses_a_name_that_climbs_out_of_the_folder() {
    assert_eq!(resolve_with("B/{{name}}/{{name}}.md", "..", &[]), None);
}

#[test]
fn resolve_path_does_not_expand_tokens_inside_values() {
    assert_eq!(
        resolve_with(
            "B/{{category}}/{{name}}.md",
            "{{category}}",
            &[("category", "{{name}} %Y")]
        ),
        Some("B/{{name}} %Y/{{category}}.md".to_string())
    );
}

/// #58: chrono can't format these, and `to_string()` used to panic on them.
/// Since #61 the path goes through the module-path escaper, so the stray `%`
/// stays literal and the note is created.
#[test]
fn resolve_path_keeps_a_stray_percent_literal() {
    let now = specifier_now();
    assert_eq!(
        resolve("100% off/{{name}}.md", "V60", now),
        Some("100% off/V60.md".to_string())
    );
    assert_eq!(
        resolve("Log/%:x/{{name}}.md", "V60", now),
        Some("Log/%:x/V60.md".to_string())
    );
    // The [1.2.0] way to get a literal `%`, unchanged.
    assert_eq!(
        resolve("100%% off/{{name}}.md", "V60", now),
        Some("100% off/V60.md".to_string())
    );
}

/// A fixed time with a one-digit day and hour, so the padding forms differ
/// from the plain ones.
fn specifier_now() -> chrono::DateTime<chrono::Local> {
    use chrono::TimeZone;
    chrono::Local
        .with_ymd_and_hms(2026, 12, 9, 8, 5, 3)
        .unwrap()
}

/// Decision 4: every template path that resolved before #61 resolves to the
/// same place after it. The expected side is what the old code did, chrono
/// on the raw path with no escape pass, so it doesn't come from the new code.
#[test]
fn resolve_path_writes_where_it_did_before_the_escape_pass() {
    let now = specifier_now();
    for folder in [
        "%Y/%m/%d", "%F", "%j", "%q", "%-d", "%_d", "%0e", "%-H%M", "%%", "100%%", "%%j", "%:z",
        "%.3f", "%e-%b",
    ] {
        let path = format!("Log/{folder}/{{{{name}}}}.md");
        let before = now.format(&path).to_string().replace("{{name}}", "V60");
        assert_eq!(
            resolve(&path, "V60", now).as_deref(),
            Some(before.as_str()),
            "{path}"
        );
    }
    // A few spelled out, so the table above can't agree with itself by accident.
    assert_eq!(
        resolve("Log/%j/{{name}}.md", "V60", now).as_deref(),
        Some("Log/343/V60.md")
    );
    assert_eq!(
        resolve("Log/%-d/{{name}}.md", "V60", now).as_deref(),
        Some("Log/9/V60.md")
    );
    assert_eq!(
        resolve("Log/%%j/{{name}}.md", "V60", now).as_deref(),
        Some("Log/%j/V60.md")
    );
}

#[test]
fn resolve_path_never_panics_on_a_percent_specifier() {
    let now = chrono::Local::now();
    for c in ' '..='~' {
        let path = format!("Notes/%{c}/{{{{name}}}}.md");
        // Some or None, but no panic.
        let _ = resolve(&path, "V60", now);
    }
}

#[test]
fn invalid_path_fields_ignores_fields_the_path_does_not_use() {
    let template = path_template("Brewers/{{name}}.md");
    assert!(invalid_path_fields(&template, &HashMap::new()).is_empty());
}

#[tokio::test]
async fn create_new_note_never_replaces_an_existing_note() {
    let dir = tempdir().unwrap();
    let transport = Transport::Fs(FsWriter::new(dir.path().to_path_buf()));

    create_new_note(&transport, "B/Immersion/AeroPress.md", "first")
        .await
        .unwrap();
    let err = create_new_note(&transport, "B/Immersion/AeroPress.md", "second")
        .await
        .unwrap_err();

    // This wording comes from the read, before any write: the API transport's
    // create_file would overwrite.
    assert_eq!(
        err.to_string(),
        "a note already exists at B/Immersion/AeroPress.md"
    );
    let on_disk = std::fs::read_to_string(dir.path().join("B/Immersion/AeroPress.md")).unwrap();
    assert_eq!(on_disk, "first");
}

// ── format = "date" helpers ─────────────────────────────────────────────────

fn dated_template(default: Option<&str>) -> TemplateConfig {
    TemplateConfig {
        path: "Coffee/Beans/{{name}}.md".to_string(),
        fields: vec![
            TemplateFieldConfig {
                name: "origin".to_string(),
                field_type: TemplateFieldType::Text,
                prompt: "Origin".to_string(),
                options: None,
                default: None,
                allow_create: None,
                format: None,
            },
            TemplateFieldConfig {
                name: "roast_date".to_string(),
                field_type: TemplateFieldType::Text,
                prompt: "Roast date".to_string(),
                options: None,
                default: default.map(str::to_string),
                allow_create: None,
                format: Some(FieldFormat::Date),
            },
        ],
        archive: None,
    }
}

#[test]
fn iso_date_accepts_a_real_zero_padded_date() {
    assert!(is_iso_date("2026-09-11"));
    assert!(is_iso_date("2028-02-29"), "leap day in a leap year");
    assert!(
        is_iso_date(" 2026-09-11 "),
        "surrounding whitespace is ignored"
    );
}

#[test]
fn iso_date_rejects_other_shapes_and_impossible_dates() {
    for bad in [
        "2026-02-30",
        "2027-02-29",
        "2026-13-01",
        "2026-9-11",
        "2026-09-1",
        "09/11/2026",
        "07.15.2026",
        "2026/09/11",
        "+2026-09-11",
        "20260-09-11",
        "2026-09-11T00:00",
        "２０２６-09-11",
        "",
    ] {
        assert!(!is_iso_date(bad), "{bad:?} should fail");
    }
}

#[test]
fn format_accepts_empty_as_unknown() {
    assert!(format_accepts(FieldFormat::Date, ""));
    assert!(format_accepts(FieldFormat::Date, "   "));
    assert!(!format_accepts(FieldFormat::Date, "09/11/2026"));
}

#[test]
fn invalid_template_fields_reports_only_formatted_fields_that_fail() {
    let template = dated_template(None);
    let mut values = HashMap::new();
    values.insert("origin".to_string(), "09/11/2026".to_string()); // no format
    values.insert("roast_date".to_string(), "09/11/2026".to_string());

    let invalid = invalid_template_fields(&template, &values);
    assert_eq!(invalid.len(), 1);
    assert_eq!(invalid[0].0.name, "roast_date");
    assert_eq!(invalid[0].1, FieldFormat::Date);

    values.insert("roast_date".to_string(), "2026-09-11".to_string());
    assert!(invalid_template_fields(&template, &values).is_empty());

    values.remove("roast_date");
    assert!(
        invalid_template_fields(&template, &values).is_empty(),
        "an absent value passes"
    );
}

#[test]
fn templated_content_writes_a_formatted_value_trimmed() {
    let template = dated_template(None);
    let mut values = HashMap::new();
    values.insert("origin".to_string(), " Guji ".to_string());
    values.insert("roast_date".to_string(), " 2026-09-11\t".to_string());

    let content = build_templated_note_content(&template, "Kenya", &values, "2026-04-02");
    assert!(
        content.contains("\nroast_date: 2026-09-11\n"),
        "got:\n{content}"
    );
    // Fields without a format are written as before.
    let origin = format!(
        "\norigin: {}\n",
        pour::output::frontmatter::format_value(" Guji ")
    );
    assert!(content.contains(&origin), "got:\n{content}");
}

#[test]
fn templated_content_whitespace_only_date_falls_back_to_default() {
    let template = dated_template(Some("2026-01-01"));
    let mut values = HashMap::new();
    values.insert("roast_date".to_string(), "   ".to_string());

    let content = build_templated_note_content(&template, "Kenya", &values, "2026-04-02");
    assert!(
        content.contains("\nroast_date: 2026-01-01\n"),
        "got:\n{content}"
    );
}
