//! Transport tests (`src/priors/{jsonlogic,search}.rs`):
//!
//! 1. The JsonLogic builder is injection-safe: no user-supplied value reaches
//!    the query as a structural string literal — values ride as JSON data.
//! 2. The FS-scan corpus fetch parses on-disk frontmatter into the same
//!    `Capture` shape the API path would (search-path / FS-fallback parity).

use std::collections::HashMap;
use std::path::PathBuf;

use pour::config::Config;
use pour::priors::jsonlogic::build_predicate;
use pour::priors::plan::{MatchKey, MatchMode, PriorsPlan};
use pour::priors::search::{build_tier_predicate, fetch_corpus};
use pour::transport::Transport;
use pour::transport::fs::FsWriter;

// ── JsonLogic builder: injection safety ───────────────────────────────────────

#[test]
fn builder_never_interpolates_user_value_into_query_structure() {
    // A hostile value packed with JSON/DQL metacharacters. If the builder ever
    // interpolated it into the query STRUCTURE, these characters would appear as
    // object keys or operators. They must appear ONLY as a JSON string leaf.
    let hostile = r#"Onyx"] } , {"delete":["everything"#;
    let key = MatchKey {
        field: "roaster".to_string(),
        mode: MatchMode::Equality,
        numeric: false,
    };
    let predicate = build_predicate(&[(&key, hostile)]);

    // Serialize and re-parse: the hostile value must be a single string node.
    let json = serde_json::to_value(&predicate).unwrap();
    let clause = &json["and"][0]["=="];
    // clause[0] is the frontmatter accessor, clause[1] is the value.
    assert_eq!(
        clause[0],
        serde_json::json!({ "var": "frontmatter.roaster" })
    );
    // The value node is EXACTLY the hostile string — not parsed as structure.
    assert_eq!(clause[1], serde_json::Value::String(hostile.to_string()));

    // And crucially, the metacharacters did not create extra structural keys.
    // The `and` array has exactly one clause; the clause has exactly one op.
    assert_eq!(json["and"].as_array().unwrap().len(), 1);
    assert!(json["and"][0].get("delete").is_none());
}

#[test]
fn builder_uses_frontmatter_accessor_shape() {
    // Architect decision #2: confirmed `{"var": "frontmatter.<key>"}` from the
    // Obsidian OpenAPI examples. Pin it so a regression is caught.
    let key = MatchKey {
        field: "method".to_string(),
        mode: MatchMode::Equality,
        numeric: false,
    };
    let predicate = build_predicate(&[(&key, "V60")]);
    let accessor = &predicate["and"][0]["=="][0];
    assert_eq!(accessor["var"], "frontmatter.method");
}

#[test]
fn wikilink_key_matches_both_bare_and_wrapped_forms() {
    let key = MatchKey {
        field: "roaster".to_string(),
        mode: MatchMode::Wikilink,
        numeric: false,
    };
    let predicate = build_predicate(&[(&key, "Onyx")]);
    // An `or` over bare "Onyx" and "[[Onyx]]".
    let or = predicate["and"][0]["or"].as_array().unwrap();
    assert_eq!(or.len(), 2);
    assert_eq!(or[0]["=="][1], "Onyx");
    assert_eq!(or[1]["=="][1], "[[Onyx]]");
}

#[test]
fn tier_predicate_none_when_a_key_lacks_value() {
    let module = coffee_module();
    let plan = PriorsPlan::build(&module);
    // Only roaster provided; the tail key `method` (tier_len 3) has no value.
    let mut mv = HashMap::new();
    mv.insert("bean".to_string(), "New".to_string());
    mv.insert("roaster".to_string(), "Onyx".to_string());
    // Full tier (bean+roaster+method) is not queryable → None.
    assert!(build_tier_predicate(&plan, 3, &mv).is_none());
    // But the two-key tier (bean+roaster) is queryable.
    assert!(build_tier_predicate(&plan, 2, &mv).is_some());
}

// ── FS-scan corpus parity ─────────────────────────────────────────────────────

fn coffee_module() -> pour::config::ModuleConfig {
    let toml = r#"
[vault]
base_path = "/tmp"

[modules.coffee]
mode = "create"
path = "Coffee/{date}.md"

[modules.coffee.priors]
match_on = ["bean", "roaster", "method"]
rank_by = "rating desc"
show = ["dose_g"]

[[modules.coffee.fields]]
name = "bean"
field_type = "text"
prompt = "Bean"

[[modules.coffee.fields]]
name = "roaster"
field_type = "text"
prompt = "Roaster"
wikilink = true

[[modules.coffee.fields]]
name = "method"
field_type = "static_select"
prompt = "Method"
options = ["V60"]

[[modules.coffee.fields]]
name = "dose_g"
field_type = "number"
prompt = "Dose"

[[modules.coffee.fields]]
name = "rating"
field_type = "number"
prompt = "Rating"
"#;
    Config::from_toml(toml)
        .unwrap()
        .modules
        .get("coffee")
        .unwrap()
        .clone()
}

#[tokio::test]
async fn fs_scan_reads_corpus_frontmatter() {
    let dir = tempfile::tempdir().unwrap();
    let coffee_dir = dir.path().join("Coffee");
    std::fs::create_dir_all(&coffee_dir).unwrap();

    std::fs::write(
        coffee_dir.join("brew1.md"),
        "---\nroaster: \"[[Onyx]]\"\nmethod: V60\ndose_g: 15\nrating: 5\n---\nnotes\n",
    )
    .unwrap();
    std::fs::write(
        coffee_dir.join("brew2.md"),
        "---\nroaster: \"[[Onyx]]\"\nmethod: V60\ndose_g: 16\nrating: 4\n---\nnotes\n",
    )
    .unwrap();

    let transport = Transport::Fs(FsWriter::new(PathBuf::from(dir.path())));
    let corpus = fetch_corpus(&transport, "Coffee", None).await;

    assert_eq!(corpus.len(), 2);
    // Frontmatter parsed into the shared Capture shape.
    let doses: Vec<&str> = corpus
        .iter()
        .filter_map(|c| c.frontmatter.get("dose_g").and_then(|v| v.as_scalar()))
        .collect();
    assert!(doses.contains(&"15"));
    assert!(doses.contains(&"16"));
}

#[tokio::test]
async fn fs_scan_feeds_resolver_end_to_end() {
    use pour::priors::resolve;

    let dir = tempfile::tempdir().unwrap();
    let coffee_dir = dir.path().join("Coffee");
    std::fs::create_dir_all(&coffee_dir).unwrap();

    // Stored roaster is a wikilink; the form value is the bare target.
    std::fs::write(
        coffee_dir.join("brew1.md"),
        "---\nbean: Old\nroaster: \"[[Onyx]]\"\nmethod: V60\ndose_g: 15\nrating: 5\n---\n",
    )
    .unwrap();
    std::fs::write(
        coffee_dir.join("brew2.md"),
        "---\nbean: Old\nroaster: \"[[Onyx]]\"\nmethod: V60\ndose_g: 17\nrating: 4\n---\n",
    )
    .unwrap();

    let transport = Transport::Fs(FsWriter::new(PathBuf::from(dir.path())));
    let corpus = fetch_corpus(&transport, "Coffee", None).await;

    let module = coffee_module();
    let plan = PriorsPlan::build(&module);

    // New bag → both priors still agree on roaster + method; the wikilink
    // match compares the bare "Onyx" against the stored "[[Onyx]]".
    let mut mv = HashMap::new();
    mv.insert("bean".to_string(), "New".to_string());
    mv.insert("roaster".to_string(), "Onyx".to_string());
    mv.insert("method".to_string(), "V60".to_string());

    let panel = resolve(&plan, &corpus, &mv);
    assert_eq!(panel.columns.len(), 2);
    assert!(panel.columns.iter().all(|c| c.score == 2));
    // Equal score → rating desc: the 5-rated brew (dose 15) comes first.
    let doses: Vec<Option<&str>> = panel
        .columns
        .iter()
        .map(|c| panel.cell(c, "dose_g"))
        .collect();
    assert_eq!(doses, vec![Some("15"), Some("17")]);
}

/// The TUI's entry point drops hidden fields before resolving: a stale
/// `brewer` left behind by switching to Espresso neither gates, scores, nor
/// turns the header into `no close match`.
#[tokio::test]
async fn resolve_panel_ignores_values_of_hidden_fields() {
    use pour::priors::resolve_panel;

    let toml = r#"
[vault]
base_path = "/tmp"

[modules.coffee]
mode = "create"
path = "Coffee/{date}.md"

[modules.coffee.priors]
match_on = ["bean", "brewer"]

[[modules.coffee.fields]]
name = "brew_method"
field_type = "static_select"
prompt = "Brew method"
options = ["Pour Over", "Espresso"]

[[modules.coffee.fields]]
name = "brewer"
field_type = "text"
prompt = "Brewer"
show_when = { field = "brew_method", equals = "Pour Over" }

[[modules.coffee.fields]]
name = "bean"
field_type = "text"
prompt = "Bean"
"#;
    let module = Config::from_toml(toml)
        .unwrap()
        .modules
        .get("coffee")
        .unwrap()
        .clone();

    let dir = tempfile::tempdir().unwrap();
    let coffee_dir = dir.path().join("Coffee");
    std::fs::create_dir_all(&coffee_dir).unwrap();
    std::fs::write(
        coffee_dir.join("shot1.md"),
        "---\nbrew_method: Espresso\nbean: Old\n---\n",
    )
    .unwrap();
    std::fs::write(
        coffee_dir.join("shot2.md"),
        "---\nbrew_method: Espresso\nbean: Other\n---\n",
    )
    .unwrap();
    let transport = Transport::Fs(FsWriter::new(PathBuf::from(dir.path())));

    let mut form = HashMap::new();
    form.insert("brew_method".to_string(), "Espresso".to_string());
    form.insert("brewer".to_string(), "V60".to_string());

    let panel = resolve_panel(&transport, &module, &form, None)
        .await
        .expect("a [priors] block turns the panel on");
    assert_eq!(panel.columns.len(), 2);
    assert!(panel.columns.iter().all(|c| c.score == 0));
    assert!(!panel.no_close_match, "nothing visible was filled to miss");
    assert_eq!(panel.header(), "similar");
}

// ── resolve_priors: the TUI entry point ──────────────────────────────────────

/// An app whose vault is `vault`, configured from `modules_toml` (the
/// `[modules.*]` tables), with the form for `module` open.
fn app_over(vault: &std::path::Path, modules_toml: &str, module: &str) -> pour::app::App {
    let toml = format!(
        "[vault]\nbase_path = {:?}\n\n{modules_toml}",
        vault.to_string_lossy()
    );
    let config = Config::from_toml(&toml).expect("parse");
    let mut app = pour::app::App::new(
        config,
        Transport::Fs(FsWriter::new(vault.to_path_buf())),
        pour::data::history::History::load_from(vault.join("history.json")),
        pour::data::presets::Presets::empty(),
        pour::data::field_presets::FieldPresets::empty(),
    );
    app.selected_module = app.module_keys.iter().position(|k| k == module).unwrap();
    app.form_state = app.init_form(module);
    app.screen = pour::app::Screen::Form;
    app
}

/// Write `content` to `rel` under `root`, creating parent folders.
fn write_note(root: &std::path::Path, rel: &str, content: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

/// Render the open form at `width` × 24 and return each screen row.
fn screen_rows(app: &pour::app::App, width: u16) -> Vec<String> {
    let mut terminal =
        ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, 24)).expect("terminal");
    terminal
        .draw(|frame| pour::tui::form::render(app, frame))
        .expect("render must not panic");
    let buffer = terminal.backend().buffer();
    (0..buffer.area.height)
        .map(|y| {
            (0..buffer.area.width)
                .map(|x| buffer[(x, y)].symbol())
                .collect()
        })
        .collect()
}

/// "No panel" is what a form with no panel shows: no columns, no `priors:`
/// hint, nothing on `fs.priors_panel`.
fn assert_no_panel(app: &pour::app::App) {
    let fs = app.form_state.as_ref().unwrap();
    assert!(
        fs.priors_panel.is_none(),
        "expected no panel, got {:?}",
        fs.priors_panel.as_ref().map(|p| p.columns.len())
    );
    let rows = screen_rows(app, 100);
    assert!(
        !rows
            .iter()
            .any(|r| r.contains("priors:") || r.contains("similar")),
        "{rows:#?}"
    );
}

/// Three dated notes with a frontmatter key no body field writes.
fn three_daily_notes(vault: &std::path::Path) {
    for day in ["2026-12-01", "2026-12-02", "2026-12-03"] {
        write_note(
            vault,
            &format!("Daily/{day}.md"),
            "---\nmood: fine\n---\n\n## Log\n- entry\n",
        );
    }
}

/// #36 repro: an `append` module on a dated daily note whose fields both go
/// to the body drew three columns of blank cells.
#[tokio::test]
async fn the_body_only_append_module_from_issue_36_gets_no_panel() {
    let vault = tempfile::tempdir().unwrap();
    three_daily_notes(vault.path());
    let mut app = app_over(
        vault.path(),
        r###"
[modules.log]
mode = "append"
path = "Daily/%Y-%m-%d.md"
append_under_header = "## Log"

[[modules.log.fields]]
name = "summary"
field_type = "text"
prompt = "Summary"
target = "body"

[[modules.log.fields]]
name = "notes"
field_type = "textarea"
prompt = "Notes"
target = "body"
"###,
        "log",
    );

    pour::tui::resolve_priors(&mut app, "log").await;
    assert_no_panel(&app);
}

/// `write_append` never writes frontmatter, so a zero-config panel on an
/// `append` module could only show keys some other module wrote.
#[tokio::test]
async fn an_append_module_without_a_priors_block_gets_no_panel() {
    let vault = tempfile::tempdir().unwrap();
    three_daily_notes(vault.path());
    let mut app = app_over(
        vault.path(),
        r###"
[modules.log]
mode = "append"
path = "Daily/%Y-%m-%d.md"
append_under_header = "## Log"

[[modules.log.fields]]
name = "mood"
field_type = "text"
prompt = "Mood"
"###,
        "log",
    );

    pour::tui::resolve_priors(&mut app, "log").await;
    assert_no_panel(&app);
}

#[tokio::test]
async fn a_create_module_whose_only_field_is_a_textarea_gets_no_panel() {
    let vault = tempfile::tempdir().unwrap();
    for n in 1..=3 {
        write_note(
            vault.path(),
            &format!("Thoughts/{n}.md"),
            "---\ncreated: today\n---\n\nbody\n",
        );
    }
    let mut app = app_over(
        vault.path(),
        r###"
[modules.thought]
mode = "create"
path = "Thoughts/{{date}}.md"

[[modules.thought.fields]]
name = "body"
field_type = "textarea"
prompt = "Body"
"###,
        "thought",
    );

    pour::tui::resolve_priors(&mut app, "thought").await;
    assert_no_panel(&app);
}

/// A `[priors]` block is the opt-in, in every mode: the same `append` module
/// that gets no zero-config panel gets columns once it asks for them.
#[tokio::test]
async fn a_priors_block_turns_the_panel_on_for_an_append_module() {
    let vault = tempfile::tempdir().unwrap();
    three_daily_notes(vault.path());
    let mut app = app_over(
        vault.path(),
        r###"
[modules.log]
mode = "append"
path = "Daily/%Y-%m-%d.md"
append_under_header = "## Log"

[modules.log.priors]
show = ["mood"]

[[modules.log.fields]]
name = "mood"
field_type = "text"
prompt = "Mood"
"###,
        "log",
    );

    pour::tui::resolve_priors(&mut app, "log").await;
    let panel = app.form_state.as_ref().unwrap().priors_panel.as_ref();
    let panel = panel.expect("a [priors] block turns the panel on");
    assert_eq!(panel.columns.len(), 3);
    assert_eq!(panel.cell(&panel.columns[0], "mood"), Some("fine"));
}

/// An `update` module whose fields land in frontmatter keeps its zero-config
/// panel, as `create` modules do.
#[tokio::test]
async fn an_update_module_with_frontmatter_fields_keeps_its_zero_config_panel() {
    let vault = tempfile::tempdir().unwrap();
    for day in ["20261201", "20261202"] {
        write_note(
            vault.path(),
            &format!("daily/{day}.md"),
            "---\nwater: 40\n---\n\nbody\n",
        );
    }
    let mut app = app_over(
        vault.path(),
        r###"
[modules.habit]
mode = "update"
path = "daily/{{date}}.md"

[[modules.habit.fields]]
name = "water"
field_type = "counter"
prompt = "Water"
"###,
        "habit",
    );

    pour::tui::resolve_priors(&mut app, "habit").await;
    let panel = app.form_state.as_ref().unwrap().priors_panel.as_ref();
    let panel = panel.expect("update modules keep the zero-config panel");
    assert_eq!(panel.columns.len(), 2);
    assert_eq!(panel.cell(&panel.columns[0], "water"), Some("40"));
}

// ── Tokens in the module folder (#35) ────────────────────────────────────────

/// An FS transport over `vault`.
fn fs_over(vault: &std::path::Path) -> Transport {
    Transport::Fs(FsWriter::new(vault.to_path_buf()))
}

/// The corpus for a module `path`, as vault-relative note paths in scan order.
async fn corpus_paths(vault: &std::path::Path, module_path: &str) -> Vec<String> {
    let folder = pour::priors::module_directory(module_path);
    fetch_corpus(&fs_over(vault), &folder, None)
        .await
        .into_iter()
        .map(|c| c.path)
        .collect()
}

#[tokio::test]
async fn a_strftime_folder_finds_captures_in_every_year() {
    let vault = tempfile::tempdir().unwrap();
    write_note(vault.path(), "Dated/2025/2025-06-01.md", "---\nx: 1\n---\n");
    write_note(vault.path(), "Dated/2026/2026-06-01.md", "---\nx: 2\n---\n");

    let paths = corpus_paths(vault.path(), "Dated/%Y/%Y-%m-%d.md").await;
    assert_eq!(
        paths,
        vec!["Dated/2026/2026-06-01.md", "Dated/2025/2025-06-01.md"]
    );
}

/// A segment mixing literal text and tokens matches as a whole.
#[tokio::test]
async fn a_mixed_folder_segment_finds_every_month() {
    let vault = tempfile::tempdir().unwrap();
    write_note(vault.path(), "Log/2026-11/30.md", "---\nx: 1\n---\n");
    write_note(vault.path(), "Log/2026-12/01.md", "---\nx: 2\n---\n");
    write_note(vault.path(), "Log/archive/01.md", "---\nx: 3\n---\n");

    let paths = corpus_paths(vault.path(), "Log/%Y-%m/%d.md").await;
    assert_eq!(paths, vec!["Log/2026-12/01.md", "Log/2026-11/30.md"]);
}

/// A `{{field}}` folder matches every value, whatever the form holds.
#[tokio::test]
async fn a_field_folder_finds_every_value_whatever_the_form_holds() {
    let vault = tempfile::tempdir().unwrap();
    write_note(
        vault.path(),
        "Brewers/grinder/Comandante.md",
        "---\ncategory: grinder\n---\n",
    );
    write_note(
        vault.path(),
        "Brewers/kettle/Stagg.md",
        "---\ncategory: kettle\n---\n",
    );
    let toml = r#"
[vault]
base_path = "/tmp"

[modules.brewer]
mode = "create"
path = "Brewers/{{category}}/{{name}}.md"

[[modules.brewer.fields]]
name = "category"
field_type = "static_select"
prompt = "Category"
options = ["grinder", "kettle"]

[[modules.brewer.fields]]
name = "name"
field_type = "text"
prompt = "Name"
"#;
    let module = Config::from_toml(toml).unwrap().modules["brewer"].clone();
    let transport = fs_over(vault.path());

    for category in ["", "grinder"] {
        let mut form = HashMap::new();
        form.insert("category".to_string(), category.to_string());
        let panel = pour::priors::resolve_panel(&transport, &module, &form, None)
            .await
            .expect("create module with frontmatter fields");
        let mut paths: Vec<&str> = panel.columns.iter().map(|c| c.path.as_str()).collect();
        paths.sort();
        assert_eq!(
            paths,
            vec!["Brewers/grinder/Comandante.md", "Brewers/kettle/Stagg.md"],
            "category = {category:?}"
        );
    }
}

/// The writer turns `\` into `/`, so a path that separates levels with `\`
/// reads the same folders as one written with `/` (#62).
#[tokio::test]
async fn a_backslash_path_finds_the_folders_a_slash_path_would() {
    let vault = tempfile::tempdir().unwrap();
    write_note(vault.path(), "Log/2026/n.md", "---\nx: 1\n---\n");
    write_note(vault.path(), "Log/Beans/n.md", "---\nx: 2\n---\n");

    for module_path in ["Log\\%Y\\n.md", "Log\\%Y/n.md", "Log/%Y\\n.md"] {
        let paths = corpus_paths(vault.path(), module_path).await;
        assert_eq!(paths, vec!["Log/2026/n.md"], "{module_path:?}");
    }
}

/// With the default coffee path, sibling folders that `%Y` could never
/// produce stay out, and so do notes nested below the year folder.
#[tokio::test]
async fn folders_a_token_cannot_produce_stay_out_of_the_corpus() {
    let vault = tempfile::tempdir().unwrap();
    write_note(
        vault.path(),
        "Coffee/2026/2026-12-01-Onyx.md",
        "---\nx: 1\n---\n",
    );
    write_note(
        vault.path(),
        "Coffee/Beans/Onyx.md",
        "---\nroaster: Onyx\n---\n",
    );
    write_note(
        vault.path(),
        "Coffee/Brewers/grinder/Comandante.md",
        "---\ncategory: grinder\n---\n",
    );
    write_note(vault.path(), "Coffee/2026/old/x.md", "---\nx: 2\n---\n");

    let paths = corpus_paths(vault.path(), "Coffee/%Y/%Y-%m-%d-{{bean}}.md").await;
    assert_eq!(paths, vec!["Coffee/2026/2026-12-01-Onyx.md"]);
}

/// The walk never takes a dot-named folder or note, even where the folder's
/// token would match the name. The filesystem listing already drops dot
/// names, so this drives `pick_entries` with the listing the API returns,
/// which keeps them for autocreate's existing-note check (#57).
#[test]
fn the_walk_skips_dot_named_folders_and_notes() {
    use pour::priors::folder::FolderTemplate;
    use pour::priors::search::pick_entries;
    use pour::transport::VaultEntry;

    let entry = |name: &str, is_dir: bool| VaultEntry {
        name: name.to_string(),
        is_dir,
    };
    let listing = vec![
        entry(".obsidian", true),
        entry(".trash", true),
        entry("grinder", true),
        entry("kettle", true),
        entry(".draft", false),
        entry("Comandante", false),
        entry("Fellow", false),
    ];

    // `{{category}}` matches any name, `.trash` included, so only the dot
    // skip keeps the hidden folders out.
    let template = FolderTemplate::parse("Brewers/{{category}}", None);
    let category = template.segments.last();
    assert!(category.is_some_and(|s| s.matches(".trash")));
    assert_eq!(pick_entries(&listing, category), vec!["kettle", "grinder"]);

    // At full depth the walk reads notes, and `.draft` stays out.
    assert_eq!(pick_entries(&listing, None), vec!["Fellow", "Comandante"]);
}

/// The 500-note cap counts across every matched folder, not per folder.
#[tokio::test]
async fn the_corpus_cap_counts_notes_across_all_matched_folders() {
    let vault = tempfile::tempdir().unwrap();
    for year in ["2024", "2025", "2026"] {
        for n in 0..200 {
            write_note(
                vault.path(),
                &format!("Years/{year}/{n:03}.md"),
                "---\nx: 1\n---\n",
            );
        }
    }

    let paths = corpus_paths(vault.path(), "Years/%Y/{{n}}.md").await;
    assert_eq!(paths.len(), 500);
}

/// The cap keeps the newest names: every folder level is walked Z to A, so
/// of 600 date-named notes the 100 dropped are the oldest.
#[tokio::test]
async fn the_corpus_cap_keeps_the_newest_names() {
    let vault = tempfile::tempdir().unwrap();
    let start = chrono::NaiveDate::from_ymd_opt(2025, 3, 1).unwrap();
    let mut all: Vec<String> = (0..600)
        .map(|i| {
            let day = start + chrono::Days::new(i);
            let rel = format!("Daily/{}/{}.md", day.format("%Y"), day.format("%Y-%m-%d"));
            write_note(vault.path(), &rel, "---\nx: 1\n---\n");
            rel
        })
        .collect();

    let paths = corpus_paths(vault.path(), "Daily/%Y/%Y-%m-%d.md").await;

    all.sort();
    all.reverse();
    let (kept, dropped) = all.split_at(500);
    assert_eq!(paths.len(), 500);
    assert_eq!(paths.first(), kept.first(), "newest name first");
    assert_eq!(paths.last(), kept.last(), "oldest kept name last");
    assert!(
        dropped.iter().all(|d| !paths.contains(d)),
        "the 100 oldest are dropped"
    );
    assert!(paths == kept, "the newest 500, in Z-to-A order");
}

/// `rank_by = "none"` keeps scan order, which is now newest name first.
#[tokio::test]
async fn rank_by_none_shows_priors_in_z_to_a_scan_order() {
    let vault = tempfile::tempdir().unwrap();
    for name in ["a", "b", "c", "d"] {
        write_note(
            vault.path(),
            &format!("Notes/{name}.md"),
            "---\nx: 1\n---\n",
        );
    }
    let toml = r#"
[vault]
base_path = "/tmp"

[modules.note]
mode = "create"
path = "Notes/{{title}}.md"

[modules.note.priors]
rank_by = "none"

[[modules.note.fields]]
name = "title"
field_type = "text"
prompt = "Title"
"#;
    let module = Config::from_toml(toml).unwrap().modules["note"].clone();

    let panel = pour::priors::resolve_panel(&fs_over(vault.path()), &module, &HashMap::new(), None)
        .await
        .unwrap();
    let paths: Vec<&str> = panel.columns.iter().map(|c| c.path.as_str()).collect();
    assert_eq!(paths, vec!["Notes/d.md", "Notes/c.md", "Notes/b.md"]);
}

// ── Module roots ─────────────────────────────────────────────────────────────

/// A module with its own `base_path` reads priors from that root, over the
/// filesystem, as its writes do (`Transport::for_module`), even when the vault
/// has a folder of the same name.
#[tokio::test]
async fn a_module_with_its_own_root_reads_priors_from_that_root() {
    let vault = tempfile::tempdir().unwrap();
    let root = tempfile::tempdir().unwrap();
    write_note(
        root.path(),
        "Inbox/2026/root-a.md",
        "---\nsource: root\n---\n",
    );
    write_note(
        root.path(),
        "Inbox/2026/root-b.md",
        "---\nsource: root\n---\n",
    );
    write_note(
        vault.path(),
        "Inbox/2026/vault-a.md",
        "---\nsource: vault\n---\n",
    );

    let modules = format!(
        r#"
[modules.lyra]
mode = "create"
path = "Inbox/%Y/{{{{title}}}}.md"
base_path = {:?}

[[modules.lyra.fields]]
name = "source"
field_type = "text"
prompt = "Source"
"#,
        root.path().to_string_lossy()
    );
    let mut app = app_over(vault.path(), &modules, "lyra");

    pour::tui::resolve_priors(&mut app, "lyra").await;

    let panel = app.form_state.as_ref().unwrap().priors_panel.as_ref();
    let panel = panel.expect("create module with a frontmatter field");
    let mut paths: Vec<&str> = panel.columns.iter().map(|c| c.path.as_str()).collect();
    paths.sort();
    assert_eq!(paths, vec!["Inbox/2026/root-a.md", "Inbox/2026/root-b.md"]);
    assert!(
        panel
            .columns
            .iter()
            .all(|c| panel.cell(c, "source") == Some("root")),
        "no prior comes from the vault"
    );
}
