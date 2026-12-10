use chrono::{Local, TimeZone};
use pour::config::Config;
use pour::output::render_composite_table;
use pour::output::{CompositeData, apply_wikilink, write_append, write_create};
use pour::transport::Transport;
use std::collections::HashMap;
use tempfile::TempDir;

/// Build a Config with a create-mode module containing a wikilink field.
fn wikilink_config(base_path: &str) -> Config {
    let toml = format!(
        r####"
[vault]
base_path = "{base_path}"

[modules.brew]
mode = "create"
path = "Brew/note.md"
display_name = "Brew"

[[modules.brew.fields]]
name = "roaster"
field_type = "static_select"
prompt = "Roaster"
options = ["Onyx", "Stumptown"]
wikilink = true
list = true

[[modules.brew.fields]]
name = "origin"
field_type = "text"
prompt = "Origin"
wikilink = false

[[modules.brew.fields]]
name = "notes"
field_type = "textarea"
prompt = "Notes"
target = "body"
wikilink = true
"####
    );
    Config::from_toml(&toml).expect("test wikilink config should parse")
}

/// Build a Config with a create-mode module for testing pre-wrapped values.
fn wikilink_prewrapped_config(base_path: &str) -> Config {
    let toml = format!(
        r####"
[vault]
base_path = "{base_path}"

[modules.brew]
mode = "create"
path = "Brew/note.md"
display_name = "Brew"

[[modules.brew.fields]]
name = "roaster"
field_type = "text"
prompt = "Roaster"
wikilink = true
"####
    );
    Config::from_toml(&toml).expect("test pre-wrapped config should parse")
}

/// Build a Config with a create-mode coffee module pointing at a temp vault.
fn create_config(base_path: &str) -> Config {
    let toml = format!(
        r####"
[vault]
base_path = "{base_path}"

[modules.coffee]
mode = "create"
path = "Coffee/note.md"
display_name = "Coffee"

[[modules.coffee.fields]]
name = "brew_method"
field_type = "static_select"
prompt = "Brew method"
options = ["V60", "AeroPress"]
target = "frontmatter"

[[modules.coffee.fields]]
name = "rating"
field_type = "number"
prompt = "Rating"

[[modules.coffee.fields]]
name = "notes"
field_type = "textarea"
prompt = "Tasting notes"
"####
    );
    Config::from_toml(&toml).expect("test config should parse")
}

/// Build a Config with an append-mode journal module.
fn append_config(base_path: &str) -> Config {
    let toml = format!(
        r#####"
[vault]
base_path = "{base_path}"

[modules.me]
mode = "append"
path = "Journal/daily.md"
append_under_header = "## Log"
append_template = "#### {{{{time}}}}\n> [!note] {{{{title}}}}\n> {{{{body}}}}"
display_name = "Journal"

[[modules.me.fields]]
name = "body"
field_type = "textarea"
prompt = "What's on your mind?"
required = true
target = "body"
"#####
    );
    Config::from_toml(&toml).expect("test config should parse")
}

#[tokio::test]
async fn write_create_produces_file_with_frontmatter_and_body() {
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().to_str().unwrap().replace('\\', "/");
    let config = create_config(&base);
    let module = &config.modules["coffee"];

    // Create the target directory so the filesystem writer can write.
    std::fs::create_dir_all(tmp.path().join("Coffee")).unwrap();

    let transport = Transport::Fs(pour::transport::fs::FsWriter::new(tmp.path().to_path_buf()));

    let mut fields = HashMap::new();
    fields.insert("brew_method".to_string(), "V60".to_string());
    fields.insert("rating".to_string(), "4".to_string());
    fields.insert("notes".to_string(), "Fruity and bright.".to_string());

    let path = write_create(
        &transport,
        module,
        &fields,
        &CompositeData::new(),
        None,
        &HashMap::new(),
        &::std::collections::HashMap::new(),
        chrono::Local::now(),
    )
    .await
    .expect("write_create should succeed");

    assert_eq!(path, "Coffee/note.md");

    // Read the file back and verify structure.
    let content = std::fs::read_to_string(tmp.path().join("Coffee/note.md")).unwrap();

    assert!(
        content.starts_with("---\n"),
        "should start with frontmatter"
    );
    assert!(
        content.contains("brew_method: V60"),
        "should have brew_method in frontmatter"
    );
    assert!(
        content.contains("rating: \"4\""),
        "should have rating in frontmatter (quoted numeric)"
    );
    assert!(content.contains("date:"), "should have auto-injected date");

    // Notes is textarea -> body, should NOT be in frontmatter.
    // It should appear after the closing ---.
    let parts: Vec<&str> = content.splitn(3, "---\n").collect();
    assert!(
        parts.len() >= 3,
        "should have opening ---, frontmatter, closing ---"
    );
    let body = parts[2];
    assert!(
        body.contains("Fruity and bright."),
        "body should contain notes text, got: {body}"
    );
    // Notes should NOT be in the frontmatter section.
    let frontmatter_section = parts[1];
    assert!(
        !frontmatter_section.contains("notes"),
        "notes should not appear in frontmatter section"
    );
}

#[tokio::test]
async fn write_create_rejects_append_module() {
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().to_str().unwrap().replace('\\', "/");
    let config = append_config(&base);
    let module = &config.modules["me"];

    let transport = Transport::Fs(pour::transport::fs::FsWriter::new(tmp.path().to_path_buf()));
    let fields = HashMap::new();

    let result = write_create(
        &transport,
        module,
        &fields,
        &CompositeData::new(),
        None,
        &HashMap::new(),
        &::std::collections::HashMap::new(),
        chrono::Local::now(),
    )
    .await;
    assert!(result.is_err(), "write_create on append module should fail");
    assert!(
        result.unwrap_err().to_string().contains("non-create"),
        "error should mention non-create"
    );
}

#[tokio::test]
async fn write_append_inserts_rendered_template() {
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().to_str().unwrap().replace('\\', "/");
    let config = append_config(&base);
    let module = &config.modules["me"];

    // Create the daily note file that append will write into.
    let journal_dir = tmp.path().join("Journal");
    std::fs::create_dir_all(&journal_dir).unwrap();
    std::fs::write(journal_dir.join("daily.md"), "# Daily Note\n\n## Log\n\n").unwrap();

    let transport = Transport::Fs(pour::transport::fs::FsWriter::new(tmp.path().to_path_buf()));

    let mut fields = HashMap::new();
    fields.insert("body".to_string(), "Had a great morning.".to_string());

    let path = write_append(
        &transport,
        module,
        &fields,
        &CompositeData::new(),
        None,
        &HashMap::new(),
        &::std::collections::HashMap::new(),
        chrono::Local::now(),
    )
    .await
    .expect("write_append should succeed");

    assert_eq!(path, "Journal/daily.md");

    let content = std::fs::read_to_string(journal_dir.join("daily.md")).unwrap();
    assert!(
        content.contains("Had a great morning."),
        "appended content should contain body text, got: {content}"
    );
}

#[tokio::test]
async fn write_append_rejects_create_module() {
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().to_str().unwrap().replace('\\', "/");
    let config = create_config(&base);
    let module = &config.modules["coffee"];

    let transport = Transport::Fs(pour::transport::fs::FsWriter::new(tmp.path().to_path_buf()));
    let fields = HashMap::new();

    let result = write_append(
        &transport,
        module,
        &fields,
        &CompositeData::new(),
        None,
        &HashMap::new(),
        &::std::collections::HashMap::new(),
        chrono::Local::now(),
    )
    .await;
    assert!(result.is_err(), "write_append on create module should fail");
    assert!(
        result.unwrap_err().to_string().contains("non-append"),
        "error should mention non-append"
    );
}

#[tokio::test]
async fn wikilink_true_wraps_frontmatter_value() {
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().to_str().unwrap().replace('\\', "/");
    let config = wikilink_config(&base);
    let module = &config.modules["brew"];

    std::fs::create_dir_all(tmp.path().join("Brew")).unwrap();

    let transport = Transport::Fs(pour::transport::fs::FsWriter::new(tmp.path().to_path_buf()));

    let mut fields = HashMap::new();
    fields.insert("roaster".to_string(), "Onyx".to_string());
    fields.insert("origin".to_string(), "Ethiopia".to_string());

    write_create(
        &transport,
        module,
        &fields,
        &CompositeData::new(),
        None,
        &HashMap::new(),
        &::std::collections::HashMap::new(),
        chrono::Local::now(),
    )
    .await
    .expect("write_create should succeed");

    let content = std::fs::read_to_string(tmp.path().join("Brew/note.md")).unwrap();

    assert!(
        content.contains(r#"roaster: "[[Onyx]]""#),
        "wikilink=true field should be wrapped and quoted, got: {content}"
    );
    assert!(
        content.contains("origin: Ethiopia"),
        "wikilink=false field should be plain, got: {content}"
    );
}

#[tokio::test]
async fn wikilink_true_wraps_body_value() {
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().to_str().unwrap().replace('\\', "/");
    let config = wikilink_config(&base);
    let module = &config.modules["brew"];

    std::fs::create_dir_all(tmp.path().join("Brew")).unwrap();

    let transport = Transport::Fs(pour::transport::fs::FsWriter::new(tmp.path().to_path_buf()));

    let mut fields = HashMap::new();
    fields.insert("roaster".to_string(), "Onyx".to_string());
    fields.insert("notes".to_string(), "Very bright.".to_string());

    write_create(
        &transport,
        module,
        &fields,
        &CompositeData::new(),
        None,
        &HashMap::new(),
        &::std::collections::HashMap::new(),
        chrono::Local::now(),
    )
    .await
    .expect("write_create should succeed");

    let content = std::fs::read_to_string(tmp.path().join("Brew/note.md")).unwrap();

    let parts: Vec<&str> = content.splitn(3, "---\n").collect();
    let body = parts.get(2).copied().unwrap_or("");
    assert!(
        body.contains("[[Very bright.]]"),
        "wikilink=true textarea body should be wrapped, got body: {body}"
    );
}

#[tokio::test]
async fn wikilink_no_double_wrap() {
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().to_str().unwrap().replace('\\', "/");
    let config = wikilink_prewrapped_config(&base);
    let module = &config.modules["brew"];

    std::fs::create_dir_all(tmp.path().join("Brew")).unwrap();

    let transport = Transport::Fs(pour::transport::fs::FsWriter::new(tmp.path().to_path_buf()));

    let mut fields = HashMap::new();
    // Value is already wrapped
    fields.insert("roaster".to_string(), "[[Onyx]]".to_string());

    write_create(
        &transport,
        module,
        &fields,
        &CompositeData::new(),
        None,
        &HashMap::new(),
        &::std::collections::HashMap::new(),
        chrono::Local::now(),
    )
    .await
    .expect("write_create should succeed");

    let content = std::fs::read_to_string(tmp.path().join("Brew/note.md")).unwrap();

    // Should appear exactly once, not as [[[[Onyx]]]]
    assert!(
        content.contains(r#"roaster: "[[Onyx]]""#),
        "pre-wrapped value should not be double-wrapped, got: {content}"
    );
    assert!(
        !content.contains("[[[["),
        "should not double-wrap, got: {content}"
    );
}

#[tokio::test]
async fn wikilink_default_false_no_behavior_change() {
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().to_str().unwrap().replace('\\', "/");
    // The existing create_config has no wikilink field — default behavior
    let config = create_config(&base);
    let module = &config.modules["coffee"];

    std::fs::create_dir_all(tmp.path().join("Coffee")).unwrap();

    let transport = Transport::Fs(pour::transport::fs::FsWriter::new(tmp.path().to_path_buf()));

    let mut fields = HashMap::new();
    fields.insert("brew_method".to_string(), "V60".to_string());
    fields.insert("rating".to_string(), "4".to_string());

    write_create(
        &transport,
        module,
        &fields,
        &CompositeData::new(),
        None,
        &HashMap::new(),
        &::std::collections::HashMap::new(),
        chrono::Local::now(),
    )
    .await
    .expect("write_create should succeed");

    let content = std::fs::read_to_string(tmp.path().join("Coffee/note.md")).unwrap();

    assert!(
        content.contains("brew_method: V60"),
        "without wikilink, value should be plain, got: {content}"
    );
    assert!(
        !content.contains("[["),
        "without wikilink, no brackets should appear, got: {content}"
    );
}

#[tokio::test]
async fn wikilink_wraps_each_comma_separated_item() {
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().to_str().unwrap().replace('\\', "/");
    let config = wikilink_config(&base);
    let module = &config.modules["brew"];

    std::fs::create_dir_all(tmp.path().join("Brew")).unwrap();

    let transport = Transport::Fs(pour::transport::fs::FsWriter::new(tmp.path().to_path_buf()));

    let mut fields = HashMap::new();
    fields.insert("roaster".to_string(), "Onyx, Stumptown".to_string());

    write_create(
        &transport,
        module,
        &fields,
        &CompositeData::new(),
        None,
        &HashMap::new(),
        &::std::collections::HashMap::new(),
        chrono::Local::now(),
    )
    .await
    .expect("write_create should succeed");

    let content = std::fs::read_to_string(tmp.path().join("Brew/note.md")).unwrap();

    // Each item should be individually wrapped, producing a YAML list
    assert!(
        content.contains("[[Onyx]]") && content.contains("[[Stumptown]]"),
        "comma-separated values should each be wrapped individually, got: {content}"
    );
    assert!(
        !content.contains("[[Onyx, Stumptown]]"),
        "should not wrap the entire comma-separated string as one wikilink, got: {content}"
    );
}

#[tokio::test]
async fn write_create_skips_empty_body_section() {
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().to_str().unwrap().replace('\\', "/");
    let config = create_config(&base);
    let module = &config.modules["coffee"];

    std::fs::create_dir_all(tmp.path().join("Coffee")).unwrap();

    let transport = Transport::Fs(pour::transport::fs::FsWriter::new(tmp.path().to_path_buf()));

    // Only provide frontmatter fields, no body (notes is empty).
    let mut fields = HashMap::new();
    fields.insert("brew_method".to_string(), "AeroPress".to_string());
    fields.insert("rating".to_string(), "3".to_string());

    let _path = write_create(
        &transport,
        module,
        &fields,
        &CompositeData::new(),
        None,
        &HashMap::new(),
        &::std::collections::HashMap::new(),
        chrono::Local::now(),
    )
    .await
    .expect("write_create should succeed");

    let content = std::fs::read_to_string(tmp.path().join("Coffee/note.md")).unwrap();

    // Content should end with closing --- and a newline, no extra body.
    assert!(
        content.ends_with("---\n"),
        "with no body, content should end with ---\\n, got: {content}"
    );
}

/// Config with a field-level callout on a textarea field.
fn callout_field_config(base_path: &str) -> Config {
    let toml = format!(
        r####"
[vault]
base_path = "{base_path}"

[modules.test]
mode = "create"
path = "Test/note.md"

[[modules.test.fields]]
name = "title"
field_type = "text"
prompt = "Title"
target = "frontmatter"

[[modules.test.fields]]
name = "notes"
field_type = "textarea"
prompt = "Notes"
callout = "tip"
"####
    );
    Config::from_toml(&toml).expect("test config should parse")
}

#[tokio::test]
async fn write_create_wraps_body_in_callout() {
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().to_str().unwrap().replace('\\', "/");
    let config = callout_field_config(&base);
    let module = &config.modules["test"];

    std::fs::create_dir_all(tmp.path().join("Test")).unwrap();

    let transport = Transport::Fs(pour::transport::fs::FsWriter::new(tmp.path().to_path_buf()));

    let mut fields = HashMap::new();
    fields.insert("title".to_string(), "My Title".to_string());
    fields.insert("notes".to_string(), "Line one\nLine two".to_string());

    let _path = write_create(
        &transport,
        module,
        &fields,
        &CompositeData::new(),
        None,
        &HashMap::new(),
        &::std::collections::HashMap::new(),
        chrono::Local::now(),
    )
    .await
    .expect("write_create should succeed");

    let content = std::fs::read_to_string(tmp.path().join("Test/note.md")).unwrap();

    assert!(
        content.contains("> [!tip]"),
        "body should contain callout opener, got: {content}"
    );
    assert!(
        content.contains("> Line one"),
        "first line should be blockquoted, got: {content}"
    );
    assert!(
        content.contains("> Line two"),
        "second line should be blockquoted, got: {content}"
    );
}

// ── Visibility filtering tests ────────────────────────────────────────────────

/// Module with a conditional `extra` field gated on `kind = "special"`.
fn visibility_config(base_path: &str) -> Config {
    let toml = format!(
        r####"
[vault]
base_path = "{base_path}"

[modules.test]
mode = "create"
path = "Test/note.md"
display_name = "Test"

[[modules.test.fields]]
name = "kind"
field_type = "static_select"
prompt = "Kind"
options = ["normal", "special"]

[[modules.test.fields]]
name = "extra"
field_type = "text"
prompt = "Extra"
[modules.test.fields.show_when]
field = "kind"
equals = "special"

[[modules.test.fields]]
name = "notes"
field_type = "textarea"
prompt = "Notes"
[modules.test.fields.show_when]
field = "kind"
equals = "special"
"####
    );
    Config::from_toml(&toml).expect("visibility test config should parse")
}

#[tokio::test]
async fn hidden_field_excluded_from_frontmatter() {
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().to_str().unwrap().replace('\\', "/");
    let config = visibility_config(&base);
    let module = &config.modules["test"];

    std::fs::create_dir_all(tmp.path().join("Test")).unwrap();

    let transport = Transport::Fs(pour::transport::fs::FsWriter::new(tmp.path().to_path_buf()));

    // kind = "normal" so `extra` (show_when kind=special) is hidden
    let mut fields = HashMap::new();
    fields.insert("kind".to_string(), "normal".to_string());
    fields.insert("extra".to_string(), "should-not-appear".to_string());

    write_create(
        &transport,
        module,
        &fields,
        &CompositeData::new(),
        None,
        &HashMap::new(),
        &::std::collections::HashMap::new(),
        chrono::Local::now(),
    )
    .await
    .expect("write_create should succeed");

    let content = std::fs::read_to_string(tmp.path().join("Test/note.md")).unwrap();
    let parts: Vec<&str> = content.splitn(3, "---\n").collect();
    let frontmatter = parts.get(1).copied().unwrap_or("");

    assert!(
        !frontmatter.contains("extra"),
        "hidden field 'extra' should not appear in frontmatter, got: {frontmatter}"
    );
    assert!(
        !content.contains("should-not-appear"),
        "stale hidden value should not appear anywhere in output, got: {content}"
    );
}

#[tokio::test]
async fn visible_conditional_field_included_in_frontmatter() {
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().to_str().unwrap().replace('\\', "/");
    let config = visibility_config(&base);
    let module = &config.modules["test"];

    std::fs::create_dir_all(tmp.path().join("Test")).unwrap();

    let transport = Transport::Fs(pour::transport::fs::FsWriter::new(tmp.path().to_path_buf()));

    // kind = "special" so `extra` is visible
    let mut fields = HashMap::new();
    fields.insert("kind".to_string(), "special".to_string());
    fields.insert("extra".to_string(), "rare-value".to_string());

    write_create(
        &transport,
        module,
        &fields,
        &CompositeData::new(),
        None,
        &HashMap::new(),
        &::std::collections::HashMap::new(),
        chrono::Local::now(),
    )
    .await
    .expect("write_create should succeed");

    let content = std::fs::read_to_string(tmp.path().join("Test/note.md")).unwrap();
    let parts: Vec<&str> = content.splitn(3, "---\n").collect();
    let frontmatter = parts.get(1).copied().unwrap_or("");

    assert!(
        frontmatter.contains("extra: rare-value"),
        "visible conditional field 'extra' should appear in frontmatter, got: {frontmatter}"
    );
}

#[tokio::test]
async fn hidden_field_excluded_from_body() {
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().to_str().unwrap().replace('\\', "/");
    let config = visibility_config(&base);
    let module = &config.modules["test"];

    std::fs::create_dir_all(tmp.path().join("Test")).unwrap();

    let transport = Transport::Fs(pour::transport::fs::FsWriter::new(tmp.path().to_path_buf()));

    // kind = "normal" so `notes` textarea (show_when kind=special) is hidden
    let mut fields = HashMap::new();
    fields.insert("kind".to_string(), "normal".to_string());
    fields.insert("notes".to_string(), "ghost-body-text".to_string());

    write_create(
        &transport,
        module,
        &fields,
        &CompositeData::new(),
        None,
        &HashMap::new(),
        &::std::collections::HashMap::new(),
        chrono::Local::now(),
    )
    .await
    .expect("write_create should succeed");

    let content = std::fs::read_to_string(tmp.path().join("Test/note.md")).unwrap();
    let parts: Vec<&str> = content.splitn(3, "---\n").collect();
    let body = parts.get(2).copied().unwrap_or("");

    assert!(
        !body.contains("ghost-body-text"),
        "hidden textarea field should not appear in body, got: {body}"
    );
}

// ── Append mode: field-level callout wrapping ───────────────────────────────

fn append_callout_config(base_path: &str) -> Config {
    let toml = format!(
        r#####"
[vault]
base_path = "{base_path}"

[modules.test]
mode = "append"
path = "Journal/daily.md"
append_under_header = "## Log"
append_template = "#### Entry\n{{{{notes}}}}"

[[modules.test.fields]]
name = "notes"
field_type = "textarea"
prompt = "Notes"
callout = "tip"
"#####
    );
    Config::from_toml(&toml).expect("test config should parse")
}

#[tokio::test]
async fn write_append_wraps_body_in_field_callout() {
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().to_str().unwrap().replace('\\', "/");
    let config = append_callout_config(&base);
    let module = &config.modules["test"];

    // Create target file with the expected heading
    let journal_dir = tmp.path().join("Journal");
    std::fs::create_dir_all(&journal_dir).unwrap();
    std::fs::write(journal_dir.join("daily.md"), "## Log\n").unwrap();

    let transport = Transport::Fs(pour::transport::fs::FsWriter::new(tmp.path().to_path_buf()));

    let mut fields = HashMap::new();
    fields.insert("notes".to_string(), "Line one\nLine two".to_string());

    write_append(
        &transport,
        module,
        &fields,
        &CompositeData::new(),
        None,
        &HashMap::new(),
        &::std::collections::HashMap::new(),
        chrono::Local::now(),
    )
    .await
    .expect("write_append should succeed");

    let content = std::fs::read_to_string(journal_dir.join("daily.md")).unwrap();

    assert!(
        content.contains("> [!tip]"),
        "appended content should contain callout opener, got: {content}"
    );
    assert!(
        content.contains("> Line one"),
        "first line should be blockquoted, got: {content}"
    );
    assert!(
        content.contains("> Line two"),
        "second line should be blockquoted, got: {content}"
    );
}

#[tokio::test]
async fn write_append_callout_override_in_template() {
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().to_str().unwrap().replace('\\', "/");
    let config = append_callout_config(&base);
    let module = &config.modules["test"];

    let journal_dir = tmp.path().join("Journal");
    std::fs::create_dir_all(&journal_dir).unwrap();
    std::fs::write(journal_dir.join("daily.md"), "## Log\n").unwrap();

    let transport = Transport::Fs(pour::transport::fs::FsWriter::new(tmp.path().to_path_buf()));

    let mut fields = HashMap::new();
    fields.insert("notes".to_string(), "Important".to_string());

    let mut overrides = HashMap::new();
    overrides.insert("notes".to_string(), "warning".to_string());

    write_append(
        &transport,
        module,
        &fields,
        &CompositeData::new(),
        None,
        &overrides,
        &::std::collections::HashMap::new(),
        chrono::Local::now(),
    )
    .await
    .expect("write_append should succeed");

    let content = std::fs::read_to_string(journal_dir.join("daily.md")).unwrap();

    assert!(
        content.contains("> [!warning]"),
        "override should produce warning callout, got: {content}"
    );
    assert!(
        !content.contains("> [!tip]"),
        "config callout should not appear when overridden, got: {content}"
    );
}

// ── Multi-paragraph bodies stay inside the callout ──────────────────────────

/// The multi-paragraph body from the original bug report.
const BRIDGE_BODY: &str =
    "Para one line A.\nPara one line B.\n\nPara two after blank.\n\nPara three.";

/// Every body line as it must land: each one quoted, blank lines as `> `.
const BRIDGE_LINES: [&str; 6] = [
    "> Para one line A.",
    "> Para one line B.",
    "> ",
    "> Para two after blank.",
    "> ",
    "> Para three.",
];

/// Append-mode module shaped like the shipped `me` module: the callout comes
/// from `callout_type` and the body sits on a `> {{body}}` template line.
fn append_bridge_config(base_path: &str) -> Config {
    let toml = format!(
        r#####"
[vault]
base_path = "{base_path}"

[modules.me]
mode = "append"
path = "Journal/daily.md"
append_under_header = "## Log"
append_template = "#### T\n> [!{{{{callout}}}}] {{{{title}}}}\n> {{{{body}}}}"
callout_type = "note"

[[modules.me.fields]]
name = "title"
field_type = "text"
prompt = "Title"

[[modules.me.fields]]
name = "body"
field_type = "textarea"
prompt = "Body"
"#####
    );
    Config::from_toml(&toml).expect("test config should parse")
}

/// Write `body` through the template path (`write_append`, `Transport::Fs`)
/// and return the daily note's content.
async fn append_bridge_body(body: &str) -> String {
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().to_str().unwrap().replace('\\', "/");
    let config = append_bridge_config(&base);

    let journal_dir = tmp.path().join("Journal");
    std::fs::create_dir_all(&journal_dir).unwrap();
    std::fs::write(journal_dir.join("daily.md"), "# Daily\n\n## Log\n").unwrap();

    let transport = Transport::Fs(pour::transport::fs::FsWriter::new(tmp.path().to_path_buf()));
    let fields: HashMap<String, String> = [
        ("title".to_string(), "Morning".to_string()),
        ("body".to_string(), body.to_string()),
    ]
    .into();

    write_append(
        &transport,
        &config.modules["me"],
        &fields,
        &CompositeData::new(),
        None,
        &HashMap::new(),
        &HashMap::new(),
        Local::now(),
    )
    .await
    .expect("write_append should succeed");

    std::fs::read_to_string(journal_dir.join("daily.md")).unwrap()
}

/// Write `body` through the field-level path (create-mode textarea with
/// `callout = "tip"`) and return the note's content.
async fn create_callout_body(body: &str) -> String {
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().to_str().unwrap().replace('\\', "/");
    let config = callout_field_config(&base);
    std::fs::create_dir_all(tmp.path().join("Test")).unwrap();

    let transport = Transport::Fs(pour::transport::fs::FsWriter::new(tmp.path().to_path_buf()));
    let fields: HashMap<String, String> = [
        ("title".to_string(), "My Title".to_string()),
        ("notes".to_string(), body.to_string()),
    ]
    .into();

    write_create(
        &transport,
        &config.modules["test"],
        &fields,
        &CompositeData::new(),
        None,
        &HashMap::new(),
        &HashMap::new(),
        Local::now(),
    )
    .await
    .expect("write_create should succeed");

    std::fs::read_to_string(tmp.path().join("Test/note.md")).unwrap()
}

/// The quoted body lines of a note: every `>` line except the callout opener.
fn quoted_body_lines(content: &str) -> Vec<&str> {
    content
        .lines()
        .filter(|l| l.starts_with('>') && !l.starts_with("> [!"))
        .collect()
}

#[tokio::test]
async fn write_append_keeps_a_multi_paragraph_body_inside_the_callout() {
    let content = append_bridge_body(BRIDGE_BODY).await;

    let expected = format!("#### T\n> [!note] Morning\n{}", BRIDGE_LINES.join("\n"));
    assert!(
        content.contains(&expected),
        "every body line, blank ones included, should carry `> `, got:\n{content}"
    );
}

#[tokio::test]
async fn write_create_field_callout_quotes_every_paragraph() {
    let content = create_callout_body(BRIDGE_BODY).await;

    let expected = format!("> [!tip]\n{}", BRIDGE_LINES.join("\n"));
    assert!(
        content.contains(&expected),
        "every body line, blank ones included, should carry `> `, got:\n{content}"
    );
}

#[tokio::test]
async fn template_and_field_level_paths_quote_a_body_identically() {
    let crlf = BRIDGE_BODY.replace('\n', "\r\n");
    let trailing_one = format!("{BRIDGE_BODY}\n");
    let trailing_two = format!("{BRIDGE_BODY}\n\n");

    for body in [BRIDGE_BODY, crlf.as_str(), &trailing_one, &trailing_two] {
        let appended = append_bridge_body(body).await;
        let created = create_callout_body(body).await;
        assert!(
            quoted_body_lines(&created).len() >= BRIDGE_LINES.len(),
            "field-level path should quote the whole body {body:?}, got:\n{created}"
        );

        assert_eq!(
            quoted_body_lines(&appended),
            quoted_body_lines(&created),
            "both paths should emit the same quoted lines for body {body:?}"
        );
        assert!(
            !appended.contains('\r') && !created.contains('\r'),
            "no \\r may survive on a quoted line for body {body:?}"
        );
    }
}

// --- Icon frontmatter tests ---

fn icon_create_config(base_path: &str) -> Config {
    let toml = format!(
        r####"
[vault]
base_path = "{base_path}"

[modules.coffee]
mode = "create"
path = "Coffee/note.md"
icon = "☕"

[[modules.coffee.fields]]
name = "method"
field_type = "text"
prompt = "Method"
"####
    );
    Config::from_toml(&toml).expect("icon config should parse")
}

#[tokio::test]
async fn create_mode_includes_module_icon_in_frontmatter() {
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().to_str().unwrap().replace('\\', "/");
    let config = icon_create_config(&base);
    let module = &config.modules["coffee"];

    std::fs::create_dir_all(tmp.path().join("Coffee")).unwrap();

    let transport = Transport::Fs(pour::transport::fs::FsWriter::new(tmp.path().to_path_buf()));

    let mut values = HashMap::new();
    values.insert("method".to_string(), "V60".to_string());

    let path = write_create(
        &transport,
        module,
        &values,
        &CompositeData::new(),
        None,
        &HashMap::new(),
        &::std::collections::HashMap::new(),
        chrono::Local::now(),
    )
    .await
    .expect("write_create should succeed");

    let full_path = tmp.path().join(&path);
    let content = std::fs::read_to_string(full_path).unwrap();

    assert!(
        content.contains("icon: ☕"),
        "frontmatter should contain icon field, got:\n{content}"
    );
    // icon should come after date
    let date_pos = content.find("date:").expect("date field should exist");
    let icon_pos = content.find("icon:").expect("icon field should exist");
    assert!(
        icon_pos > date_pos,
        "icon should appear after date in frontmatter"
    );
}

// --- daily_link frontmatter tests ---

fn daily_link_config(base_path: &str) -> Config {
    let toml = format!(
        r####"
[vault]
base_path = "{base_path}"

[modules.note]
mode = "create"
path = "Notes/note.md"
daily_link = true

[[modules.note.fields]]
name = "title"
field_type = "text"
prompt = "Title"
"####
    );
    Config::from_toml(&toml).expect("daily_link config should parse")
}

fn daily_link_disabled_config(base_path: &str) -> Config {
    let toml = format!(
        r####"
[vault]
base_path = "{base_path}"

[modules.note]
mode = "create"
path = "Notes/note.md"

[[modules.note.fields]]
name = "title"
field_type = "text"
prompt = "Title"
"####
    );
    Config::from_toml(&toml).expect("daily_link disabled config should parse")
}

#[tokio::test]
async fn daily_link_injects_daily_frontmatter_key() {
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().to_str().unwrap().replace('\\', "/");
    let config = daily_link_config(&base);
    let module = &config.modules["note"];

    std::fs::create_dir_all(tmp.path().join("Notes")).unwrap();

    let transport = Transport::Fs(pour::transport::fs::FsWriter::new(tmp.path().to_path_buf()));

    let mut values = HashMap::new();
    values.insert("title".to_string(), "My Note".to_string());

    write_create(
        &transport,
        module,
        &values,
        &CompositeData::new(),
        Some("%Y%m%d"),
        &HashMap::new(),
        &::std::collections::HashMap::new(),
        chrono::Local::now(),
    )
    .await
    .expect("write_create should succeed");

    let content = std::fs::read_to_string(tmp.path().join("Notes/note.md")).unwrap();

    // daily key should exist and be a wikilink
    assert!(
        content.contains("daily: \"[["),
        "frontmatter should contain daily wikilink, got:\n{content}"
    );
    assert!(
        content.contains("]]\""),
        "daily wikilink should be closed, got:\n{content}"
    );
}

#[tokio::test]
async fn daily_link_uses_date_format_from_caller() {
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().to_str().unwrap().replace('\\', "/");
    let config = daily_link_config(&base);
    let module = &config.modules["note"];

    std::fs::create_dir_all(tmp.path().join("Notes")).unwrap();

    let transport = Transport::Fs(pour::transport::fs::FsWriter::new(tmp.path().to_path_buf()));

    let mut values = HashMap::new();
    values.insert("title".to_string(), "Formatted".to_string());

    write_create(
        &transport,
        module,
        &values,
        &CompositeData::new(),
        Some("%Y-%m-%d"),
        &HashMap::new(),
        &::std::collections::HashMap::new(),
        chrono::Local::now(),
    )
    .await
    .expect("write_create should succeed");

    let content = std::fs::read_to_string(tmp.path().join("Notes/note.md")).unwrap();

    // The date format %Y-%m-%d produces e.g. 2026-04-05 — confirm dashes are present
    let daily_line = content
        .lines()
        .find(|l| l.starts_with("daily:"))
        .expect("daily key should be present");
    assert!(
        daily_line.contains('-'),
        "date format with dashes should produce dashes in daily link, got: {daily_line}"
    );
}

#[tokio::test]
async fn daily_link_false_does_not_inject_daily_key() {
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().to_str().unwrap().replace('\\', "/");
    let config = daily_link_disabled_config(&base);
    let module = &config.modules["note"];

    std::fs::create_dir_all(tmp.path().join("Notes")).unwrap();

    let transport = Transport::Fs(pour::transport::fs::FsWriter::new(tmp.path().to_path_buf()));

    let mut values = HashMap::new();
    values.insert("title".to_string(), "No Daily".to_string());

    write_create(
        &transport,
        module,
        &values,
        &CompositeData::new(),
        Some("%Y%m%d"),
        &HashMap::new(),
        &::std::collections::HashMap::new(),
        chrono::Local::now(),
    )
    .await
    .expect("write_create should succeed");

    let content = std::fs::read_to_string(tmp.path().join("Notes/note.md")).unwrap();

    assert!(
        !content.contains("daily:"),
        "module without daily_link should not have daily key, got:\n{content}"
    );
}

#[tokio::test]
async fn daily_link_does_not_override_user_daily_field() {
    // If the user has a field named "daily", daily_link should not inject a duplicate.
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().to_str().unwrap().replace('\\', "/");

    let toml = format!(
        r####"
[vault]
base_path = "{base}"

[modules.note]
mode = "create"
path = "Notes/note.md"
daily_link = true

[[modules.note.fields]]
name = "daily"
field_type = "text"
prompt = "Daily"
"####
    );
    let config = Config::from_toml(&toml).expect("config with user daily field should parse");
    let module = &config.modules["note"];

    std::fs::create_dir_all(tmp.path().join("Notes")).unwrap();

    let transport = Transport::Fs(pour::transport::fs::FsWriter::new(tmp.path().to_path_buf()));

    let mut values = HashMap::new();
    values.insert("daily".to_string(), "[[custom]]".to_string());

    write_create(
        &transport,
        module,
        &values,
        &CompositeData::new(),
        Some("%Y%m%d"),
        &HashMap::new(),
        &::std::collections::HashMap::new(),
        chrono::Local::now(),
    )
    .await
    .expect("write_create should succeed");

    let content = std::fs::read_to_string(tmp.path().join("Notes/note.md")).unwrap();

    let daily_count = content.matches("daily:").count();
    assert_eq!(
        daily_count, 1,
        "should have exactly one daily key, got:\n{content}"
    );
    assert!(
        content.contains("[[custom]]"),
        "user-provided daily value should be preserved, got:\n{content}"
    );
}

// --- list flag + wikilink tests ---

#[test]
fn wikilink_comma_value_is_single_link_by_default() {
    // wikilink = true, list = false (default): the whole value wraps as one link.
    let result = apply_wikilink("tag1, tag2".to_string(), false);
    assert_eq!(
        result, "[[tag1, tag2]]",
        "list=false should wrap the whole value as one wikilink, got: {result}"
    );
}

#[test]
fn wikilink_comma_value_splits_when_list_true() {
    // wikilink = true, list = true: each comma-separated item gets its own link.
    let result = apply_wikilink("tag1, tag2".to_string(), true);
    assert_eq!(
        result, "[[tag1]], [[tag2]]",
        "list=true should split into individual wikilinks, got: {result}"
    );
}

// --- composite table unicode-width test ---

fn cjk_sub_fields() -> Vec<pour::config::SubFieldConfig> {
    let toml = r####"
[vault]
base_path = "/tmp"

[modules.c]
mode = "create"
path = "c.md"

[[modules.c.fields]]
name = "items"
field_type = "composite_array"
prompt = "Items"

[[modules.c.fields.sub_fields]]
name = "label"
field_type = "text"
prompt = "Label"

[[modules.c.fields.sub_fields]]
name = "count"
field_type = "number"
prompt = "Count"
"####;
    let config = Config::from_toml(toml).unwrap();
    config.modules["c"].fields[0].sub_fields.clone().unwrap()
}

#[test]
fn composite_table_width_accounts_for_cjk() {
    let subs = cjk_sub_fields();
    // CJK characters each occupy 2 display columns.
    let rows = vec![
        vec!["日本語".to_string(), "3".to_string()],
        vec!["ABC".to_string(), "1".to_string()],
    ];
    let table = render_composite_table(&subs, &rows);

    // The separator row width for the first column must be at least 6
    // (3 CJK chars × 2 display cols each), not 3 (byte/char count).
    // The separator line looks like: |---...-|---...-|
    // Extract the first column separator length by finding between the first two |.
    let sep_line = table
        .lines()
        .nth(1)
        .expect("table should have a separator row");
    // sep_line: |---------|-----|
    // First segment after leading | is the first column separator dashes.
    let first_col_sep = sep_line
        .trim_start_matches('|')
        .split('|')
        .next()
        .expect("separator should have column segment");
    // The dashes count (excluding the surrounding -) should be >= 6 for CJK content.
    let dash_count = first_col_sep.chars().filter(|&c| c == '-').count();
    assert!(
        dash_count >= 6,
        "CJK cell '日本語' (display width 6) should drive column width to at least 6 dashes, got {dash_count} in separator: {sep_line}"
    );

    // Also verify the CJK row itself is present and the cell text appears in the table.
    assert!(
        table.contains("日本語"),
        "CJK cell content should appear in table, got:\n{table}"
    );
}

// --- §10 regression: date: frontmatter must use captured_at, not server clock ---

#[tokio::test]
async fn write_create_date_frontmatter_uses_now_not_server_clock() {
    // This test locks the §10 regression: the `date:` frontmatter key must
    // reflect the `now` passed by the caller (captured_at-derived in the
    // server path), NOT `Local::now()` at write time.
    //
    // Use a fixed date from last week. If the frontmatter writer calls
    // `Local::now()` internally it will produce today's date, failing the
    // assertion.
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().to_str().unwrap().replace('\\', "/");
    let config = create_config(&base);
    let module = &config.modules["coffee"];

    std::fs::create_dir_all(tmp.path().join("Coffee")).unwrap();

    let transport = Transport::Fs(pour::transport::fs::FsWriter::new(tmp.path().to_path_buf()));

    // Build a fixed `now` representing "last week" (7 days ago at noon local).
    let today_naive = Local::now().date_naive();
    let last_week_naive = today_naive - chrono::Duration::days(7);
    let last_week_local = Local
        .from_local_datetime(&last_week_naive.and_hms_opt(12, 0, 0).unwrap())
        .single()
        .expect("noon last week is unambiguous");
    let expected_date = last_week_naive.format("%Y-%m-%d").to_string();

    let mut fields = HashMap::new();
    fields.insert("brew_method".to_string(), "V60".to_string());

    write_create(
        &transport,
        module,
        &fields,
        &CompositeData::new(),
        None,
        &HashMap::new(),
        &HashMap::new(),
        last_week_local, // pass past timestamp, not Local::now()
    )
    .await
    .expect("write_create should succeed");

    let content = std::fs::read_to_string(tmp.path().join("Coffee/note.md")).unwrap();

    // Extract the date: line from the frontmatter.
    let date_line = content
        .lines()
        .find(|l| l.starts_with("date:"))
        .expect("date: key must exist in frontmatter");

    assert_eq!(
        date_line,
        format!("date: {expected_date}"),
        "date: frontmatter must reflect the `now` param (captured_at), not server clock.\n\
         If this fails, Local::now() is still called inside the write path.\n\
         Content:\n{content}"
    );

    // Verify it is NOT today's date (belt-and-suspenders — catches regression).
    let today_str = today_naive.format("%Y-%m-%d").to_string();
    if expected_date != today_str {
        assert!(
            !date_line.contains(&today_str),
            "date: must NOT be today ({today_str}) when now is last week ({expected_date})"
        );
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Per-module root, static frontmatter, and frontmatter_date_format
// ─────────────────────────────────────────────────────────────────────────────

/// Fixed local timestamp: 2026-07-16 14:32:55.
fn toss_now() -> chrono::DateTime<Local> {
    Local.with_ymd_and_hms(2026, 7, 16, 14, 32, 55).unwrap()
}

/// A vault plus a `lyra` module rooted at `module_root`, shaped like the
/// shipped preset: datetime stamp, static frontmatter, `{{slug}}` filename.
fn lyra_config(vault: &str, module_root: &str) -> Config {
    let toml = format!(
        r####"
[vault]
base_path = "{vault}"

[modules.lyra]
mode = "create"
base_path = "{module_root}"
path = "inbox/%Y%m%d-%H%M%S{{{{slug}}}}.md"
frontmatter_date_format = "%Y-%m-%dT%H:%M"

[modules.lyra.frontmatter]
tags = ["lyra", "toss"]
cssclasses = ["mads-toss"]
author = "mads"

[[modules.lyra.fields]]
name = "kind"
field_type = "static_select"
prompt = "Kind"
options = ["musing", "vision"]

[[modules.lyra.fields]]
name = "title"
field_type = "text"
prompt = "Title"

[[modules.lyra.fields]]
name = "body"
field_type = "textarea"
prompt = "Body"
target = "body"
"####
    );
    Config::from_toml(&toml).expect("lyra test config should parse")
}

#[tokio::test]
async fn a_module_with_a_base_path_writes_outside_the_vault() {
    let vault = TempDir::new().unwrap();
    let inbox = TempDir::new().unwrap();
    let config = lyra_config(
        &vault.path().to_string_lossy().replace('\\', "/"),
        &inbox.path().to_string_lossy().replace('\\', "/"),
    );
    let module = &config.modules["lyra"];

    let transport = Transport::for_module(module).expect("module overrides the root");

    let mut values = HashMap::new();
    values.insert("kind".to_string(), "musing".to_string());
    values.insert("title".to_string(), "Peace vs Effort".to_string());
    values.insert("body".to_string(), "the thing I keep circling".to_string());

    let path = write_create(
        &transport,
        module,
        &values,
        &CompositeData::new(),
        None,
        &HashMap::new(),
        &HashMap::new(),
        toss_now(),
    )
    .await
    .expect("write should succeed");

    assert_eq!(path, "inbox/20260716-143255-peace-vs-effort.md");
    assert!(
        inbox.path().join(&path).exists(),
        "the note must land under the module root"
    );
    assert!(
        !vault.path().join(&path).exists(),
        "the note must NOT land in the vault"
    );
}

#[tokio::test]
async fn a_toss_has_the_canonical_frontmatter_shape() {
    let vault = TempDir::new().unwrap();
    let inbox = TempDir::new().unwrap();
    let config = lyra_config(
        &vault.path().to_string_lossy().replace('\\', "/"),
        &inbox.path().to_string_lossy().replace('\\', "/"),
    );
    let module = &config.modules["lyra"];
    let transport = Transport::for_module(module).unwrap();

    let mut values = HashMap::new();
    values.insert("kind".to_string(), "musing".to_string());
    values.insert("title".to_string(), "peace vs effort".to_string());
    values.insert("body".to_string(), "the thought".to_string());

    let path = write_create(
        &transport,
        module,
        &values,
        &CompositeData::new(),
        None,
        &HashMap::new(),
        &HashMap::new(),
        toss_now(),
    )
    .await
    .unwrap();

    let content = std::fs::read_to_string(inbox.path().join(&path)).unwrap();

    // The datetime is emitted UNQUOTED. Routing it through `format_value` would
    // quote it (the colon is YAML-special there) and diverge from every toss
    // already in the corpus. `2026-07-16T14:32` is a valid YAML plain scalar
    // because the colon is not followed by a space.
    assert_eq!(
        content,
        "---\n\
         date: 2026-07-16T14:32\n\
         kind: musing\n\
         title: peace vs effort\n\
         author: mads\n\
         cssclasses:\n  - mads-toss\n\
         tags:\n  - lyra\n  - toss\n\
         ---\n\
         \n\
         the thought\n"
    );
}

#[tokio::test]
async fn an_untitled_toss_drops_the_slug_and_the_title_key() {
    let vault = TempDir::new().unwrap();
    let inbox = TempDir::new().unwrap();
    let config = lyra_config(
        &vault.path().to_string_lossy().replace('\\', "/"),
        &inbox.path().to_string_lossy().replace('\\', "/"),
    );
    let module = &config.modules["lyra"];
    let transport = Transport::for_module(module).unwrap();

    let mut values = HashMap::new();
    values.insert("kind".to_string(), "musing".to_string());
    values.insert("body".to_string(), "quick thought".to_string());

    let path = write_create(
        &transport,
        module,
        &values,
        &CompositeData::new(),
        None,
        &HashMap::new(),
        &HashMap::new(),
        toss_now(),
    )
    .await
    .unwrap();

    assert_eq!(path, "inbox/20260716-143255.md");

    let content = std::fs::read_to_string(inbox.path().join(&path)).unwrap();
    assert!(!content.contains("title:"), "got: {content}");
    assert!(
        content.contains("tags:\n  - lyra\n  - toss\n"),
        "got: {content}"
    );
}

#[tokio::test]
async fn seconds_in_the_stamp_keep_same_minute_tosses_apart() {
    // The real failure this guards: `create_file` hard-errors on an existing
    // path, and the TUI then discards the thought that was just typed. Two
    // untitled tosses in the same minute must not collide.
    let vault = TempDir::new().unwrap();
    let inbox = TempDir::new().unwrap();
    let config = lyra_config(
        &vault.path().to_string_lossy().replace('\\', "/"),
        &inbox.path().to_string_lossy().replace('\\', "/"),
    );
    let module = &config.modules["lyra"];
    let transport = Transport::for_module(module).unwrap();

    let mut values = HashMap::new();
    values.insert("kind".to_string(), "musing".to_string());
    values.insert("body".to_string(), "first".to_string());

    let first = write_create(
        &transport,
        module,
        &values,
        &CompositeData::new(),
        None,
        &HashMap::new(),
        &HashMap::new(),
        Local.with_ymd_and_hms(2026, 7, 16, 14, 32, 10).unwrap(),
    )
    .await
    .unwrap();

    values.insert("body".to_string(), "second".to_string());
    let second = write_create(
        &transport,
        module,
        &values,
        &CompositeData::new(),
        None,
        &HashMap::new(),
        &HashMap::new(),
        Local.with_ymd_and_hms(2026, 7, 16, 14, 32, 48).unwrap(),
    )
    .await
    .expect("second toss in the same minute must not collide");

    assert_ne!(first, second);
    assert_eq!(first, "inbox/20260716-143210.md");
    assert_eq!(second, "inbox/20260716-143248.md");
}

#[tokio::test]
async fn a_traversal_path_is_rejected_against_an_overridden_root_too() {
    // The override moves the root; `FsWriter::resolve_path_validated` still
    // guards it. Built by hand because config validation rejects this too —
    // the point is that BOTH guards hold, independently.
    let inbox = TempDir::new().unwrap();
    let transport = Transport::Fs(pour::transport::fs::FsWriter::new(
        inbox.path().to_path_buf(),
    ));

    let err = transport
        .create_file("../escaped.md", "x")
        .await
        .expect_err("traversal must be rejected");

    assert!(err.to_string().contains(".."), "got: {err}");
    assert!(
        !inbox.path().parent().unwrap().join("escaped.md").exists(),
        "nothing may be written outside the module root"
    );
}

#[tokio::test]
async fn a_module_without_a_date_format_is_byte_identical_to_before() {
    // The `%Y-%m-%d` hardcode this replaced governed EVERY create-mode module,
    // so absence must reproduce it exactly.
    let vault = TempDir::new().unwrap();
    let toml = format!(
        r####"
[vault]
base_path = "{}"

[modules.note]
mode = "create"
path = "note.md"

[[modules.note.fields]]
name = "title"
field_type = "text"
prompt = "Title"
"####,
        vault.path().to_string_lossy().replace('\\', "/")
    );
    let config = Config::from_toml(&toml).unwrap();
    let module = &config.modules["note"];
    let transport = Transport::Fs(pour::transport::fs::FsWriter::new(
        vault.path().to_path_buf(),
    ));

    assert!(
        Transport::for_module(module).is_none(),
        "a module with no override must keep using the app transport"
    );

    let mut values = HashMap::new();
    values.insert("title".to_string(), "hello".to_string());

    let path = write_create(
        &transport,
        module,
        &values,
        &CompositeData::new(),
        None,
        &HashMap::new(),
        &HashMap::new(),
        toss_now(),
    )
    .await
    .unwrap();

    let content = std::fs::read_to_string(vault.path().join(&path)).unwrap();
    assert_eq!(content, "---\ndate: 2026-07-16\ntitle: hello\n---\n");
}

#[tokio::test]
async fn a_captured_field_beats_a_static_frontmatter_key() {
    // Statics are defaults, not overrides — and a duplicate YAML key would be
    // invalid regardless.
    let vault = TempDir::new().unwrap();
    let toml = format!(
        r####"
[vault]
base_path = "{}"

[modules.t]
mode = "create"
path = "t.md"

[modules.t.frontmatter]
author = "module-default"

[[modules.t.fields]]
name = "author"
field_type = "text"
prompt = "Author"
"####,
        vault.path().to_string_lossy().replace('\\', "/")
    );
    let config = Config::from_toml(&toml).unwrap();
    let module = &config.modules["t"];
    let transport = Transport::Fs(pour::transport::fs::FsWriter::new(
        vault.path().to_path_buf(),
    ));

    let mut values = HashMap::new();
    values.insert("author".to_string(), "captured".to_string());

    let path = write_create(
        &transport,
        module,
        &values,
        &CompositeData::new(),
        None,
        &HashMap::new(),
        &HashMap::new(),
        toss_now(),
    )
    .await
    .unwrap();

    let content = std::fs::read_to_string(vault.path().join(&path)).unwrap();
    assert!(content.contains("author: captured"), "got: {content}");
    assert!(!content.contains("module-default"), "got: {content}");
    assert_eq!(content.matches("author:").count(), 1, "got: {content}");
}

#[tokio::test]
async fn an_extensionless_create_never_replaces_the_note_at_its_stamped_path() {
    // An extensionless `path` is a folder, and `write_create` names the note
    // from `now`. Two captures at the same instant land on one path; the
    // second must fail before writing, over the API as over the filesystem,
    // where `create_file` is a plain PUT (#66).
    let vault = TempDir::new().unwrap();
    let toml = format!(
        r#"
[vault]
base_path = "{}"

[modules.inbox]
mode = "create"
path = "Inbox"

[[modules.inbox.fields]]
name = "title"
field_type = "text"
prompt = "Title"
"#,
        vault.path().to_string_lossy().replace('\\', "/")
    );
    let config = Config::from_toml(&toml).unwrap();
    let module = &config.modules["inbox"];
    let transport = Transport::Fs(pour::transport::fs::FsWriter::new(
        vault.path().to_path_buf(),
    ));
    let now = Local.with_ymd_and_hms(2026, 7, 16, 14, 32, 10).unwrap();

    let write = |title: &str| {
        let values = HashMap::from([("title".to_string(), title.to_string())]);
        let transport = &transport;
        async move {
            write_create(
                transport,
                module,
                &values,
                &CompositeData::new(),
                None,
                &HashMap::new(),
                &HashMap::new(),
                now,
            )
            .await
        }
    };

    let first = write("first").await.unwrap();
    assert_eq!(first, "Inbox/20260716 14-32-10.md");
    let before = std::fs::read_to_string(vault.path().join(&first)).unwrap();

    let err = write("second")
        .await
        .expect_err("same path must not be replaced");
    assert_eq!(
        err.to_string(),
        "a note already exists at Inbox/20260716 14-32-10.md"
    );
    assert_eq!(
        std::fs::read_to_string(vault.path().join(&first)).unwrap(),
        before
    );
}

// ── A device-name filename fails the write (#71) ─────────────────────────────

/// A create module and an append module whose filename is the `bean` field.
fn device_config(base_path: &str) -> Config {
    let toml = format!(
        r#####"
[vault]
base_path = "{base_path}"

[modules.coffee]
mode = "create"
path = "Coffee/{{{{bean}}}}.md"

[[modules.coffee.fields]]
name = "bean"
field_type = "text"
prompt = "Bean"

[modules.notes]
mode = "create"
path = "Notes/{{{{bean}}}}"

[[modules.notes.fields]]
name = "bean"
field_type = "text"
prompt = "Bean"

[modules.log]
mode = "append"
path = "Journal/{{{{bean}}}}.md"
append_under_header = "## Log"
append_template = "- {{{{bean}}}}"

[[modules.log.fields]]
name = "bean"
field_type = "text"
prompt = "Bean"
"#####
    );
    Config::from_toml(&toml).expect("test config should parse")
}

/// Write `module` with `bean`, over the filesystem into an empty vault.
/// Returns the result and whether the vault is still empty.
async fn write_bean(module: &str, bean: &str) -> (anyhow::Result<String>, bool) {
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().to_str().unwrap().replace('\\', "/");
    let config = device_config(&base);
    let module = &config.modules[module];
    let transport = Transport::Fs(pour::transport::fs::FsWriter::new(tmp.path().to_path_buf()));
    let fields = HashMap::from([("bean".to_string(), bean.to_string())]);
    let now = Local.with_ymd_and_hms(2026, 12, 9, 8, 5, 3).unwrap();
    let (composites, none) = (CompositeData::new(), HashMap::new());
    let result = if module.mode == pour::config::WriteMode::Append {
        write_append(
            &transport,
            module,
            &fields,
            &composites,
            None,
            &none,
            &none,
            now,
        )
        .await
    } else {
        write_create(
            &transport,
            module,
            &fields,
            &composites,
            None,
            &none,
            &none,
            now,
        )
        .await
    };
    let empty = std::fs::read_dir(tmp.path()).unwrap().next().is_none();
    (result, empty)
}

#[tokio::test]
async fn a_device_name_filename_fails_the_create_and_names_the_path() {
    for (module, bean, rendered) in [
        ("coffee", "CON", "Coffee/CON.md"),
        ("coffee", "con.txt", "Coffee/con.txt.md"),
        ("notes", "CON", "Notes/CON"),
    ] {
        let (result, empty) = write_bean(module, bean).await;
        let err = result.expect_err("a device name can't be a filename");
        assert!(err.to_string().contains(rendered), "{bean:?}: {err}");
        assert!(empty, "{bean:?}: nothing is written");
    }
}

#[tokio::test]
async fn a_device_name_filename_fails_the_append_and_names_the_path() {
    let (result, empty) = write_bean("log", "Nul").await;
    let err = result.expect_err("a device name can't be a filename");
    assert!(err.to_string().contains("Journal/Nul.md"), "{err}");
    assert!(empty);
}

#[tokio::test]
async fn a_name_that_only_starts_like_a_device_still_writes() {
    for (bean, file) in [
        ("Console", "Coffee/Console.md"),
        ("COM10", "Coffee/COM10.md"),
    ] {
        let (result, _) = write_bean("coffee", bean).await;
        assert_eq!(result.unwrap(), file);
    }
}

#[tokio::test]
async fn a_trailing_dot_title_writes_into_a_folder_like_its_plain_name() {
    // `Notes/{{bean}}` with `Done.` renders `Notes/Done`, which has no `.`, so
    // `write_create` files it under that folder, as it does for `Done`.
    let (dotted, _) = write_bean("notes", "Done.").await;
    let (plain, _) = write_bean("notes", "Done").await;
    assert_eq!(dotted.unwrap(), "Notes/Done/20261209 08-05-03.md");
    assert_eq!(plain.unwrap(), "Notes/Done/20261209 08-05-03.md");
}
