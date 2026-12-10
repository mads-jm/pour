use chrono::Local;
use pour::config::Config;
use pour::output::CompositeData;
use pour::output::template::{self, slug_from_title, slug_tokens};
use std::collections::HashMap;

// `render_path` and `render_append_template` return a `Result` since #54.
// No template in these pins fails to format, so the wrappers unwrap and the
// expected values below stay as they were.
fn render_path(
    template: &str,
    field_values: &HashMap<String, String>,
    date_format: Option<&str>,
    now: chrono::DateTime<Local>,
) -> String {
    template::render_path(template, field_values, date_format, now).unwrap()
}

fn render_append_template(
    template: &str,
    fields: &HashMap<String, String>,
    module: &pour::config::ModuleConfig,
    composite_data: &CompositeData,
    callout_overrides: &HashMap<String, String>,
    callout_titles: &HashMap<String, String>,
    now: chrono::DateTime<Local>,
) -> String {
    template::render_append_template(
        template,
        fields,
        module,
        composite_data,
        callout_overrides,
        callout_titles,
        now,
    )
    .unwrap()
}

/// Minimal module config for template tests that don't use composite fields.
fn dummy_module() -> pour::config::ModuleConfig {
    let toml = r####"
[vault]
base_path = "/tmp"

[modules.t]
mode = "append"
path = "t.md"
append_under_header = "## Log"

[[modules.t.fields]]
name = "body"
field_type = "text"
prompt = "Body"
"####;
    let config = Config::from_toml(toml).unwrap();
    config.modules.into_values().next().unwrap()
}

fn no_fields_map() -> HashMap<String, String> {
    HashMap::new()
}

fn no_composites() -> CompositeData {
    CompositeData::new()
}

fn no_overrides() -> HashMap<String, String> {
    HashMap::new()
}

#[test]
fn render_path_substitutes_date_tokens() {
    let fields = HashMap::new();
    let result = render_path(
        "Journal/%Y/%Y-%m-%d.md",
        &fields,
        None,
        chrono::Local::now(),
    );
    let today = Local::now().format("%Y-%m-%d").to_string();
    let year = Local::now().format("%Y").to_string();

    assert!(
        result.contains(&today),
        "path should contain today's date, got: {result}"
    );
    assert!(
        result.starts_with(&format!("Journal/{year}/")),
        "path should start with Journal/YYYY/, got: {result}"
    );
    assert!(result.ends_with(".md"), "path should end with .md");
}

#[test]
fn render_path_no_tokens_passes_through() {
    let fields = HashMap::new();
    let result = render_path("static/path.md", &fields, None, chrono::Local::now());
    assert_eq!(result, "static/path.md");
}

#[test]
fn render_path_substitutes_field_placeholders() {
    let mut fields = HashMap::new();
    fields.insert("bean".to_string(), "Ethiopian".to_string());
    let result = render_path(
        "Coffee/{{bean}} %Y%m%d.md",
        &fields,
        None,
        chrono::Local::now(),
    );
    let today = Local::now().format("%Y%m%d").to_string();
    assert_eq!(result, format!("Coffee/Ethiopian {today}.md"));
}

#[test]
fn render_path_date_token_uses_vault_format() {
    let fields = HashMap::new();
    let result = render_path(
        "Daily/{{date}}.md",
        &fields,
        Some("%Y-%m-%d"),
        chrono::Local::now(),
    );
    let today = Local::now().format("%Y-%m-%d").to_string();
    assert_eq!(result, format!("Daily/{today}.md"));
}

#[test]
fn render_path_date_token_uses_default_without_vault_format() {
    let fields = HashMap::new();
    let result = render_path("Daily/{{date}}.md", &fields, None, chrono::Local::now());
    let today = Local::now().format("%Y%m%d").to_string();
    assert_eq!(result, format!("Daily/{today}.md"));
}

#[test]
fn render_path_strips_unresolved_placeholders() {
    let fields = HashMap::new();
    let result = render_path("Coffee/{{unknown}}.md", &fields, None, chrono::Local::now());
    assert_eq!(result, "Coffee/.md");
}

#[test]
fn render_append_template_replaces_fields() {
    let mut fields = HashMap::new();
    fields.insert("body".to_string(), "Hello world".to_string());
    fields.insert("mood".to_string(), "happy".to_string());

    let m = dummy_module();
    let result = render_append_template(
        "Mood: {{mood}} | {{body}}",
        &fields,
        &m,
        &no_composites(),
        &no_overrides(),
        &::std::collections::HashMap::new(),
        chrono::Local::now(),
    );
    assert_eq!(result, "Mood: happy | Hello world");
}

#[test]
fn render_append_template_special_time_token() {
    let fields = HashMap::new();
    let m = dummy_module();
    let result = render_append_template(
        "> [!note] {{time}}",
        &fields,
        &m,
        &no_composites(),
        &no_overrides(),
        &::std::collections::HashMap::new(),
        chrono::Local::now(),
    );
    let now = Local::now().format("%H:%M").to_string();
    assert!(
        result.contains(&now),
        "should contain current time, got: {result}"
    );
}

#[test]
fn render_append_template_special_date_token() {
    let fields = HashMap::new();
    let m = dummy_module();
    let result = render_append_template(
        "Date: {{date}}",
        &fields,
        &m,
        &no_composites(),
        &no_overrides(),
        &::std::collections::HashMap::new(),
        chrono::Local::now(),
    );
    let today = Local::now().format("%Y-%m-%d").to_string();
    assert_eq!(result, format!("Date: {today}"));
}

#[test]
fn render_append_template_missing_field_left_as_is() {
    let fields = HashMap::new();
    let m = dummy_module();
    let result = render_append_template(
        "Value: {{unknown}}",
        &fields,
        &m,
        &no_composites(),
        &no_overrides(),
        &::std::collections::HashMap::new(),
        chrono::Local::now(),
    );
    assert_eq!(result, "Value: {{unknown}}");
}

#[test]
fn render_append_template_mixed_known_and_unknown() {
    let mut fields = HashMap::new();
    fields.insert("name".to_string(), "Alice".to_string());

    let m = dummy_module();
    let result = render_append_template(
        "{{name}} said {{quote}}",
        &fields,
        &m,
        &no_composites(),
        &no_overrides(),
        &::std::collections::HashMap::new(),
        chrono::Local::now(),
    );
    assert_eq!(result, "Alice said {{quote}}");
}

#[test]
fn render_append_template_realistic_journal() {
    let mut fields = HashMap::new();
    fields.insert("title".to_string(), "Morning reflection".to_string());
    fields.insert("body".to_string(), "Felt productive today.".to_string());

    let m = dummy_module();
    let template = "#### {{time}}\n> [!note] {{title}}\n> {{body}}";
    let result = render_append_template(
        template,
        &fields,
        &m,
        &no_composites(),
        &no_overrides(),
        &::std::collections::HashMap::new(),
        chrono::Local::now(),
    );

    let now = Local::now().format("%H:%M").to_string();
    assert!(
        result.starts_with(&format!("#### {now}")),
        "should start with h4 time header, got: {result}"
    );
    assert!(
        result.contains("> [!note] Morning reflection"),
        "should have title in callout"
    );
    assert!(
        result.contains("Felt productive today."),
        "should have body"
    );
}

fn callout_module() -> pour::config::ModuleConfig {
    let toml = r####"
[vault]
base_path = "/tmp"

[modules.t]
mode = "append"
path = "t.md"
append_under_header = "## Log"
callout_type = "tip"

[[modules.t.fields]]
name = "body"
field_type = "text"
prompt = "Body"
"####;
    let config = Config::from_toml(toml).unwrap();
    config.modules.into_values().next().unwrap()
}

#[test]
fn render_append_template_callout_placeholder() {
    let mut fields = HashMap::new();
    fields.insert("body".to_string(), "Some content".to_string());

    let m = callout_module();
    let result = render_append_template(
        "> [!{{callout}}] Title\n> {{body}}",
        &fields,
        &m,
        &no_composites(),
        &no_overrides(),
        &::std::collections::HashMap::new(),
        chrono::Local::now(),
    );

    assert!(
        result.contains("> [!tip] Title"),
        "{{{{callout}}}} should resolve to module callout_type, got: {result}"
    );
    assert!(result.contains("> Some content"), "body should be present");
}

#[test]
fn render_append_template_callout_placeholder_without_type() {
    let fields = HashMap::new();
    let m = dummy_module(); // no callout_type set
    let result = render_append_template(
        "> [!{{callout}}]",
        &fields,
        &m,
        &no_composites(),
        &no_overrides(),
        &::std::collections::HashMap::new(),
        chrono::Local::now(),
    );

    assert!(
        result.contains("{{callout}}"),
        "unresolved {{{{callout}}}} should be left as-is when no callout_type, got: {result}"
    );
}

/// Regression: field values containing `%` must not be treated as strftime
/// specifiers. Previously, field substitution ran before strftime expansion,
/// causing e.g. "Fixed 20% of bugs" to corrupt the output.
#[test]
fn render_path_percent_in_field_value_is_literal() {
    let mut fields = HashMap::new();
    fields.insert("title".to_string(), "Fixed 20% of bugs".to_string());
    // Template has no strftime tokens other than what's in the field value.
    let result = render_path("Notes/{{title}}.md", &fields, None, chrono::Local::now());
    assert_eq!(
        result, "Notes/Fixed 20% of bugs.md",
        "percent in field value should be preserved literally, got: {result}"
    );
}

#[test]
fn render_path_percent_in_field_value_with_strftime_tokens() {
    let mut fields = HashMap::new();
    fields.insert("tag".to_string(), "gain-5%".to_string());
    let result = render_path("Log/%Y/{{tag}}.md", &fields, None, chrono::Local::now());
    let year = Local::now().format("%Y").to_string();
    assert_eq!(
        result,
        format!("Log/{year}/gain-5%.md"),
        "strftime tokens in template should expand, but % in field value must not, got: {result}"
    );
}

#[test]
fn render_append_template_percent_in_field_value_is_literal() {
    let mut fields = HashMap::new();
    fields.insert("body".to_string(), "Improved by 30% today".to_string());
    let m = dummy_module();
    let result = render_append_template(
        "Note: {{body}}",
        &fields,
        &m,
        &no_composites(),
        &no_overrides(),
        &::std::collections::HashMap::new(),
        chrono::Local::now(),
    );
    assert_eq!(
        result, "Note: Improved by 30% today",
        "percent in field value must not be interpreted as strftime, got: {result}"
    );
}

fn composite_module() -> pour::config::ModuleConfig {
    let toml = r####"
[vault]
base_path = "/tmp"

[modules.c]
mode = "append"
path = "c.md"
append_under_header = "## Brews"
append_template = "Bean: {{bean}}\n{{recipe}}"

[[modules.c.fields]]
name = "bean"
field_type = "text"
prompt = "Bean"

[[modules.c.fields]]
name = "recipe"
field_type = "composite_array"
prompt = "Brew stages"

[[modules.c.fields.sub_fields]]
name = "pour"
field_type = "number"
prompt = "Pour (g)"

[[modules.c.fields.sub_fields]]
name = "time"
field_type = "number"
prompt = "Time (s)"

[[modules.c.fields.sub_fields]]
name = "technique"
field_type = "static_select"
prompt = "Technique"
options = ["Bloom", "Spiral"]
"####;
    let config = Config::from_toml(toml).unwrap();
    config.modules.into_values().next().unwrap()
}

#[test]
fn render_append_template_composite_as_markdown_table() {
    let mut fields = HashMap::new();
    fields.insert("bean".to_string(), "Ethiopian".to_string());

    let mut composites = CompositeData::new();
    composites.insert(
        "recipe".to_string(),
        vec![
            vec!["50".to_string(), "30".to_string(), "Bloom".to_string()],
            vec!["100".to_string(), "45".to_string(), "Spiral".to_string()],
        ],
    );

    let m = composite_module();
    let result = render_append_template(
        "Bean: {{bean}}\n{{recipe}}",
        &fields,
        &m,
        &composites,
        &no_overrides(),
        &::std::collections::HashMap::new(),
        chrono::Local::now(),
    );

    assert!(result.contains("Bean: Ethiopian"), "scalar field replaced");
    assert!(result.contains("| Pour (g)"), "table header");
    assert!(result.contains("| Time (s)"), "table header");
    assert!(result.contains("| Technique |"), "table header");
    assert!(result.contains("| 50"), "first row data");
    assert!(result.contains("| 100"), "second row data");
}

/// Build a module with a `drink_type` trigger field and a `drink_detail`
/// field that is only visible when `drink_type == "coffee"`.
fn visibility_module() -> pour::config::ModuleConfig {
    let toml = r####"
[vault]
base_path = "/tmp"

[modules.v]
mode = "append"
path = "v.md"
append_under_header = "## Log"

[[modules.v.fields]]
name = "drink_type"
field_type = "static_select"
prompt = "Drink type"
options = ["coffee", "tea"]

[[modules.v.fields]]
name = "drink_detail"
field_type = "text"
prompt = "Detail"
show_when = { field = "drink_type", equals = "coffee" }
"####;
    let config = pour::config::Config::from_toml(toml).unwrap();
    config.modules.into_values().next().unwrap()
}

#[test]
fn render_append_template_hidden_field_placeholder_empty() {
    // drink_type is "tea" so drink_detail's show_when condition is NOT met.
    let mut fields = HashMap::new();
    fields.insert("drink_type".to_string(), "tea".to_string());
    fields.insert("drink_detail".to_string(), "Ethiopian".to_string());

    let m = visibility_module();
    let result = render_append_template(
        "Type: {{drink_type}} Detail: {{drink_detail}}",
        &fields,
        &m,
        &no_composites(),
        &no_overrides(),
        &::std::collections::HashMap::new(),
        chrono::Local::now(),
    );

    assert!(
        result.contains("Type: tea"),
        "visible field should render its value, got: {result}"
    );
    assert!(
        result.contains("Detail: "),
        "hidden field placeholder should be present but empty, got: {result}"
    );
    assert!(
        !result.contains("Ethiopian"),
        "hidden field value must not appear, got: {result}"
    );
}

#[test]
fn render_append_template_visible_field_renders_normally() {
    // drink_type is "coffee" so drink_detail's show_when condition IS met.
    let mut fields = HashMap::new();
    fields.insert("drink_type".to_string(), "coffee".to_string());
    fields.insert("drink_detail".to_string(), "Ethiopian".to_string());

    let m = visibility_module();
    let result = render_append_template(
        "Type: {{drink_type}} Detail: {{drink_detail}}",
        &fields,
        &m,
        &no_composites(),
        &no_overrides(),
        &::std::collections::HashMap::new(),
        chrono::Local::now(),
    );

    assert_eq!(
        result, "Type: coffee Detail: Ethiopian",
        "both visible fields should render their values, got: {result}"
    );
}

// ── Field-level callout wrapping in append templates ────────────────────────

fn field_callout_module() -> pour::config::ModuleConfig {
    let toml = r####"
[vault]
base_path = "/tmp"

[modules.t]
mode = "append"
path = "t.md"
append_under_header = "## Log"

[[modules.t.fields]]
name = "body"
field_type = "textarea"
prompt = "Body"
callout = "tip"
"####;
    let config = Config::from_toml(toml).unwrap();
    config.modules.into_values().next().unwrap()
}

#[test]
fn render_append_template_field_callout_wraps_value() {
    let mut fields = HashMap::new();
    fields.insert("body".to_string(), "Line one\nLine two".to_string());

    let m = field_callout_module();
    let result = render_append_template(
        "{{body}}",
        &fields,
        &m,
        &no_composites(),
        &no_overrides(),
        &::std::collections::HashMap::new(),
        chrono::Local::now(),
    );

    assert!(
        result.contains("> [!tip]"),
        "should contain callout opener, got: {result}"
    );
    assert!(
        result.contains("> Line one"),
        "first line should be blockquoted, got: {result}"
    );
    assert!(
        result.contains("> Line two"),
        "second line should be blockquoted, got: {result}"
    );
}

#[test]
fn render_append_template_field_callout_empty_value() {
    let mut fields = HashMap::new();
    fields.insert("body".to_string(), String::new());

    let m = field_callout_module();
    let result = render_append_template(
        "Content: {{body}}",
        &fields,
        &m,
        &no_composites(),
        &no_overrides(),
        &::std::collections::HashMap::new(),
        chrono::Local::now(),
    );

    assert!(
        !result.contains("> [!tip]"),
        "empty value should not produce callout block, got: {result}"
    );
}

#[test]
fn render_append_template_callout_override_takes_precedence() {
    let mut fields = HashMap::new();
    fields.insert("body".to_string(), "Important".to_string());

    let m = field_callout_module(); // config has callout = "tip"
    let mut overrides = HashMap::new();
    overrides.insert("body".to_string(), "warning".to_string());

    let result = render_append_template(
        "{{body}}",
        &fields,
        &m,
        &no_composites(),
        &overrides,
        &::std::collections::HashMap::new(),
        chrono::Local::now(),
    );

    assert!(
        result.contains("> [!warning]"),
        "override should take precedence over config callout, got: {result}"
    );
    assert!(
        !result.contains("> [!tip]"),
        "config callout should not appear when overridden, got: {result}"
    );
}

#[test]
fn render_append_template_field_callout_title_from_runtime() {
    let mut fields = HashMap::new();
    fields.insert("body".to_string(), "Hello".to_string());

    let m = field_callout_module();
    let mut titles = HashMap::new();
    titles.insert("body".to_string(), "Reminder".to_string());

    let result = render_append_template(
        "{{body}}",
        &fields,
        &m,
        &no_composites(),
        &no_overrides(),
        &titles,
        chrono::Local::now(),
    );

    assert!(
        result.contains("> [!tip] Reminder"),
        "runtime title should appear after callout type, got: {result}"
    );
}

#[test]
fn render_append_template_field_callout_title_from_config() {
    let toml = r####"
[vault]
base_path = "/tmp"

[modules.t]
mode = "append"
path = "t.md"
append_under_header = "## Log"

[[modules.t.fields]]
name = "body"
field_type = "textarea"
prompt = "Body"
callout = "note"
callout_title = "Default Title"
"####;
    let m = Config::from_toml(toml)
        .unwrap()
        .modules
        .into_values()
        .next()
        .unwrap();

    let mut fields = HashMap::new();
    fields.insert("body".to_string(), "text".to_string());

    let result = render_append_template(
        "{{body}}",
        &fields,
        &m,
        &no_composites(),
        &no_overrides(),
        &::std::collections::HashMap::new(),
        chrono::Local::now(),
    );

    assert!(
        result.contains("> [!note] Default Title"),
        "config callout_title should appear, got: {result}"
    );
}

#[test]
fn render_append_template_runtime_title_overrides_config_title() {
    let toml = r####"
[vault]
base_path = "/tmp"

[modules.t]
mode = "append"
path = "t.md"
append_under_header = "## Log"

[[modules.t.fields]]
name = "body"
field_type = "textarea"
prompt = "Body"
callout = "note"
callout_title = "Default"
"####;
    let m = Config::from_toml(toml)
        .unwrap()
        .modules
        .into_values()
        .next()
        .unwrap();

    let mut fields = HashMap::new();
    fields.insert("body".to_string(), "text".to_string());

    let mut titles = HashMap::new();
    titles.insert("body".to_string(), "Custom".to_string());

    let result = render_append_template(
        "{{body}}",
        &fields,
        &m,
        &no_composites(),
        &no_overrides(),
        &titles,
        chrono::Local::now(),
    );

    assert!(
        result.contains("> [!note] Custom"),
        "runtime title should override config title, got: {result}"
    );
    assert!(
        !result.contains("Default"),
        "default title should be hidden when runtime title set, got: {result}"
    );
}

// ── Blockquote bridging for multi-line values ───────────────────────────────
//
// A multi-line value substituted onto a template line that starts with `>`
// must carry `> ` onto every continuation line, or everything after its first
// line falls out of the callout.

/// The multi-paragraph body from the original bug report.
const BRIDGE_BODY: &str =
    "Para one line A.\nPara one line B.\n\nPara two after blank.\n\nPara three.";

/// Every line of `BRIDGE_BODY` after the first, as it must appear when bridged.
const BRIDGE_TAIL: &str = "\n> Para one line B.\n> \n> Para two after blank.\n> \n> Para three.";

/// Render `template` against `callout_module()` (callout_type = "tip") with
/// the given field values and a fixed clock.
fn render_bridge(template: &str, pairs: &[(&str, &str)]) -> String {
    use chrono::TimeZone as _;
    let fields: HashMap<String, String> = pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    render_append_template(
        template,
        &fields,
        &callout_module(),
        &no_composites(),
        &no_overrides(),
        &no_overrides(),
        Local.with_ymd_and_hms(2026, 7, 16, 14, 32, 55).unwrap(),
    )
}

#[test]
fn multi_paragraph_body_stays_inside_the_callout() {
    let result = render_bridge(
        "#### T\n> [!{{callout}}] {{title}}\n> {{body}}",
        &[("title", "Morning"), ("body", BRIDGE_BODY)],
    );

    assert_eq!(
        result,
        format!("#### T\n> [!tip] Morning\n> Para one line A.{BRIDGE_TAIL}")
    );
}

#[test]
fn crlf_body_bridges_like_lf_and_leaves_no_carriage_return() {
    let crlf = BRIDGE_BODY.replace('\n', "\r\n");
    let result = render_bridge(
        "#### T\n> [!{{callout}}] {{title}}\n> {{body}}",
        &[("title", "Morning"), ("body", &crlf)],
    );

    assert_eq!(
        result,
        format!("#### T\n> [!tip] Morning\n> Para one line A.{BRIDGE_TAIL}")
    );
    assert!(
        !result.contains('\r'),
        "no \\r may survive, got: {result:?}"
    );
}

#[test]
fn plain_blockquote_line_bridges_without_a_callout_opener() {
    let result = render_bridge("> {{body}}", &[("body", BRIDGE_BODY)]);

    assert_eq!(result, format!("> Para one line A.{BRIDGE_TAIL}"));
}

#[test]
fn only_the_quoted_occurrence_of_a_placeholder_is_bridged() {
    let result = render_bridge("> {{body}}\n\n{{body}}", &[("body", "a\n\nb")]);

    assert_eq!(result, "> a\n> \n> b\n\na\n\nb");
}

#[test]
fn bridging_drops_trailing_newlines_the_way_str_lines_does() {
    // Same splitter as the field-level callout path: one trailing newline
    // vanishes, a second one becomes a final blank quote line.
    assert_eq!(render_bridge("> {{body}}", &[("body", "a\n")]), "> a");
    assert_eq!(render_bridge("> {{body}}", &[("body", "a\n\n")]), "> a\n> ");
}

#[test]
fn single_line_value_on_a_quoted_line_is_unchanged() {
    let result = render_bridge("> {{body}}", &[("body", "Just one line.  ")]);

    assert_eq!(result, "> Just one line.  ");
}

#[test]
fn multi_line_values_on_unquoted_shipped_templates_are_verbatim() {
    let multi = "first\n\nsecond\r\n";

    assert_eq!(
        render_bridge("- [ ] {{body}}", &[("body", multi)]),
        format!("- [ ] {multi}")
    );
    assert_eq!(
        render_bridge("- **{{time}}** · {{entry}}", &[("entry", multi)]),
        format!("- **14:32** · {multi}")
    );
    assert_eq!(
        render_bridge(
            "- **{{time}}** · {{type}} — {{duration}} min : {{notes}}",
            &[("type", "Run"), ("duration", "30"), ("notes", multi)],
        ),
        format!("- **14:32** · Run — 30 min : {multi}")
    );
}

#[test]
fn field_level_callout_on_a_quoted_line_nests_consistently() {
    // A field with its own `callout` renders a `> `-prefixed block; placed on
    // a `>` line, its continuation lines pick up a second `> ` to match the
    // `> > [!tip]` opener instead of dropping out of the outer quote.
    let fields: HashMap<String, String> = [("body".to_string(), "x\ny".to_string())].into();
    let result = render_append_template(
        "> {{body}}",
        &fields,
        &field_callout_module(),
        &no_composites(),
        &no_overrides(),
        &no_overrides(),
        Local::now(),
    );

    assert_eq!(result, "> > [!tip]\n> > x\n> > y");
}

// ── {{slug}} / {{slug_or_time}} ──────────────────────────────────────────────
//
// The slug must match the Lyra Templater's JS exactly:
//   title.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, "")
// so a hand-authored toss and a poured one land on the same filename.

/// Fixed local timestamp: 2026-07-16 14:32:55.
fn slug_now() -> chrono::DateTime<Local> {
    use chrono::TimeZone as _;
    Local.with_ymd_and_hms(2026, 7, 16, 14, 32, 55).unwrap()
}

#[test]
fn slug_kebab_cases_a_title() {
    assert_eq!(slug_from_title("Peace vs Effort"), "peace-vs-effort");
}

#[test]
fn slug_collapses_punctuation_runs_into_single_dashes() {
    assert_eq!(slug_from_title("a!!!b???c"), "a-b-c");
    assert_eq!(slug_from_title("hello -- world"), "hello-world");
}

#[test]
fn slug_trims_leading_and_trailing_dashes() {
    assert_eq!(slug_from_title("---trim me---"), "trim-me");
    assert_eq!(slug_from_title("  spaced  "), "spaced");
}

#[test]
fn slug_of_untitled_is_empty() {
    assert_eq!(slug_from_title(""), "");
}

#[test]
fn slug_of_punctuation_only_is_empty() {
    // Every character is dropped, and the trim leaves nothing behind — not "-".
    assert_eq!(slug_from_title("!!!"), "");
    assert_eq!(slug_from_title("---"), "");
}

#[test]
fn slug_drops_non_ascii_like_the_js_regex() {
    // `[a-z0-9]` never matches a non-ASCII letter, so JS turns "café" into
    // "caf-" and then trims the trailing dash. Pour must do the same, however
    // unintuitive — parity with the Templater is the whole point.
    assert_eq!(slug_from_title("café"), "caf");
    assert_eq!(slug_from_title("naïve idea"), "na-ve-idea");
    assert_eq!(slug_from_title("日本語"), "");
}

#[test]
fn slug_keeps_digits() {
    assert_eq!(slug_from_title("v2 Roadmap 2026"), "v2-roadmap-2026");
}

#[test]
fn slug_token_is_dash_prefixed_in_a_path() {
    let mut fields = HashMap::new();
    fields.insert("title".to_string(), "Peace vs Effort".to_string());

    let result = render_path("inbox/%Y%m%d-%H%M%S{{slug}}.md", &fields, None, slug_now());

    assert_eq!(result, "inbox/20260716-143255-peace-vs-effort.md");
}

#[test]
fn slug_token_is_empty_when_untitled() {
    // The regression this guards: an unregistered {{slug}} would be *stripped*
    // by render_path's unknown-placeholder pass, which produces this same
    // filename — so this test only means something alongside the titled case.
    let result = render_path(
        "inbox/%Y%m%d-%H%M%S{{slug}}.md",
        &no_fields_map(),
        None,
        slug_now(),
    );

    assert_eq!(result, "inbox/20260716-143255.md");
}

#[test]
fn slug_token_is_empty_when_title_is_punctuation_only() {
    let mut fields = HashMap::new();
    fields.insert("title".to_string(), "!!!".to_string());

    let result = render_path("inbox/%Y%m%d-%H%M%S{{slug}}.md", &fields, None, slug_now());

    assert_eq!(result, "inbox/20260716-143255.md");
}

#[test]
fn slug_or_time_falls_back_to_timestamp_when_untitled() {
    let (slug, slug_or_time) = slug_tokens("", slug_now());

    assert_eq!(slug, "");
    assert_eq!(slug_or_time, "20260716-143255");
}

#[test]
fn slug_or_time_is_the_bare_slug_when_titled() {
    let (slug, slug_or_time) = slug_tokens("Peace vs Effort", slug_now());

    assert_eq!(slug, "-peace-vs-effort");
    assert_eq!(slug_or_time, "peace-vs-effort");
}

#[test]
fn slug_tokens_are_disjoint_in_a_template() {
    // {{slug}} is a prefix of neither {{slug_or_time}} nor vice versa — pin it,
    // because a naive substitution order would corrupt one of them.
    let mut fields = HashMap::new();
    fields.insert("title".to_string(), "Two Tokens".to_string());

    let result = render_path("{{slug_or_time}}{{slug}}.md", &fields, None, slug_now());

    assert_eq!(result, "two-tokens-two-tokens.md");
}

// ── Whole-specifier escaping (#54) ───────────────────────────────────────────

fn specifier_now() -> chrono::DateTime<Local> {
    use chrono::TimeZone;
    Local.with_ymd_and_hms(2026, 12, 9, 14, 30, 5).unwrap()
}

/// The multi-character specifiers chrono formats, which the escaper keeps.
const MULTI_CHAR_SPECIFIERS: &[&str] = &[
    "%:z", "%::z", "%:::z", "%.f", "%.3f", "%.6f", "%.9f", "%3f", "%6f", "%9f",
];

/// Each multi-character form with a last letter chrono doesn't accept there.
const WRONG_LETTER_FORMS: &[&str] = &["%:q", "%::q", "%:::q", "%.q", "%.3q", "%3q", "%#q", "%#z"];

/// `%` followed by every printable ASCII character, then each padding
/// modifier (`-`, `_`, `0`) followed by every printable ASCII character, then
/// the forms above. The padding probes hold the valid forms (`%-d`, `%_e`,
/// `%0j`) and the malformed ones (`%-a`, `%-D`, `%-F`, `%_%`).
fn percent_probes() -> Vec<String> {
    let printable = || (0x20u8..0x7f).map(char::from);
    printable()
        .map(|c| format!("%{c}"))
        .chain(
            ['-', '_', '0']
                .into_iter()
                .flat_map(move |pad| printable().map(move |c| format!("%{pad}{c}"))),
        )
        .chain(MULTI_CHAR_SPECIFIERS.iter().map(|s| s.to_string()))
        .chain(WRONG_LETTER_FORMS.iter().map(|s| s.to_string()))
        .collect()
}

#[test]
fn a_doubled_percent_before_a_non_specifier_is_one_literal_percent() {
    let now = specifier_now();
    assert_eq!(
        render_path("Log/100%%/n.md", &no_fields_map(), None, now),
        "Log/100%/n.md"
    );
}

#[test]
fn a_modifier_before_the_wrong_letter_stays_literal() {
    let now = specifier_now();
    assert_eq!(
        render_path("Log/%:q/n.md", &no_fields_map(), None, now),
        "Log/%:q/n.md"
    );
    assert_eq!(
        render_path("Log/%.q/n.md", &no_fields_map(), None, now),
        "Log/%.q/n.md"
    );
    for form in WRONG_LETTER_FORMS {
        assert_eq!(
            render_path(&format!("Log/{form}/n.md"), &no_fields_map(), None, now),
            format!("Log/{form}/n.md"),
        );
    }
}

#[test]
fn an_append_template_reads_percent_the_same_way() {
    let module = dummy_module();
    let render = |t: &str| {
        render_append_template(
            t,
            &no_fields_map(),
            &module,
            &no_composites(),
            &no_overrides(),
            &no_overrides(),
            specifier_now(),
        )
    };
    assert_eq!(render("- 100%% done"), "- 100% done");
    assert_eq!(render("- %:q and %.q"), "- %:q and %.q");
    assert_eq!(render("- %%Y at %H:%M"), "- %Y at 14:30");
}

#[test]
fn multi_character_specifiers_still_expand() {
    let now = specifier_now();
    for spec in MULTI_CHAR_SPECIFIERS {
        // In a folder, so the filename pass doesn't turn `:` into `-`.
        let expected = format!("Log/{}/n.md", now.format(spec));
        assert_eq!(
            render_path(&format!("Log/{spec}/n.md"), &no_fields_map(), None, now),
            expected,
            "{spec} should expand",
        );
    }
}

#[test]
fn every_percent_form_renders_without_panicking() {
    let module = dummy_module();
    let now = specifier_now();
    for probe in percent_probes() {
        let path = template::render_path(&format!("Log/{probe}/n.md"), &no_fields_map(), None, now);
        assert!(path.is_ok(), "render_path on {probe:?} gave {path:?}");
        let appended = template::render_append_template(
            &format!("- {probe} -"),
            &no_fields_map(),
            &module,
            &no_composites(),
            &no_overrides(),
            &no_overrides(),
            now,
        );
        assert!(
            appended.is_ok(),
            "render_append_template on {probe:?} gave {appended:?}"
        );
    }
}

#[test]
fn every_escaped_template_formats() {
    // The escaper's promise, which is what keeps the render functions' error
    // branch unreachable.
    let now = specifier_now();
    for probe in percent_probes() {
        for template in [probe.clone(), format!("a{probe}b"), format!("{probe}%")] {
            let escaped = template::escape_nonspecifier_percent(&template);
            assert!(
                template::try_format(&now, &escaped).is_ok(),
                "{template:?} escaped to {escaped:?}, which chrono can't format"
            );
        }
    }
}

#[test]
fn a_format_chrono_cannot_render_is_an_error_not_a_panic() {
    // The step both render functions format through. Unescaped, these strings
    // panic in `now.format(..).to_string()`.
    let now = specifier_now();
    for bad in ["%:q", "%.q", "100%%%/", "trailing %", "%#z"] {
        assert!(
            template::try_format(&now, bad).is_err(),
            "{bad:?} should fail to format"
        );
    }
    assert_eq!(
        template::try_format(&now, "%Y-%m-%d").unwrap(),
        "2026-12-09"
    );
}

// ── Every specifier chrono formats (#61) ─────────────────────────────────────

/// The numeric specifiers chrono 0.4.44 accepts a padding modifier on.
const PADDABLE: &str = "YCGHIMSUVWdefgjklmqsuwy";

#[test]
fn the_escaper_keeps_j_q_and_a_padding_modifier_before_a_number() {
    for kept in [
        "%j", "%q", "%-d", "%_d", "%0e", "%-H", "%_j", "%0q", "%-s", "%-f",
    ] {
        assert_eq!(template::escape_nonspecifier_percent(kept), kept);
    }
    for pad in ['-', '_', '0'] {
        for spec in PADDABLE.chars() {
            let form = format!("%{pad}{spec}");
            assert_eq!(template::escape_nonspecifier_percent(&form), form);
        }
    }
}

#[test]
fn a_padding_modifier_before_anything_else_stays_literal() {
    for (form, escaped) in [
        ("%-a", "%%-a"),
        ("%-D", "%%-D"),
        ("%-F", "%%-F"),
        ("%-T", "%%-T"),
        ("%_%", "%%_%%"),
        ("%-", "%%-"),
        ("%0", "%%0"),
        ("%-_d", "%%-_d"),
        ("%03f", "%%03f"),
        ("%#z", "%%#z"),
    ] {
        assert_eq!(template::escape_nonspecifier_percent(form), escaped);
    }
    let now = specifier_now();
    for form in ["%-a", "%-D", "%-F", "%_%", "%#z"] {
        assert_eq!(
            render_path(&format!("Log/{form}/n.md"), &no_fields_map(), None, now),
            format!("Log/{form}/n.md"),
            "{form} writes as typed"
        );
    }
    assert_eq!(
        render_path("Log/%-/n.md", &no_fields_map(), None, now),
        "Log/%-/n.md"
    );
}

#[test]
fn a_module_path_expands_j_q_and_the_padding_forms() {
    // 2026-12-09 is day 343, in the fourth quarter.
    let now = specifier_now();
    for (path, expected) in [
        ("Log/%j/n.md", "Log/343/n.md"),
        ("Log/Q%q/n.md", "Log/Q4/n.md"),
        ("Log/%-d/n.md", "Log/9/n.md"),
        ("Log/%_d/n.md", "Log/ 9/n.md"),
        ("Log/%0e/n.md", "Log/09/n.md"),
        ("Log/%-m-%-d/n.md", "Log/12-9/n.md"),
        ("Log/%%j/n.md", "Log/%j/n.md"),
        ("Log/%%-d/n.md", "Log/%-d/n.md"),
    ] {
        assert_eq!(
            render_path(path, &no_fields_map(), None, now),
            expected,
            "{path}"
        );
    }
}

#[test]
fn an_append_template_expands_the_same_specifiers() {
    let module = dummy_module();
    let render = |t: &str| {
        render_append_template(
            t,
            &no_fields_map(),
            &module,
            &no_composites(),
            &no_overrides(),
            &no_overrides(),
            specifier_now(),
        )
    };
    // `%q` is the quarter: December is in the fourth.
    assert_eq!(render("- 100%quality"), "- 1004uality");
    assert_eq!(render("- day %j, %-d Dec"), "- day 343, 9 Dec");
    // The [1.2.0] way to keep a literal `%` still holds.
    assert_eq!(render("- %%j and %%-d"), "- %j and %-d");
    assert_eq!(render("- 100%%quality"), "- 100%quality");
}

// ── Filename sanitizing in a module path (#71) ───────────────────────────────

/// `render_path` with `pairs` as the field values, at a fixed time.
fn render_with(path: &str, pairs: &[(&str, &str)]) -> anyhow::Result<String> {
    let values = pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    template::render_path(path, &values, None, specifier_now())
}

#[test]
fn a_rendered_filename_loses_its_trailing_dots_and_spaces() {
    for (title, expected) in [
        ("Done.", "Notes/Done"),
        ("Done .", "Notes/Done"),
        ("Done. . ", "Notes/Done"),
        ("...", "Notes/"),
    ] {
        assert_eq!(
            render_with("Notes/{{title}}", &[("title", title)]).unwrap(),
            expected,
            "{title:?}"
        );
    }
    // Only the end of the whole filename: a dot before `.md` is a name Windows keeps.
    assert_eq!(
        render_with("Coffee/{{bean}}.md", &[("bean", "Foo.")]).unwrap(),
        "Coffee/Foo..md"
    );
}

#[test]
fn a_control_character_in_a_rendered_filename_becomes_a_dash() {
    assert_eq!(
        render_with("Coffee/{{bean}}.md", &[("bean", "Foo\tBar")]).unwrap(),
        "Coffee/Foo-Bar.md"
    );
    assert_eq!(
        render_with("Coffee/{{bean}}.md", &[("bean", "Foo\n\u{1}Bar")]).unwrap(),
        "Coffee/Foo-Bar.md"
    );
}

#[test]
fn folder_parts_of_a_rendered_path_are_left_alone() {
    assert_eq!(
        render_with("Notes/{{title}}/x.md", &[("title", "Done.")]).unwrap(),
        "Notes/Done./x.md"
    );
    // Folder parts are out of #71's reach: a device-name folder still renders.
    assert_eq!(
        render_with("Coffee/{{origin}}/x.md", &[("origin", "CON")]).unwrap(),
        "Coffee/CON/x.md"
    );
}

#[test]
fn a_device_name_filename_is_an_error_naming_the_rendered_path() {
    for (path, value, rendered) in [
        ("Coffee/{{bean}}.md", "CON", "Coffee/CON.md"),
        ("Coffee/{{bean}}.md", "con.txt", "Coffee/con.txt.md"),
        ("Coffee/{{bean}}.md", "Lpt9", "Coffee/Lpt9.md"),
        ("Notes/{{bean}}", "CON", "Notes/CON"),
        ("{{bean}}.md", "nul", "nul.md"),
        ("Coffee/{{bean}}.md", "CON.", "Coffee/CON..md"),
        ("Notes/{{bean}}", "aux.", "Notes/aux"),
    ] {
        let err = render_with(path, &[("bean", value)]).unwrap_err();
        assert!(
            err.to_string().contains(rendered),
            "{path} with {value:?}: {err}"
        );
    }
}

#[test]
fn a_name_that_only_starts_like_a_device_still_renders() {
    for (value, rendered) in [
        ("Console", "Coffee/Console.md"),
        ("COM10", "Coffee/COM10.md"),
        ("CONFIG", "Coffee/CONFIG.md"),
        ("Icon", "Coffee/Icon.md"),
    ] {
        assert_eq!(
            render_with("Coffee/{{bean}}.md", &[("bean", value)]).unwrap(),
            rendered
        );
    }
}
