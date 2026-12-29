//! A note created through a template writes its `number` fields as typed YAML
//! (#83): bare, and normalized the way update mode writes them. The archive
//! log's row 1 keeps each value as typed, since a cell is text for people.
//!
//! Both callers of `autocreate::new_note_content` run here, the TUI sub-form
//! and `pour serve`'s autocreate step, over the filesystem and over the
//! stand-in Obsidian (tests/support/obsidian.rs), for a template with an
//! archive table and one without. Both reach POUR_HOME, so each test binds a
//! `StateHome`. Names and values are invented.

mod common;
#[path = "support/obsidian.rs"]
mod obsidian;

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use axum::body::to_bytes;
use axum::http::{Request, StatusCode};
use serde_json::json;
use tower::ServiceExt as _;

use common::StateHome;
use obsidian::Obsidian;
use pour::app::App;
use pour::config::Config;
use pour::data::cache::Cache;
use pour::data::field_presets::FieldPresets;
use pour::data::history::History;
use pour::data::presets::Presets;
use pour::server::idempotency::IdempotencyCache;
use pour::server::{AppState, auth, handlers, not_found_handler};
use pour::transport::fs::FsWriter;
use pour::transport::{Transport, TransportMode};

/// `bean` creates through a template with an archive table, `grinder` through
/// one without. Each template has a `number` field with no default and one
/// with `default = "340"`, and a `text` field.
const CONFIG: &str = r#"
[vault]
base_path = "/tmp/vault"

[modules.brew]
mode = "create"
path = "Brews/brew.md"

[[modules.brew.fields]]
name = "bean"
field_type = "dynamic_select"
prompt = "Bean"
source = "Beans"
allow_create = true
create_template = "bean"

[[modules.brew.fields]]
name = "grinder"
field_type = "dynamic_select"
prompt = "Grinder"
source = "Grinders"
allow_create = true
create_template = "grinder"

[templates.bean]
path = "Beans/{{name}}.md"

[[templates.bean.fields]]
name = "price"
field_type = "number"
prompt = "Price"

[[templates.bean.fields]]
name = "weight"
field_type = "number"
prompt = "Weight"
default = "340"

[[templates.bean.fields]]
name = "lot"
field_type = "text"
prompt = "Lot"

[templates.bean.archive]
folder = "archive"
restock = ["price", "weight", "lot"]

[templates.grinder]
path = "Grinders/{{name}}.md"

[[templates.grinder.fields]]
name = "price"
field_type = "number"
prompt = "Price"

[[templates.grinder.fields]]
name = "weight"
field_type = "number"
prompt = "Weight"
default = "340"

[[templates.grinder.fields]]
name = "lot"
field_type = "text"
prompt = "Lot"
"#;

fn config() -> Config {
    Config::from_toml(CONFIG).expect("fixture config should load")
}

#[derive(Clone, Copy, Debug)]
enum Backend {
    Fs,
    Api,
}

#[derive(Clone, Copy, Debug)]
enum Entry {
    Tui,
    Serve,
}

const EVERY_WAY: [(Entry, Backend); 4] = [
    (Entry::Tui, Backend::Fs),
    (Entry::Tui, Backend::Api),
    (Entry::Serve, Backend::Fs),
    (Entry::Serve, Backend::Api),
];

/// The two fields, by the folder their notes go in.
const FIELDS: [(&str, &str); 2] = [("bean", "Beans"), ("grinder", "Grinders")];

fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

/// The note `field` creates for `name` from the template `inputs`, with
/// today's date as `{today}`.
async fn create(
    entry: Entry,
    backend: Backend,
    field: &str,
    name: &str,
    inputs: &[(&str, &str)],
) -> String {
    let vault = tempfile::tempdir().unwrap();
    // The stand-in's PUT, unlike Obsidian's, doesn't create folders. A note
    // in each option folder keeps its listing from falling back to the cache,
    // which an earlier create in the same test has added the name to.
    std::fs::create_dir_all(vault.path().join("Brews")).unwrap();
    for (_, folder) in FIELDS {
        std::fs::create_dir_all(vault.path().join(folder)).unwrap();
        std::fs::write(vault.path().join(folder).join("Other.md"), "---\n---\n").unwrap();
    }
    let obsidian = match backend {
        Backend::Fs => None,
        Backend::Api => Some(Obsidian::over(vault.path(), |_| None)),
    };
    let (transport, mode) = match &obsidian {
        None => (
            Transport::Fs(FsWriter::new(vault.path().to_path_buf())),
            TransportMode::FileSystem,
        ),
        Some(o) => (o.transport(vault.path()), TransportMode::Api),
    };
    let inputs: HashMap<String, String> = inputs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    let start = today();
    match entry {
        Entry::Tui => tui_create(vault.path(), transport, field, name, &inputs).await,
        Entry::Serve => serve_create(transport, mode, field, name, &inputs).await,
    }
    let folder = FIELDS.iter().find(|(f, _)| *f == field).unwrap().1;
    let note = std::fs::read_to_string(vault.path().join(format!("{folder}/{name}.md")))
        .unwrap_or_else(|e| panic!("{entry:?} over {backend:?} created no note: {e}"));
    [start, today()]
        .iter()
        .fold(note, |note, day| note.replace(day.as_str(), "{today}"))
}

async fn tui_create(
    vault: &Path,
    transport: Transport,
    field: &str,
    name: &str,
    inputs: &HashMap<String, String>,
) {
    let state = tempfile::tempdir().unwrap();
    let mut app = App::new(
        config(),
        transport,
        History::load_from(state.path().join("history.json")),
        Presets::empty(),
        FieldPresets::empty(),
    );
    app.selected_module = app.module_keys.iter().position(|k| k == "brew").unwrap();
    app.form_state = app.init_form("brew");
    let mut cache = Cache::load_from(vault.join("cache.json"));
    pour::tui::handle_create_from_template(&mut app, &mut cache, field, field, name, inputs).await;
}

async fn serve_create(
    transport: Transport,
    mode: TransportMode,
    field: &str,
    name: &str,
    inputs: &HashMap<String, String>,
) {
    use axum::{Router, middleware, routing::post};

    let state = AppState {
        transport_mode: mode,
        token: "test-token".to_string(),
        config: Arc::new(config()),
        transport: Arc::new(transport),
        idempotency: Arc::new(IdempotencyCache::new()),
        presets: Arc::new(tokio::sync::Mutex::new(Presets::empty())),
    };
    let api = Router::new()
        .route("/api/v1/submit/:module", post(handlers::submit::handler))
        .route_layer(middleware::from_fn_with_state(state.clone(), auth));
    let router = Router::new()
        .merge(api)
        .fallback(not_found_handler)
        .with_state(state);

    let body = json!({
        "field_values": { field: name },
        "auto_create_inputs": { field: inputs },
    });
    let request = Request::builder()
        .method("POST")
        .uri("/api/v1/submit/brew")
        .header("Content-Type", "application/json")
        .header("Authorization", "Bearer test-token")
        .body(axum::body::Body::from(body.to_string()))
        .unwrap();
    let response = router.oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 128 * 1024).await.unwrap();
    let text = String::from_utf8_lossy(&bytes);
    assert_eq!(status, StatusCode::CREATED, "{text}");
    assert!(!text.contains("autocreate_failed"), "{text}");
}

/// A `bean` note: `keys` after `name`, then the archive keys and a log of row
/// 1 with `cells`.
fn bean_note(name: &str, keys: &str, cells: &str) -> String {
    format!(
        "---\ndate: {{today}}\nname: {name}\n{keys}status: shelf\nstocked: 1\nlast_added: {{today}}\n---\n\n## Log\n\n| added | price | weight | lot | removed |\n| --- | --- | --- | --- | --- |\n| {{today}} | {cells} |  |\n"
    )
}

/// A `grinder` note: `keys` after `name`.
fn grinder_note(name: &str, keys: &str) -> String {
    format!("---\ndate: {{today}}\nname: {name}\n{keys}---\n")
}

// ── number ───────────────────────────────────────────────────────────────────

#[tokio::test]
async fn a_template_number_lands_bare_and_normalized_and_the_cell_keeps_it_as_typed() {
    let _home = StateHome::new().await;
    let inputs = [("price", "18.0"), ("weight", "1e3"), ("lot", "7")];
    for (entry, backend) in EVERY_WAY {
        let at = format!("{entry:?} over {backend:?}");
        assert_eq!(
            create(entry, backend, "bean", "Dusk Washed", &inputs).await,
            bean_note(
                "Dusk Washed",
                "price: 18\nweight: 1000\nlot: \"7\"\n",
                "18.0 | 1e3 | 7"
            ),
            "{at}"
        );
        assert_eq!(
            create(entry, backend, "grinder", "Burr One", &inputs).await,
            grinder_note("Burr One", "price: 18\nweight: 1000\nlot: \"7\"\n"),
            "{at}"
        );
    }
}

#[tokio::test]
async fn a_number_default_lands_bare() {
    let _home = StateHome::new().await;
    let inputs = [("price", "21")];
    for (entry, backend) in EVERY_WAY {
        let at = format!("{entry:?} over {backend:?}");
        assert_eq!(
            create(entry, backend, "bean", "Dusk Washed", &inputs).await,
            bean_note("Dusk Washed", "price: 21\nweight: 340\n", "21 | 340 | "),
            "{at}"
        );
        assert_eq!(
            create(entry, backend, "grinder", "Burr One", &inputs).await,
            grinder_note("Burr One", "price: 21\nweight: 340\n"),
            "{at}"
        );
    }
}

// ── Stays as it was ──────────────────────────────────────────────────────────

#[tokio::test]
async fn a_template_number_that_does_not_parse_is_written_as_text_as_before() {
    // Template `number` fields have no submit check, so these reach the
    // writer. `inf` reads as a number to Rust and as a string to YAML, so it
    // keeps its quotes; the others are plain YAML strings and stay unquoted.
    let _home = StateHome::new().await;
    for (entry, backend) in EVERY_WAY {
        for (typed, written) in [
            ("1-2", "1-2"),
            (".", "."),
            ("about 250", "about 250"),
            ("inf", "\"inf\""),
        ] {
            let inputs = [("price", typed)];
            let at = format!("{entry:?} over {backend:?}: {typed:?}");
            assert_eq!(
                create(entry, backend, "bean", "Dusk Washed", &inputs).await,
                bean_note(
                    "Dusk Washed",
                    &format!("price: {written}\nweight: 340\n"),
                    &format!("{typed} | 340 | ")
                ),
                "{at}"
            );
            assert_eq!(
                create(entry, backend, "grinder", "Burr One", &inputs).await,
                grinder_note("Burr One", &format!("price: {written}\nweight: 340\n")),
                "{at}"
            );
        }
    }
}

#[test]
fn a_number_default_that_does_not_parse_is_written_as_text_as_before() {
    let toml = CONFIG.replace("default = \"340\"", "default = \"about 250\"");
    let config = Config::from_toml(&toml).expect("fixture config should load");
    let templates = config.templates.unwrap();
    let note = pour::autocreate::new_note_content(
        &templates["grinder"],
        "Burr One",
        &HashMap::new(),
        "2026-12-01",
    )
    .unwrap();
    assert_eq!(
        note,
        "---\ndate: 2026-12-01\nname: Burr One\nweight: about 250\n---\n"
    );
}

#[tokio::test]
async fn a_name_that_looks_like_a_number_or_boolean_stays_quoted() {
    let _home = StateHome::new().await;
    for (entry, backend) in EVERY_WAY {
        for name in ["2026", "true"] {
            let at = format!("{entry:?} over {backend:?}: {name:?}");
            let quoted = format!("\"{name}\"");
            assert_eq!(
                create(entry, backend, "bean", name, &[]).await,
                bean_note(&quoted, "weight: 340\n", " | 340 | "),
                "{at}"
            );
            assert_eq!(
                create(entry, backend, "grinder", name, &[]).await,
                grinder_note(&quoted, "weight: 340\n"),
                "{at}"
            );
        }
    }
}
