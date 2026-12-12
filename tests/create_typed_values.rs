//! Create mode writes `number`, `toggle` and `counter` fields as typed YAML
//! (#83): bare, and normalized the way update mode writes them. Text and
//! select fields that look like a number or boolean stay quoted.
//!
//! Every case runs from both entry points that reach `write_create`, the
//! TUI's submit and `pour serve`'s, over the filesystem and over the stand-in
//! Obsidian (tests/support/obsidian.rs). Both submits reach POUR_HOME, so each
//! test binds a `StateHome`. Names and values are invented.

mod common;
#[path = "support/obsidian.rs"]
mod obsidian;

use std::path::Path;
use std::sync::Arc;

use axum::body::to_bytes;
use axum::http::{Request, StatusCode};
use serde_json::{Value, json};
use tower::ServiceExt as _;

use common::StateHome;
use obsidian::{Obsidian, Reply};
use pour::app::{App, Screen};
use pour::config::Config;
use pour::data::cache::Cache;
use pour::data::field_presets::FieldPresets;
use pour::data::frontmatter_read::FrontmatterValue;
use pour::data::history::History;
use pour::data::presets::Presets;
use pour::priors::search::fetch_corpus;
use pour::server::idempotency::IdempotencyCache;
use pour::server::{AppState, auth, handlers, not_found_handler};
use pour::transport::fs::FsWriter;
use pour::transport::{Transport, TransportMode};

const CONFIG: &str = r#"
[vault]
base_path = "{base}"

[modules.brew]
mode = "create"
path = "Brews/brew.md"

[[modules.brew.fields]]
name = "rating"
field_type = "number"
prompt = "Rating"

[[modules.brew.fields]]
name = "cannabis"
field_type = "toggle"
prompt = "Partaken?"

[[modules.brew.fields]]
name = "water"
field_type = "counter"
prompt = "Water"

[[modules.brew.fields]]
name = "note"
field_type = "text"
prompt = "Note"

[[modules.brew.fields]]
name = "method"
field_type = "static_select"
prompt = "Method"
options = ["V60", "yes"]

[[modules.brew.fields]]
name = "varietal"
field_type = "dynamic_select"
prompt = "Varietal"
source = "Varietals"

[[modules.brew.fields]]
name = "recipe"
field_type = "composite_array"
prompt = "Recipe"

[[modules.brew.fields.sub_fields]]
name = "pour"
field_type = "number"
prompt = "Pour"

[[modules.brew.fields.sub_fields]]
name = "stage"
field_type = "text"
prompt = "Stage"
"#;

const NOTE: &str = "Brews/brew.md";

fn config(vault: &Path) -> Config {
    let base = vault.to_string_lossy().replace('\\', "/");
    Config::from_toml(&CONFIG.replace("{base}", &base)).expect("fixture config should load")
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

/// Today's date. Read before and after a write, so a run that straddles
/// midnight still passes.
fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

/// An empty vault with the `Brews/` folder: the stand-in's PUT, unlike
/// Obsidian's, doesn't create folders.
fn vault() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("Brews")).unwrap();
    dir
}

fn transport(vault: &Path, obsidian: Option<&Obsidian>) -> (Transport, TransportMode) {
    match obsidian {
        None => (
            Transport::Fs(FsWriter::new(vault.to_path_buf())),
            TransportMode::FileSystem,
        ),
        Some(o) => (o.transport(vault), TransportMode::Api),
    }
}

/// The note one capture of `values` writes, with today's date as `{today}`.
async fn capture(entry: Entry, backend: Backend, values: &[(&str, &str)]) -> String {
    capture_with(entry, backend, values, &[]).await
}

/// [`capture`], with `recipe` holding `rows`.
async fn capture_with(
    entry: Entry,
    backend: Backend,
    values: &[(&str, &str)],
    rows: &[[&str; 2]],
) -> String {
    let rows: Vec<Vec<String>> = rows
        .iter()
        .map(|row| row.iter().map(|c| c.to_string()).collect())
        .collect();
    let vault = vault();
    let obsidian = match backend {
        Backend::Fs => None,
        Backend::Api => Some(Obsidian::over(vault.path(), |_| None)),
    };
    let start = today();
    match entry {
        Entry::Tui => tui_submit(vault.path(), obsidian.as_ref(), values, rows).await,
        Entry::Serve => serve_submit(vault.path(), obsidian.as_ref(), values, rows).await,
    }
    let note = std::fs::read_to_string(vault.path().join(NOTE)).unwrap();
    [start, today()]
        .iter()
        .fold(note, |note, day| note.replace(day.as_str(), "{today}"))
}

async fn tui_submit(
    vault: &Path,
    obsidian: Option<&Obsidian>,
    values: &[(&str, &str)],
    rows: Vec<Vec<String>>,
) {
    let state = tempfile::tempdir().unwrap();
    let mut app = App::new(
        config(vault),
        transport(vault, obsidian).0,
        History::load_from(state.path().join("history.json")),
        Presets::empty(),
        FieldPresets::empty(),
    );
    let mut cache = Cache::load_from(state.path().join("cache.json"));
    app.selected_module = app.module_keys.iter().position(|k| k == "brew").unwrap();
    let mut form = app.init_form("brew").expect("form opens");
    for (name, value) in values {
        form.field_values
            .insert(name.to_string(), value.to_string());
    }
    form.composite_values.insert("recipe".to_string(), rows);
    app.form_state = Some(form);

    pour::tui::handle_submit(&mut app, &mut cache).await;

    assert_eq!(
        app.screen,
        Screen::Summary,
        "{values:?}: {:?}",
        app.form_state.map(|f| f.validation_errors)
    );
}

async fn serve_submit(
    vault: &Path,
    obsidian: Option<&Obsidian>,
    values: &[(&str, &str)],
    rows: Vec<Vec<String>>,
) {
    use axum::{Router, middleware, routing::post};

    let (transport, mode) = transport(vault, obsidian);
    let state = AppState {
        transport_mode: mode,
        token: "test-token".to_string(),
        config: Arc::new(config(vault)),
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

    let field_values: serde_json::Map<String, Value> = values
        .iter()
        .map(|(k, v)| (k.to_string(), json!(v)))
        .collect();
    let request = Request::builder()
        .method("POST")
        .uri("/api/v1/submit/brew")
        .header("Content-Type", "application/json")
        .header("Authorization", "Bearer test-token")
        .body(axum::body::Body::from(
            json!({ "field_values": field_values, "composite_data": { "recipe": rows } })
                .to_string(),
        ))
        .unwrap();
    let response = router.oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 128 * 1024).await.unwrap();
    assert_eq!(
        status,
        StatusCode::CREATED,
        "{values:?}: {}",
        String::from_utf8_lossy(&bytes)
    );
}

/// The note a capture of only `lines` writes.
fn note_of(lines: &str) -> String {
    format!("---\ndate: {{today}}\n{lines}---\n")
}

// ── number ───────────────────────────────────────────────────────────────────

#[tokio::test]
async fn a_number_lands_bare_and_normalized() {
    let _home = StateHome::new().await;
    for (entry, backend) in EVERY_WAY {
        for (typed, written) in [
            ("4", "4"),
            ("15.5", "15.5"),
            ("-3", "-3"),
            ("18.0", "18"),
            ("1e3", "1000"),
            ("007", "7"),
            // `pour serve` checks the trimmed value and passes this one on.
            (" 12 ", "12"),
        ] {
            assert_eq!(
                capture(entry, backend, &[("rating", typed)]).await,
                note_of(&format!("rating: {written}\n")),
                "{entry:?} over {backend:?}: {typed:?}"
            );
        }
    }
}

#[tokio::test]
async fn inf_nan_and_infinity_stay_quoted() {
    // `pour serve` accepts these as numbers, but YAML reads them bare as
    // strings, so they keep the quotes they had.
    let _home = StateHome::new().await;
    for (entry, backend) in EVERY_WAY {
        for typed in ["inf", "NaN", "infinity"] {
            assert_eq!(
                capture(entry, backend, &[("rating", typed)]).await,
                note_of(&format!("rating: \"{typed}\"\n")),
                "{entry:?} over {backend:?}: {typed:?}"
            );
        }
    }
}

// ── toggle ───────────────────────────────────────────────────────────────────

#[tokio::test]
async fn a_toggle_lands_as_a_bare_boolean() {
    let _home = StateHome::new().await;
    for (entry, backend) in EVERY_WAY {
        for (typed, written) in [("true", "true"), ("false", "false")] {
            assert_eq!(
                capture(entry, backend, &[("cannabis", typed)]).await,
                note_of(&format!("cannabis: {written}\n")),
                "{entry:?} over {backend:?}: {typed:?}"
            );
        }
    }
}

#[tokio::test]
async fn pour_serve_writes_the_boolean_a_toggle_token_means() {
    let _home = StateHome::new().await;
    for backend in [Backend::Fs, Backend::Api] {
        for (typed, written) in [
            ("yes", "true"),
            ("On", "true"),
            ("1", "true"),
            ("NO", "false"),
            ("off", "false"),
            ("0", "false"),
        ] {
            assert_eq!(
                capture(Entry::Serve, backend, &[("cannabis", typed)]).await,
                note_of(&format!("cannabis: {written}\n")),
                "over {backend:?}: {typed:?}"
            );
        }
    }
}

// ── counter ──────────────────────────────────────────────────────────────────

#[tokio::test]
async fn a_counter_lands_as_a_bare_count() {
    // A new note has no prior value, so adding and setting agree.
    let _home = StateHome::new().await;
    for (entry, backend) in EVERY_WAY {
        for (typed, written) in [("16", "16"), ("=16", "16"), ("-8", "-8"), ("2.50", "2.5")] {
            assert_eq!(
                capture(entry, backend, &[("water", typed)]).await,
                note_of(&format!("water: {written}\n")),
                "{entry:?} over {backend:?}: {typed:?}"
            );
        }
    }
}

#[tokio::test]
async fn a_blank_counter_writes_no_key() {
    let _home = StateHome::new().await;
    for (entry, backend) in EVERY_WAY {
        assert_eq!(
            capture(entry, backend, &[("water", ""), ("rating", "4")]).await,
            note_of("rating: 4\n"),
            "{entry:?} over {backend:?}"
        );
    }
}

#[tokio::test]
async fn a_whitespace_only_typed_value_writes_no_key() {
    // `pour serve` skips the check on a value that trims to empty and passes
    // it on. A text field holding only spaces keeps them, as before.
    let _home = StateHome::new().await;
    for backend in [Backend::Fs, Backend::Api] {
        let values = [
            ("rating", "  "),
            ("cannabis", " "),
            ("water", "  "),
            ("note", "  "),
        ];
        assert_eq!(
            capture(Entry::Serve, backend, &values).await,
            note_of("note:   \n"),
            "over {backend:?}"
        );
    }
}

// ── Stays quoted ─────────────────────────────────────────────────────────────

#[tokio::test]
async fn text_and_select_values_that_look_typed_stay_quoted() {
    let _home = StateHome::new().await;
    for (entry, backend) in EVERY_WAY {
        for (note, method) in [("16", "yes"), ("true", "V60")] {
            let values = [("note", note), ("method", method), ("varietal", "62")];
            let method = if method == "yes" { "\"yes\"" } else { method };
            assert_eq!(
                capture(entry, backend, &values).await,
                note_of(&format!(
                    "note: \"{note}\"\nmethod: {method}\nvarietal: \"62\"\n"
                )),
                "{entry:?} over {backend:?}: {values:?}"
            );
        }
    }
}

#[tokio::test]
async fn every_field_together_keeps_field_order() {
    let _home = StateHome::new().await;
    let values = [
        ("rating", "18.0"),
        ("cannabis", "true"),
        ("water", "=16"),
        ("note", "16"),
        ("method", "yes"),
        ("varietal", "62"),
    ];
    for (entry, backend) in EVERY_WAY {
        assert_eq!(
            capture(entry, backend, &values).await,
            note_of(
                "rating: 18\ncannabis: true\nwater: 16\nnote: \"16\"\nmethod: \"yes\"\nvarietal: \"62\"\n"
            ),
            "{entry:?} over {backend:?}"
        );
    }
}

// ── composite_array ──────────────────────────────────────────────────────────

#[tokio::test]
async fn composite_number_cells_are_normalized_in_frontmatter_and_kept_in_the_table() {
    let _home = StateHome::new().await;
    let rows = [["18.0", "bloom"], ["1e3", "main"]];
    let table = "| Pour | Stage |\n|------|-------|\n| 18.0 | bloom |\n| 1e3  | main  |\n";
    for (entry, backend) in EVERY_WAY {
        assert_eq!(
            capture_with(entry, backend, &[], &rows).await,
            format!(
                "{}\n{table}",
                note_of(
                    "recipe:\n  - pour: 18\n    stage: bloom\n  - pour: 1000\n    stage: main\n"
                )
            ),
            "{entry:?} over {backend:?}"
        );
    }
}

#[tokio::test]
async fn composite_inf_nan_and_infinity_cells_are_quoted() {
    // YAML reads these bare as strings, so they are quoted as a `number`
    // field's are. Before #83 they went out bare.
    let _home = StateHome::new().await;
    for (entry, backend) in EVERY_WAY {
        for cell in ["inf", "NaN", "infinity"] {
            let note = capture_with(entry, backend, &[], &[[cell, "rest"]]).await;
            let front = format!("recipe:\n  - pour: \"{cell}\"\n    stage: rest\n");
            assert!(
                note.starts_with(&note_of(&front)),
                "{entry:?} over {backend:?}: {note}"
            );
            assert!(
                note.contains(&format!("| {cell} ")),
                "{entry:?} over {backend:?}: {note}"
            );
        }
    }
}

// ── Read back ────────────────────────────────────────────────────────────────

fn scalar<'a>(fm: &'a pour::data::frontmatter_read::Frontmatter, key: &str) -> Option<&'a str> {
    fm.get(key).and_then(FrontmatterValue::as_scalar)
}

/// Priors read a created note's values the same over both transports: the
/// filesystem parses the bytes, and the API gets Obsidian's JSON for them, a
/// JSON number for a bare number. A `18.0` normalized to `18` reads `18` on
/// both, and quoted values in older notes read the same as bare ones.
#[tokio::test]
async fn priors_read_a_created_note_the_same_over_both_transports() {
    let _home = StateHome::new().await;
    let values = [("rating", "18.0"), ("cannabis", "yes"), ("water", "2.50")];
    let note = capture(Entry::Serve, Backend::Fs, &values).await;
    assert_eq!(
        note,
        note_of("rating: 18\ncannabis: true\nwater: 2.5\n"),
        "the bytes the JSON below stands for"
    );
    let expected = [("rating", "18"), ("cannabis", "true"), ("water", "2.5")];

    let fs_vault = vault();
    std::fs::write(fs_vault.path().join("Brews/a.md"), &note).unwrap();
    let fs = Transport::Fs(FsWriter::new(fs_vault.path().to_path_buf()));
    let corpus = fetch_corpus(&fs, "Brews", None).await;
    assert_eq!(corpus.len(), 1);
    for (key, value) in expected {
        assert_eq!(scalar(&corpus[0].frontmatter, key), Some(value), "{key}");
    }

    // What Obsidian sends for the bare note, and for a note written before
    // the fix, which quoted every value.
    for frontmatter in [
        json!({ "rating": 18, "cannabis": true, "water": 2.5 }),
        json!({ "rating": "18", "cannabis": "true", "water": "2.5" }),
    ] {
        let api_vault = vault();
        std::fs::write(api_vault.path().join("Brews/a.md"), &note).unwrap();
        let body = json!({ "frontmatter": frontmatter, "stat": { "mtime": 1 } }).to_string();
        let obsidian = Obsidian::over(api_vault.path(), move |request| {
            (request.method == "GET" && request.path == "/vault/Brews/a.md")
                .then(|| Reply::Ok(body.clone().into_bytes()))
        });
        let corpus = fetch_corpus(&obsidian.transport(api_vault.path()), "Brews", None).await;
        assert_eq!(corpus.len(), 1, "{frontmatter}");
        for (key, value) in expected {
            assert_eq!(
                scalar(&corpus[0].frontmatter, key),
                Some(value),
                "{key} from {frontmatter}"
            );
        }
    }
}
