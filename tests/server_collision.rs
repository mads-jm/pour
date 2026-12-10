//! `POST /api/v1/submit/{module}` when a create finds a note at its path
//! (contract §6.4, round 12; #66, #67, #68).
//!
//! A `create` capture whose path holds a note gets a final `409 note_exists`
//! on both transports, and the note is left alone. A bare stub whose path
//! holds a note stays an `autocreate_failed` warning on a 201. The API cases
//! run over the stand-in Obsidian (tests/support/obsidian.rs). Every submit
//! reaches POUR_HOME, so each test binds a `StateHome`. Names are invented.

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
use pour::config::Config;
use pour::data::presets::Presets;
use pour::server::idempotency::IdempotencyCache;
use pour::server::{AppState, auth, handlers, not_found_handler};
use pour::transport::fs::FsWriter;
use pour::transport::{Transport, TransportMode};

const CONFIG: &str = r###"
[vault]
base_path = "{base}"

[modules.coffee]
mode = "create"
path = "Coffee/note.md"

[[modules.coffee.fields]]
name = "bean"
field_type = "dynamic_select"
prompt = "Bean"
source = "Coffee/Beans"
allow_create = true

[modules.log]
mode = "append"
path = "Log/day.md"
append_under_header = "## Log"
append_template = "- {{body}}"

[[modules.log.fields]]
name = "body"
field_type = "text"
prompt = "Body"
"###;

const NOTE: &str = "---\nroaster: Lantern Hill\n---\nmine\n";

fn vault_with(files: &[&str]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for file in files {
        let path = dir.path().join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, NOTE).unwrap();
    }
    dir
}

fn router(vault: &Path, transport: Transport, mode: TransportMode) -> axum::Router {
    use axum::{Router, middleware, routing::post};

    let base = vault.to_string_lossy().replace('\\', "/");
    let config = Config::from_toml(&CONFIG.replace("{base}", &base)).expect("fixture config");
    let state = AppState {
        transport_mode: mode,
        token: "test-token".to_string(),
        config: Arc::new(config),
        transport: Arc::new(transport),
        idempotency: Arc::new(IdempotencyCache::new()),
        presets: Arc::new(tokio::sync::Mutex::new(Presets::empty())),
    };
    let api = Router::new()
        .route("/api/v1/submit/:module", post(handlers::submit::handler))
        .route_layer(middleware::from_fn_with_state(state.clone(), auth));
    Router::new()
        .merge(api)
        .fallback(not_found_handler)
        .with_state(state)
}

fn fs_router(vault: &Path) -> axum::Router {
    let transport = Transport::Fs(FsWriter::new(vault.to_path_buf()));
    router(vault, transport, TransportMode::FileSystem)
}

fn api_router(vault: &Path, obsidian: &Obsidian) -> axum::Router {
    router(vault, obsidian.transport(vault), TransportMode::Api)
}

async fn post(
    router: axum::Router,
    module: &str,
    key: Option<&str>,
    body: Value,
) -> (StatusCode, Value) {
    let mut request = Request::builder()
        .method("POST")
        .uri(format!("/api/v1/submit/{module}"))
        .header("Content-Type", "application/json")
        .header("Authorization", "Bearer test-token");
    if let Some(key) = key {
        request = request.header("Idempotency-Key", key);
    }
    let request = request
        .body(axum::body::Body::from(body.to_string()))
        .unwrap();
    let response = router.oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 128 * 1024).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}

fn read(vault: &Path, path: &str) -> String {
    std::fs::read_to_string(vault.join(path)).unwrap()
}

/// The decoded paths the stand-in saw a PUT for.
fn puts(obsidian: &Obsidian) -> Vec<String> {
    obsidian
        .requests()
        .into_iter()
        .filter(|r| r.method == "PUT")
        .map(|r| obsidian::percent_decode(&r.path))
        .collect()
}

fn assert_note_exists(status: StatusCode, json: &Value, vault_path: &str) {
    assert_eq!(status, StatusCode::CONFLICT, "{json}");
    assert_eq!(json["error"]["code"], "note_exists", "{json}");
    assert_eq!(
        json["error"]["message"],
        format!("A note already exists at {vault_path}.")
    );
    assert!(json["error"].get("details").is_none(), "{json}");
}

// ── 409 note_exists ──────────────────────────────────────────────────────────

#[tokio::test]
async fn create_collision_is_409_note_exists_over_the_filesystem() {
    let _home = StateHome::new().await;
    let vault = vault_with(&["Coffee/note.md", "Coffee/Beans/Kenya.md"]);

    let body = json!({ "field_values": { "bean": "Kenya" } });
    let (status, json) = post(fs_router(vault.path()), "coffee", None, body).await;

    assert_note_exists(status, &json, "Coffee/note.md");
    assert_eq!(read(vault.path(), "Coffee/note.md"), NOTE);
}

/// #66 over the API (#68): the read before the PUT finds the note.
#[tokio::test]
async fn create_collision_is_409_note_exists_over_the_api() {
    let _home = StateHome::new().await;
    let vault = vault_with(&["Coffee/note.md", "Coffee/Beans/Kenya.md"]);
    let obsidian = Obsidian::over(vault.path(), |_| None);

    let body = json!({ "field_values": { "bean": "Kenya" } });
    let (status, json) = post(api_router(vault.path(), &obsidian), "coffee", None, body).await;

    assert_note_exists(status, &json, "Coffee/note.md");
    assert!(puts(&obsidian).is_empty(), "{:?}", obsidian.requests());
    assert_eq!(read(vault.path(), "Coffee/note.md"), NOTE);
}

/// A 409 isn't cached (§9), so resending under the same key runs again and
/// gets the same answer, not a replay or `idempotency_replay_in_flight`.
#[tokio::test]
async fn a_resent_collision_gets_note_exists_again() {
    let _home = StateHome::new().await;
    let vault = vault_with(&["Coffee/note.md", "Coffee/Beans/Kenya.md"]);
    let router = fs_router(vault.path());
    let body = json!({ "field_values": { "bean": "Kenya" } });

    for _ in 0..2 {
        let (status, json) = post(router.clone(), "coffee", Some("key-1"), body.clone()).await;
        assert_note_exists(status, &json, "Coffee/note.md");
    }
    assert_eq!(read(vault.path(), "Coffee/note.md"), NOTE);
}

/// Any other write failure keeps `500 write_error`: an append whose note is
/// missing.
#[tokio::test]
async fn other_write_failures_stay_500_write_error() {
    let _home = StateHome::new().await;
    let vault = vault_with(&[]);

    let body = json!({ "field_values": { "body": "steady pour" } });
    let (status, json) = post(fs_router(vault.path()), "log", None, body).await;

    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{json}");
    assert_eq!(json["error"]["code"], "write_error", "{json}");
    assert!(
        json["error"]["details"]["engine_error"].is_string(),
        "{json}"
    );
}

// ── #65 over the API: the server's autocreate step ───────────────────────────

/// The stand-in lists `Coffee/Beans/` without `Decaf.md`, so the value reads
/// as novel while the note is in the vault. The stub must not be PUT over it.
/// The API listing keeps dot-named entries, so the filesystem test's `.decaf`
/// trick doesn't apply here.
#[tokio::test]
async fn server_autocreate_never_replaces_a_note_the_listing_missed_over_the_api() {
    let _home = StateHome::new().await;
    let vault = vault_with(&["Coffee/Beans/Decaf.md", "Coffee/Beans/Kenya.md"]);
    let obsidian = Obsidian::over(vault.path(), |request| {
        (request.method == "GET" && request.path == "/vault/Coffee/Beans/")
            .then(|| Reply::Ok(json!({ "files": ["Kenya.md"] }).to_string().into_bytes()))
    });

    let body = json!({ "field_values": { "bean": "Decaf" } });
    let (status, json) = post(api_router(vault.path(), &obsidian), "coffee", None, body).await;

    assert_eq!(status, StatusCode::CREATED, "the capture saves: {json}");
    assert_eq!(json["vault_path"], "Coffee/note.md");
    assert_eq!(json["auto_created"].as_array().unwrap().len(), 0, "{json}");
    let warnings = json["warnings"].as_array().unwrap();
    assert_eq!(warnings.len(), 1, "{json}");
    assert_eq!(warnings[0]["code"], "autocreate_failed");
    assert_eq!(warnings[0]["field"], "bean");
    assert_eq!(
        warnings[0]["message"],
        "a note already exists at Coffee/Beans/Decaf.md"
    );
    assert_eq!(puts(&obsidian), ["/vault/Coffee/note.md"]);
    assert_eq!(read(vault.path(), "Coffee/Beans/Decaf.md"), NOTE);
}
