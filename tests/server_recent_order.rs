// Recent order through `pour serve` (option-archive spec §8.2, §9, step 7b):
// a submit records its `order = "recent"` picks on the server host, and the
// options endpoint sorts a recent field as the TUI does.
//
// Every submit reaches POUR_HOME (cache, history, recent_options.json), so
// each test binds a `StateHome`. Names are invented. A stored timestamp is
// checked against the `captured_at` the 201 reports, so no test reads the
// clock.

mod common;
#[path = "support/obsidian.rs"]
mod obsidian;

use std::collections::BTreeMap;
use std::io::Write;
use std::sync::{Arc, Mutex};

use axum::body::to_bytes;
use axum::http::{Request, StatusCode};
use serde_json::{Value, json};
use tower::ServiceExt as _;

use common::StateHome;
use obsidian::{Obsidian, Reply};
use pour::config::Config;
use pour::data::presets::Presets;
use pour::data::recent_options::{RecentEntries, load_recent};
use pour::server::{AppState, handlers, not_found_handler};
use pour::transport::fs::FsWriter;
use pour::transport::{Transport, TransportMode};

const CONFIG: &str = r#"
config_version = "0.5.0"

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
order = "recent"

[[modules.brew.fields]]
name = "grind"
field_type = "static_select"
prompt = "Grind"
options = ["Coarse", "Medium", "Fine"]
order = "recent"

[[modules.brew.fields]]
name = "kettle"
field_type = "dynamic_select"
prompt = "Kettle"
source = "Kettles"
allow_create = true
order = "recent"

[[modules.brew.fields]]
name = "cup"
field_type = "dynamic_select"
prompt = "Cup"
source = "Kettles"

[modules.plain]
mode = "create"
path = "Plain/plain.md"

[[modules.plain.fields]]
name = "size"
field_type = "static_select"
prompt = "Size"
options = ["Small", "Large"]

[templates.bean]
path = "Beans/{{name}}.md"

[[templates.bean.fields]]
name = "roaster"
field_type = "text"
prompt = "Roaster"

[templates.bean.archive]
folder = "archive"
restock = []
"#;

const NOTE: &str = "---\ndate: 2026-03-02\n---\n";

fn vault() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for file in [
        "Brews/.keep",
        "Plain/.keep",
        "Beans/Amber Hill.md",
        "Beans/Blue Door.md",
        "Beans/Cedar Row.md",
        "Beans/archive/Juniper Lane.md",
        "Kettles/Copper Neck.md",
    ] {
        let path = dir.path().join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, NOTE).unwrap();
    }
    dir
}

fn router(transport: Transport, mode: TransportMode) -> axum::Router {
    use axum::{Router, middleware, routing::get, routing::post};
    use pour::server::idempotency::IdempotencyCache;
    use pour::server::{auth, method_not_allowed_handler};

    let state = AppState {
        transport_mode: mode,
        token: "test-token".to_string(),
        config: Arc::new(Config::from_toml(CONFIG).expect("fixture config should load")),
        transport: Arc::new(transport),
        idempotency: Arc::new(IdempotencyCache::new()),
        presets: Arc::new(tokio::sync::Mutex::new(Presets::empty())),
    };
    let api = Router::new()
        .route("/api/v1/submit/:module", post(handlers::submit::handler))
        .route(
            "/api/v1/options/:module/:field",
            get(handlers::options::handler),
        )
        .method_not_allowed_fallback(method_not_allowed_handler)
        .route_layer(middleware::from_fn_with_state(state.clone(), auth));
    Router::new()
        .merge(api)
        .fallback(not_found_handler)
        .with_state(state)
}

fn fs(root: &std::path::Path) -> (Transport, TransportMode) {
    (
        Transport::Fs(FsWriter::new(root.to_path_buf())),
        TransportMode::FileSystem,
    )
}

async fn send(app: axum::Router, request: Request<axum::body::Body>) -> (StatusCode, Value) {
    let response = app.oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 128 * 1024).await.unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

async fn submit(
    transport: (Transport, TransportMode),
    module: &str,
    body: Value,
) -> (StatusCode, Value) {
    let request = Request::builder()
        .method("POST")
        .uri(format!("/api/v1/submit/{module}"))
        .header("Content-Type", "application/json")
        .header("Authorization", "Bearer test-token")
        .body(axum::body::Body::from(body.to_string()))
        .unwrap();
    send(router(transport.0, transport.1), request).await
}

fn entries(list: &[(&str, &str)]) -> RecentEntries {
    list.iter()
        .map(|(n, t)| (n.to_string(), t.to_string()))
        .collect()
}

fn seed(recent: &[(&str, RecentEntries)]) {
    let recent: BTreeMap<_, _> = recent.iter().cloned().collect();
    let path = pour::paths::recent_options_path();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, serde_json::to_string_pretty(&recent).unwrap()).unwrap();
}

fn recorded(key: &str) -> Vec<String> {
    load_recent()
        .get(key)
        .map(|e| e.keys().cloned().collect())
        .unwrap_or_default()
}

// ── Submit ───────────────────────────────────────────────────────────────────

#[tokio::test]
async fn a_submit_records_its_picks_at_captured_at() {
    let _home = StateHome::new().await;
    seed(&[
        // Not a config option any more: pruned.
        (
            "brew.grind",
            entries(&[("Extra Fine", "2026-11-01T08:00:00Z")]),
        ),
        // Not on the shelf: a server dynamic_select never prunes.
        ("brew.bean", entries(&[("Old Lot", "2026-11-01T08:00:00Z")])),
        ("gone.field", entries(&[("Old", "2026-11-01T08:00:00Z")])),
    ]);
    let root = vault();
    let (status, body) = submit(
        fs(root.path()),
        "brew",
        json!({ "field_values": { "bean": "Blue Door", "grind": "Fine", "cup": "Copper Neck" } }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let at = body["captured_at"].as_str().unwrap().to_string();

    let recent = load_recent();
    assert_eq!(
        recent["brew.bean"],
        entries(&[("Blue Door", &at), ("Old Lot", "2026-11-01T08:00:00Z")])
    );
    assert_eq!(recent["brew.grind"], entries(&[("Fine", &at)]));
    assert_eq!(recent["gone.field"].len(), 1);
    // `cup` isn't in recent order, and `kettle` was left empty.
    assert!(!recent.contains_key("brew.cup"));
    assert!(!recent.contains_key("brew.kettle"));
}

#[tokio::test]
async fn a_later_stored_pick_is_not_pushed_down_by_a_late_capture() {
    let _home = StateHome::new().await;
    seed(&[(
        "brew.bean",
        entries(&[("Blue Door", "2999-01-01T00:00:00Z")]),
    )]);
    let root = vault();
    let (status, body) = submit(
        fs(root.path()),
        "brew",
        json!({ "field_values": { "bean": "Blue Door" } }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(
        load_recent()["brew.bean"],
        entries(&[("Blue Door", "2999-01-01T00:00:00Z")])
    );
}

#[tokio::test]
async fn a_created_note_is_recorded_under_its_file_stem() {
    let _home = StateHome::new().await;
    let root = vault();
    let (status, body) = submit(
        fs(root.path()),
        "brew",
        json!({ "field_values": { "kettle": "Fog: Lot." } }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["auto_created"][0]["vault_path"], "Kettles/Fog- Lot.md");
    assert_eq!(recorded("brew.kettle"), ["Fog- Lot"]);
}

#[tokio::test]
async fn a_use_once_records_nothing() {
    let _home = StateHome::new().await;
    let root = vault();
    let (status, body) = submit(
        fs(root.path()),
        "brew",
        json!({ "field_values": { "bean": "Juniper Lane", "grind": "Coarse" } }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["warnings"][0]["code"], "option_archived", "{body}");
    assert!(recorded("brew.bean").is_empty());
    assert_eq!(recorded("brew.grind"), ["Coarse"]);
}

#[tokio::test]
async fn a_module_with_no_recent_field_never_writes_the_file() {
    let _home = StateHome::new().await;
    let root = vault();
    let (status, body) = submit(
        fs(root.path()),
        "plain",
        json!({ "field_values": { "size": "Large" } }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert!(!pour::paths::recent_options_path().exists());
}

#[tokio::test]
async fn a_failed_write_records_nothing() {
    let _home = StateHome::new().await;
    let root = vault();
    let obsidian = Obsidian::over(root.path(), |r| {
        (r.method == "PUT" && r.path.starts_with("/vault/Brews/")).then_some(Reply::Status(500))
    });
    let transport = (obsidian.transport(root.path()), TransportMode::Api);
    let (status, body) = submit(
        transport,
        "brew",
        json!({ "field_values": { "bean": "Blue Door", "grind": "Fine" } }),
    )
    .await;
    assert!(status.is_server_error(), "{status}: {body}");
    assert!(!pour::paths::recent_options_path().exists());
}

/// Collects what a `tracing` subscriber writes.
#[derive(Clone, Default)]
struct Logs(Arc<Mutex<Vec<u8>>>);

impl Write for Logs {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[tokio::test]
async fn a_failed_record_is_logged_and_the_201_is_unchanged() {
    let _home = StateHome::new().await;
    std::fs::create_dir_all(pour::paths::recent_options_path()).unwrap();
    let logs = Logs::default();
    let writer = logs.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(move || writer.clone())
        .with_ansi(false)
        .with_max_level(tracing::Level::WARN)
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);

    let root = vault();
    let (status, body) = submit(
        fs(root.path()),
        "brew",
        json!({ "field_values": { "bean": "Blue Door", "grind": "Fine" } }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["vault_path"], "Brews/brew.md");
    assert!(body.get("warnings").is_none_or(Value::is_null), "{body}");
    assert!(root.path().join("Brews/brew.md").exists());

    let logged = String::from_utf8(logs.0.lock().unwrap().clone()).unwrap();
    let line = logged
        .lines()
        .find(|l| l.contains("recent options not recorded"))
        .unwrap_or_else(|| panic!("no log line:\n{logged}"));
    assert!(line.contains("WARN"), "{line}");
    assert!(line.contains("module=brew"), "{line}");
    assert!(line.contains("error="), "{line}");
    assert!(
        !line.contains("Blue Door") && !line.contains("Fine"),
        "{line}"
    );
}

// ── Options endpoint ─────────────────────────────────────────────────────────

#[tokio::test]
async fn the_options_endpoint_returns_a_recent_field_in_the_tuis_order() {
    let _home = StateHome::new().await;
    seed(&[(
        "brew.bean",
        entries(&[
            ("Cedar Row", "2026-12-09T08:00:00Z"),
            ("Blue Door", "2026-12-10T08:00:00Z"),
        ]),
    )]);
    let root = vault();
    let obsidian = Obsidian::over(root.path(), |_| None);
    let request = Request::builder()
        .uri("/api/v1/options/brew/bean")
        .header("Authorization", "Bearer test-token")
        .body(axum::body::Body::empty())
        .unwrap();
    let (status, body) = send(
        router(obsidian.transport(root.path()), TransportMode::Api),
        request,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body,
        json!({
            "options": ["Blue Door", "Cedar Row", "Amber Hill"],
            "source_path": "Beans",
            "tier": "transport"
        })
    );
    // An archive-enabled template, but only the listing.
    let paths: Vec<String> = obsidian.requests().into_iter().map(|r| r.path).collect();
    assert_eq!(paths, ["/vault/Beans/"]);
}
