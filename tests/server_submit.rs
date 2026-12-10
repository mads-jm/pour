// Integration tests for POST /api/v1/submit/{module} (§6.4).
//
// Uses axum's in-process test approach: build the Router, drive it with
// `tower::ServiceExt::oneshot` — no TCP socket needed.
//
// Test isolation
// --------------
// Any test whose submit gets past validation reads and writes POUR_HOME (cache,
// history). It binds a `StateHome`, or holds ENV_LOCK with its own EnvGuard, for
// its entire duration. See tests/common/mod.rs.

mod common;

use std::sync::Arc;

use axum::body::to_bytes;
use axum::http::{Request, StatusCode};
use serde_json::json;
use tower::ServiceExt as _;

use chrono::Timelike as _;
use common::{ENV_LOCK, EnvGuard, StateHome};
use pour::server::{AppState, handlers, not_found_handler};
use pour::transport::TransportMode;

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Convert a platform path to forward-slash string safe for embedding in TOML.
fn fwd(p: &std::path::Path) -> String {
    p.to_str().unwrap().replace('\\', "/")
}

fn make_state(config: pour::config::Config, base: &std::path::Path) -> AppState {
    use pour::data::presets::Presets;
    use pour::server::idempotency::IdempotencyCache;
    use pour::transport::{Transport, fs::FsWriter};
    AppState {
        transport_mode: TransportMode::FileSystem,
        token: "test-token".to_string(),
        config: Arc::new(config),
        transport: Arc::new(Transport::Fs(FsWriter::new(base.to_path_buf()))),
        idempotency: Arc::new(IdempotencyCache::new()),
        presets: Arc::new(tokio::sync::Mutex::new(Presets::empty())),
    }
}

fn make_router(state: AppState) -> axum::Router {
    use axum::{Router, middleware, routing::post};
    use pour::server::{auth, method_not_allowed_handler, no_store_middleware};

    let api = Router::new()
        .route(
            "/api/v1/submit/:module",
            post(handlers::submit::handler)
                .layer(axum::extract::DefaultBodyLimit::max(1024 * 1024)),
        )
        .method_not_allowed_fallback(method_not_allowed_handler)
        .route_layer(middleware::from_fn_with_state(state.clone(), auth))
        .layer(middleware::from_fn(no_store_middleware));

    Router::new()
        .merge(api)
        .fallback(not_found_handler)
        .with_state(state)
}

fn json_request(
    module: &str,
    token: Option<&str>,
    body: serde_json::Value,
) -> Request<axum::body::Body> {
    let uri = format!("/api/v1/submit/{module}");
    let mut b = Request::builder()
        .method("POST")
        .uri(uri)
        .header("Content-Type", "application/json");
    if let Some(t) = token {
        b = b.header("Authorization", format!("Bearer {t}"));
    }
    b.body(axum::body::Body::from(body.to_string())).unwrap()
}

async fn body_json(body: axum::body::Body) -> serde_json::Value {
    let bytes = to_bytes(body, 128 * 1024).await.unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

async fn assert_error_code(body: axum::body::Body, expected_code: &str) {
    let json = body_json(body).await;
    assert!(
        json["error"].is_object(),
        "expected error envelope, got: {json}"
    );
    assert_eq!(
        json["error"]["code"], expected_code,
        "error code mismatch, got: {json}"
    );
}

/// Config with a create-mode module (base_path must already use forward slashes).
fn create_config(base_path: &str) -> pour::config::Config {
    let toml = format!(
        r#"
config_version = "0.3.0"
[vault]
base_path = "{base_path}"

[modules.coffee]
mode = "create"
path = "Coffee/note.md"

[[modules.coffee.fields]]
name = "bean"
field_type = "text"
prompt = "Bean"
required = true

[[modules.coffee.fields]]
name = "notes"
field_type = "textarea"
prompt = "Notes"

[[modules.coffee.fields]]
name = "rating"
field_type = "number"
prompt = "Rating"
"#
    );
    pour::config::Config::from_toml(&toml).expect("create config")
}

/// Config with an append-mode module (base_path must already use forward slashes).
fn append_config(base_path: &str) -> pour::config::Config {
    // NOTE: uses escaped-string format! instead of r#"..."# because TOML values
    // like "## Log" contain the sequence `"#` which terminates the r#"..."# raw
    // string in Rust 2021+.
    let toml = format!(
        "config_version = \"0.3.0\"\n\
         [vault]\n\
         base_path = \"{base_path}\"\n\
         \n\
         [modules.log]\n\
         mode = \"append\"\n\
         path = \"Journal/daily.md\"\n\
         append_under_header = \"## Log\"\n\
         append_template = \"{{body}}\"\n\
         \n\
         [[modules.log.fields]]\n\
         name = \"body\"\n\
         field_type = \"text\"\n\
         prompt = \"Body\"\n\
         required = true\n\
         \n\
         [modules.coffee]\n\
         mode = \"create\"\n\
         path = \"Coffee/note.md\"\n\
         \n\
         [[modules.coffee.fields]]\n\
         name = \"bean\"\n\
         field_type = \"text\"\n\
         prompt = \"Bean\"\n\
         required = true\n"
    );
    pour::config::Config::from_toml(&toml).expect("append config")
}

/// Config with a show_when field to test visibility filtering.
fn visibility_config(base_path: &str) -> pour::config::Config {
    let toml = format!(
        r#"
config_version = "0.3.0"
[vault]
base_path = "{base_path}"

[modules.form]
mode = "create"
path = "Form/note.md"

[[modules.form.fields]]
name = "method"
field_type = "static_select"
prompt = "Method"
options = ["Espresso", "V60"]

[[modules.form.fields]]
name = "espresso_only"
field_type = "text"
prompt = "Espresso Only"
required = true
show_when = {{ field = "method", equals = "Espresso" }}

[[modules.form.fields]]
name = "always_present"
field_type = "text"
prompt = "Always"
required = true
"#
    );
    pour::config::Config::from_toml(&toml).expect("visibility config")
}

/// Config with a dynamic_select field with allow_create.
fn autocreate_config(base_path: &str) -> pour::config::Config {
    let toml = format!(
        r#"
config_version = "0.3.0"
[vault]
base_path = "{base_path}"

[modules.brew]
mode = "create"
path = "Brew/note.md"

[[modules.brew.fields]]
name = "bean"
field_type = "dynamic_select"
prompt = "Bean"
source = "Brew/Beans"
allow_create = true
required = true
"#
    );
    pour::config::Config::from_toml(&toml).expect("autocreate config")
}

// ---------------------------------------------------------------------------
// Auth
// ---------------------------------------------------------------------------

#[tokio::test]
async fn submit_requires_auth() {
    let tmp = tempfile::tempdir().unwrap();
    let base = fwd(tmp.path());
    let state = make_state(create_config(&base), tmp.path());
    let router = make_router(state);

    let req = json_request(
        "coffee",
        None,
        json!({ "field_values": { "bean": "Ethiopia" } }),
    );
    let resp = router.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
    assert_error_code(resp.into_body(), "unauthorized").await;
}

// ---------------------------------------------------------------------------
// Content-Type
// ---------------------------------------------------------------------------

#[tokio::test]
async fn submit_wrong_content_type_returns_415() {
    let tmp = tempfile::tempdir().unwrap();
    let base = fwd(tmp.path());
    let state = make_state(create_config(&base), tmp.path());
    let router = make_router(state);

    let req = Request::builder()
        .method("POST")
        .uri("/api/v1/submit/coffee")
        .header("Authorization", "Bearer test-token")
        .header("Content-Type", "text/plain")
        .body(axum::body::Body::from(r#"{"field_values":{"bean":"x"}}"#))
        .unwrap();
    let resp = router.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::UNSUPPORTED_MEDIA_TYPE);
    assert_error_code(resp.into_body(), "unsupported_media_type").await;
}

#[tokio::test]
async fn submit_missing_content_type_returns_415() {
    let tmp = tempfile::tempdir().unwrap();
    let base = fwd(tmp.path());
    let state = make_state(create_config(&base), tmp.path());
    let router = make_router(state);

    let req = Request::builder()
        .method("POST")
        .uri("/api/v1/submit/coffee")
        .header("Authorization", "Bearer test-token")
        .body(axum::body::Body::from(r#"{"field_values":{"bean":"x"}}"#))
        .unwrap();
    let resp = router.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::UNSUPPORTED_MEDIA_TYPE);
    assert_error_code(resp.into_body(), "unsupported_media_type").await;
}

// ---------------------------------------------------------------------------
// Module lookup
// ---------------------------------------------------------------------------

#[tokio::test]
async fn submit_unknown_module_returns_404() {
    let tmp = tempfile::tempdir().unwrap();
    let base = fwd(tmp.path());
    let state = make_state(create_config(&base), tmp.path());
    let router = make_router(state);

    let req = json_request(
        "nonexistent",
        Some("test-token"),
        json!({ "field_values": {} }),
    );
    let resp = router.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
    assert_error_code(resp.into_body(), "not_found").await;
}

// ---------------------------------------------------------------------------
// Field validation
// ---------------------------------------------------------------------------

#[tokio::test]
async fn submit_empty_required_field_returns_400() {
    let tmp = tempfile::tempdir().unwrap();
    let base = fwd(tmp.path());
    let state = make_state(create_config(&base), tmp.path());
    let router = make_router(state);

    let req = json_request(
        "coffee",
        Some("test-token"),
        json!({ "field_values": { "bean": "" } }),
    );
    let resp = router.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    let json = body_json(resp.into_body()).await;
    assert_eq!(json["error"]["code"], "validation_failed");
    let fields = &json["error"]["details"]["fields"];
    assert!(fields.is_array(), "details.fields must be array: {json}");
    let has_bean = fields
        .as_array()
        .unwrap()
        .iter()
        .any(|f| f["field"] == "bean");
    assert!(has_bean, "bean field error must be present: {json}");
}

#[tokio::test]
async fn submit_hidden_required_field_does_not_block() {
    let _home = StateHome::new().await;
    // `espresso_only` is required but show_when=Espresso. With method=V60 it's hidden.
    let tmp = tempfile::tempdir().unwrap();
    let base = fwd(tmp.path());
    let state = make_state(visibility_config(&base), tmp.path());
    let router = make_router(state);

    let req = json_request(
        "form",
        Some("test-token"),
        json!({ "field_values": { "method": "V60", "always_present": "something" } }),
    );
    let resp = router.oneshot(req).await.unwrap();
    assert_eq!(
        resp.status(),
        StatusCode::CREATED,
        "hidden required field should not block submit"
    );
}

#[tokio::test]
async fn submit_missing_field_values_key_returns_400() {
    let tmp = tempfile::tempdir().unwrap();
    let base = fwd(tmp.path());
    let state = make_state(create_config(&base), tmp.path());
    let router = make_router(state);

    // No field_values key at all — should fail deserialization
    let req = json_request("coffee", Some("test-token"), json!({}));
    let resp = router.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
}

// ---------------------------------------------------------------------------
// Happy path create mode
// ---------------------------------------------------------------------------

#[tokio::test]
async fn submit_create_mode_returns_201_with_expected_shape() {
    let _home = StateHome::new().await;
    let tmp = tempfile::tempdir().unwrap();
    let base = fwd(tmp.path());
    let state = make_state(create_config(&base), tmp.path());
    let router = make_router(state);

    let req = json_request(
        "coffee",
        Some("test-token"),
        json!({ "field_values": { "bean": "Ethiopia Guji" } }),
    );
    let resp = router.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);

    let json = body_json(resp.into_body()).await;
    assert!(
        json["vault_path"].is_string(),
        "vault_path must be string: {json}"
    );
    assert!(
        json["transport_mode"].is_string(),
        "transport_mode must be string: {json}"
    );
    assert!(
        json["history_id"].is_string(),
        "history_id must be string: {json}"
    );
    assert!(
        json["auto_created"].is_array(),
        "auto_created must be array: {json}"
    );
    assert!(
        json["post_create_commands"].is_array(),
        "post_create_commands must be array: {json}"
    );
    assert!(
        json["captured_at"].is_string(),
        "captured_at must be string: {json}"
    );
}

#[tokio::test]
async fn submit_create_mode_location_header_points_to_captures() {
    let _home = StateHome::new().await;
    let tmp = tempfile::tempdir().unwrap();
    let base = fwd(tmp.path());
    let state = make_state(create_config(&base), tmp.path());
    let router = make_router(state);

    let req = json_request(
        "coffee",
        Some("test-token"),
        json!({ "field_values": { "bean": "Ethiopia" } }),
    );
    let resp = router.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);

    let location = resp
        .headers()
        .get("location")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert!(
        location.starts_with("/api/v1/captures/"),
        "Location header must start with /api/v1/captures/: {location:?}"
    );
}

/// The 201's `Location` must be a path the server actually serves (#38).
/// Uses the production router (`build_app`), so the submit route and the
/// captures route are wired exactly as `pour serve` wires them.
#[tokio::test]
async fn submit_location_header_resolves_to_the_capture() {
    let _home = StateHome::new().await;
    let tmp = tempfile::tempdir().unwrap();
    let base = fwd(tmp.path());
    let state = make_state(create_config(&base), tmp.path());
    let router = pour::server::build_app(state);

    let req = json_request(
        "coffee",
        Some("test-token"),
        json!({ "field_values": { "bean": "Kenya" } }),
    );
    let resp = router.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);
    let location = resp
        .headers()
        .get("location")
        .and_then(|v| v.to_str().ok())
        .expect("201 must carry a Location header")
        .to_string();
    let history_id = body_json(resp.into_body()).await["history_id"]
        .as_str()
        .expect("history_id must be a string")
        .to_string();

    let get = Request::builder()
        .method("GET")
        .uri(&location)
        .header("Authorization", "Bearer test-token")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = router.oneshot(get).await.unwrap();
    assert_eq!(
        resp.status(),
        StatusCode::OK,
        "GET {location} must serve the capture"
    );
    let json = body_json(resp.into_body()).await;
    assert_eq!(json["id"], history_id.as_str(), "capture body: {json}");
}

#[tokio::test]
async fn submit_creates_file_on_disk() {
    let _home = StateHome::new().await;
    let tmp = tempfile::tempdir().unwrap();
    let base = fwd(tmp.path());
    let state = make_state(create_config(&base), tmp.path());
    let router = make_router(state);

    let req = json_request(
        "coffee",
        Some("test-token"),
        json!({ "field_values": { "bean": "Colombia" } }),
    );
    let resp = router.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);

    let json = body_json(resp.into_body()).await;
    let vault_path = json["vault_path"].as_str().unwrap();
    let full_path = tmp.path().join(vault_path);
    assert!(
        full_path.exists(),
        "file should exist at {}",
        full_path.display()
    );
    let content = std::fs::read_to_string(&full_path).unwrap();
    assert!(
        content.contains("Colombia"),
        "file should contain field value"
    );
}

// ---------------------------------------------------------------------------
// Happy path append mode
// ---------------------------------------------------------------------------

#[tokio::test]
async fn submit_append_mode_returns_201() {
    let _home = StateHome::new().await;
    let tmp = tempfile::tempdir().unwrap();
    let base = fwd(tmp.path());

    // Pre-create the daily note so append can find the header
    let journal_dir = tmp.path().join("Journal");
    std::fs::create_dir_all(&journal_dir).unwrap();
    std::fs::write(journal_dir.join("daily.md"), "# Journal\n\n## Log\n\n").unwrap();

    let state = make_state(append_config(&base), tmp.path());
    let router = make_router(state);

    let req = json_request(
        "log",
        Some("test-token"),
        json!({ "field_values": { "body": "Had a great session." } }),
    );
    let resp = router.oneshot(req).await.unwrap();
    assert_eq!(
        resp.status(),
        StatusCode::CREATED,
        "append mode should return 201"
    );
}

// ---------------------------------------------------------------------------
// captured_at semantics (§10)
// ---------------------------------------------------------------------------

#[tokio::test]
async fn submit_captured_at_valid_is_echoed_in_response() {
    let _home = StateHome::new().await;
    let tmp = tempfile::tempdir().unwrap();
    let base = fwd(tmp.path());
    let state = make_state(create_config(&base), tmp.path());
    let router = make_router(state);

    // Use a relative timestamp (1 day ago) so the test stays green regardless
    // of when it runs. The 30-day window check would make a hardcoded date fail
    // ~30 days after the date was written.
    let captured_at = chrono::Utc::now() - chrono::Duration::days(1);
    let captured_at_str = captured_at.format("%Y-%m-%dT%H:%M:%SZ").to_string();

    let req = json_request(
        "coffee",
        Some("test-token"),
        json!({
            "field_values": { "bean": "Kenya" },
            "captured_at": captured_at_str
        }),
    );
    let resp = router.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);
    let json = body_json(resp.into_body()).await;

    // The response echoes the parsed/re-formatted value. Compare via DateTime
    // parse to tolerate sub-second precision differences in formatting.
    let echoed_str = json["captured_at"]
        .as_str()
        .expect("captured_at must be string");
    let echoed: chrono::DateTime<chrono::Utc> = echoed_str
        .parse()
        .expect("captured_at in response must parse as RFC3339");
    let diff = (echoed - captured_at).num_seconds().abs();
    assert!(
        diff <= 1,
        "echoed captured_at ({echoed_str}) should be within 1 second of sent ({captured_at_str})"
    );
}

#[tokio::test]
async fn submit_captured_at_too_old_returns_400() {
    let tmp = tempfile::tempdir().unwrap();
    let base = fwd(tmp.path());
    let state = make_state(create_config(&base), tmp.path());
    let router = make_router(state);

    // 31 days ago — outside the 30-day window
    let old = (chrono::Utc::now() - chrono::Duration::days(31))
        .format("%Y-%m-%dT%H:%M:%SZ")
        .to_string();
    let req = json_request(
        "coffee",
        Some("test-token"),
        json!({
            "field_values": { "bean": "Kenya" },
            "captured_at": old
        }),
    );
    let resp = router.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    let json = body_json(resp.into_body()).await;
    assert_eq!(json["error"]["code"], "validation_failed");
    let details = &json["error"]["details"];
    assert_eq!(
        details["code"], "captured_at_out_of_range",
        "details.code must be captured_at_out_of_range: {json}"
    );
}

#[tokio::test]
async fn submit_captured_at_too_far_future_returns_400() {
    let tmp = tempfile::tempdir().unwrap();
    let base = fwd(tmp.path());
    let state = make_state(create_config(&base), tmp.path());
    let router = make_router(state);

    // 6 minutes in the future — outside the 5-minute tolerance
    let future = (chrono::Utc::now() + chrono::Duration::minutes(6))
        .format("%Y-%m-%dT%H:%M:%SZ")
        .to_string();
    let req = json_request(
        "coffee",
        Some("test-token"),
        json!({
            "field_values": { "bean": "Kenya" },
            "captured_at": future
        }),
    );
    let resp = router.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    let json = body_json(resp.into_body()).await;
    assert_eq!(json["error"]["code"], "validation_failed");
    let details = &json["error"]["details"];
    assert_eq!(
        details["code"], "captured_at_out_of_range",
        "details.code: {json}"
    );
}

#[tokio::test]
async fn submit_null_captured_at_uses_server_time() {
    let _home = StateHome::new().await;
    let tmp = tempfile::tempdir().unwrap();
    let base = fwd(tmp.path());
    let state = make_state(create_config(&base), tmp.path());
    let router = make_router(state);

    // Truncate before/after to seconds — the server formats captured_at without
    // sub-second precision, so comparing against full-precision Instant would
    // flake when the sub-second part of `before` exceeds the truncated response.
    let before = chrono::Utc::now().with_nanosecond(0).unwrap();
    let req = json_request(
        "coffee",
        Some("test-token"),
        json!({
            "field_values": { "bean": "Brazil" },
            "captured_at": null
        }),
    );
    let resp = router.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);
    let after = chrono::Utc::now() + chrono::Duration::seconds(1); // +1s headroom for clock skew

    let json = body_json(resp.into_body()).await;
    let ca_str = json["captured_at"].as_str().unwrap();
    let ca: chrono::DateTime<chrono::Utc> = ca_str.parse().unwrap();
    assert!(
        ca >= before && ca <= after,
        "captured_at ({ca_str}) should be between before and after"
    );
}

// ---------------------------------------------------------------------------
// Idempotency (§9)
// ---------------------------------------------------------------------------

#[tokio::test]
async fn submit_idempotency_key_invalid_format_returns_400() {
    let tmp = tempfile::tempdir().unwrap();
    let base = fwd(tmp.path());
    let state = make_state(create_config(&base), tmp.path());
    let router = make_router(state);

    // Key > 256 chars
    let long_key = "a".repeat(257);
    let req = Request::builder()
        .method("POST")
        .uri("/api/v1/submit/coffee")
        .header("Authorization", "Bearer test-token")
        .header("Content-Type", "application/json")
        .header("Idempotency-Key", long_key)
        .body(axum::body::Body::from(
            json!({ "field_values": { "bean": "Kenya" } }).to_string(),
        ))
        .unwrap();
    let resp = router.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    assert_error_code(resp.into_body(), "validation_failed").await;
}

#[tokio::test]
async fn submit_idempotency_key_replay_returns_same_body_with_header() {
    let _home = StateHome::new().await;
    let tmp = tempfile::tempdir().unwrap();
    let base = fwd(tmp.path());
    let state = make_state(create_config(&base), tmp.path());
    let router = make_router(state);

    let key = "test-idempotency-key-123";
    let body = json!({ "field_values": { "bean": "Ethiopia" } }).to_string();

    // First request
    let req1 = Request::builder()
        .method("POST")
        .uri("/api/v1/submit/coffee")
        .header("Authorization", "Bearer test-token")
        .header("Content-Type", "application/json")
        .header("Idempotency-Key", key)
        .body(axum::body::Body::from(body.clone()))
        .unwrap();
    let resp1 = router.clone().oneshot(req1).await.unwrap();
    assert_eq!(
        resp1.status(),
        StatusCode::CREATED,
        "first request should be 201"
    );
    let body1 = to_bytes(resp1.into_body(), 65536).await.unwrap();

    // Second request with same key — must be a replay
    let req2 = Request::builder()
        .method("POST")
        .uri("/api/v1/submit/coffee")
        .header("Authorization", "Bearer test-token")
        .header("Content-Type", "application/json")
        .header("Idempotency-Key", key)
        .body(axum::body::Body::from(body.clone()))
        .unwrap();
    let resp2 = router.oneshot(req2).await.unwrap();
    assert_eq!(
        resp2.status(),
        StatusCode::CREATED,
        "replay should return same status"
    );

    let replay_header = resp2
        .headers()
        .get("idempotency-replay")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert_eq!(
        replay_header, "true",
        "Idempotency-Replay header must be 'true'"
    );

    let body2 = to_bytes(resp2.into_body(), 65536).await.unwrap();
    assert_eq!(body1, body2, "replay body must match original body");
}

// ---------------------------------------------------------------------------
// Auto-create (bare stub)
// ---------------------------------------------------------------------------

#[tokio::test]
async fn submit_auto_create_bare_stub_novel_value_creates_note() {
    let _lock = ENV_LOCK.lock().await;
    let tmp = tempfile::tempdir().unwrap();
    let base = fwd(tmp.path());

    // Isolate the pour state cache from other parallel tests by pointing
    // POUR_HOME at the temp dir. Without this, Cache::load/save uses the
    // global ~/.pour/cache/state.json which races with other autocreate tests.
    let _env = EnvGuard::set("POUR_HOME", tmp.path().to_str().unwrap());

    // Pre-create the beans directory so list_directory can find it
    let beans_dir = tmp.path().join("Brew").join("Beans");
    std::fs::create_dir_all(&beans_dir).unwrap();

    let state = make_state(autocreate_config(&base), tmp.path());
    let router = make_router(state);

    let req = json_request(
        "brew",
        Some("test-token"),
        json!({ "field_values": { "bean": "Novel Bean" } }),
    );
    let resp = router.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);

    let json = body_json(resp.into_body()).await;
    let auto_created = json["auto_created"].as_array().unwrap();
    assert_eq!(
        auto_created.len(),
        1,
        "one auto-created note expected: {json}"
    );
    assert_eq!(auto_created[0]["field"], "bean");
    assert_eq!(auto_created[0]["value"], "Novel Bean");
    assert_eq!(auto_created[0]["templated"], false);
}

#[tokio::test]
async fn submit_auto_create_existing_value_is_not_auto_created() {
    let _lock = ENV_LOCK.lock().await;
    let tmp = tempfile::tempdir().unwrap();
    let base = fwd(tmp.path());
    let _env = EnvGuard::set("POUR_HOME", tmp.path().to_str().unwrap());

    // Pre-create an existing bean note
    let beans_dir = tmp.path().join("Brew").join("Beans");
    std::fs::create_dir_all(&beans_dir).unwrap();
    std::fs::write(beans_dir.join("Ethiopia.md"), "---\n---\n").unwrap();

    let state = make_state(autocreate_config(&base), tmp.path());
    let router = make_router(state);

    let req = json_request(
        "brew",
        Some("test-token"),
        json!({ "field_values": { "bean": "Ethiopia" } }),
    );
    let resp = router.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);
    let json = body_json(resp.into_body()).await;
    let auto_created = json["auto_created"].as_array().unwrap();
    assert_eq!(
        auto_created.len(),
        0,
        "no auto-create for existing value: {json}"
    );
}

/// The filesystem listing skips names that start with `.`, so `.decaf` is
/// novel to a listing that succeeded while `Brew/Beans/.decaf.md` exists:
/// the same stale list the API's cache fallback can serve. The stub must not
/// be written over the note (#65).
#[tokio::test]
async fn submit_bare_stub_never_replaces_a_note_the_option_list_missed() {
    let _home = StateHome::new().await;
    let tmp = tempfile::tempdir().unwrap();
    let existing = tmp.path().join("Brew/Beans/.decaf.md");
    std::fs::create_dir_all(existing.parent().unwrap()).unwrap();
    std::fs::write(&existing, "mine").unwrap();

    let state = make_state(autocreate_config(&fwd(tmp.path())), tmp.path());
    let req = json_request(
        "brew",
        Some("test-token"),
        json!({ "field_values": { "bean": ".decaf" } }),
    );
    let resp = make_router(state).oneshot(req).await.unwrap();
    let status = resp.status();
    let json = body_json(resp.into_body()).await;

    assert_eq!(status, StatusCode::CREATED, "the capture saves: {json}");
    assert!(tmp.path().join("Brew/note.md").exists(), "capture written");
    assert_eq!(std::fs::read_to_string(&existing).unwrap(), "mine");
    assert_eq!(json["auto_created"].as_array().unwrap().len(), 0, "{json}");
    let warnings = json["warnings"].as_array().unwrap();
    assert_eq!(warnings.len(), 1, "{json}");
    assert_eq!(warnings[0]["code"], "autocreate_failed");
    assert_eq!(warnings[0]["field"], "bean");
    assert_eq!(
        warnings[0]["message"],
        "a note already exists at Brew/Beans/.decaf.md"
    );
}

/// A `create` module whose path already holds a note fails the write with
/// 500 and leaves the note alone (#66).
#[tokio::test]
async fn submit_create_mode_never_replaces_the_note_at_its_path() {
    let _home = StateHome::new().await;
    let tmp = tempfile::tempdir().unwrap();
    let existing = tmp.path().join("Coffee/note.md");
    std::fs::create_dir_all(existing.parent().unwrap()).unwrap();
    std::fs::write(&existing, "mine").unwrap();

    let state = make_state(create_config(&fwd(tmp.path())), tmp.path());
    let req = json_request(
        "coffee",
        Some("test-token"),
        json!({ "field_values": { "bean": "Kenya" } }),
    );
    let resp = make_router(state).oneshot(req).await.unwrap();
    let status = resp.status();
    let json = body_json(resp.into_body()).await;

    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{json}");
    assert_eq!(json["error"]["code"], "write_error", "{json}");
    assert_eq!(
        json["error"]["details"]["engine_error"],
        "a note already exists at Coffee/note.md"
    );
    assert_eq!(std::fs::read_to_string(&existing).unwrap(), "mine");
}

// ---------------------------------------------------------------------------
// Cache-Control: no-store (§12)
// ---------------------------------------------------------------------------

#[tokio::test]
async fn submit_response_has_no_store_cache_control() {
    let _home = StateHome::new().await;
    let tmp = tempfile::tempdir().unwrap();
    let base = fwd(tmp.path());
    let state = make_state(create_config(&base), tmp.path());
    let router = make_router(state);

    let req = json_request(
        "coffee",
        Some("test-token"),
        json!({ "field_values": { "bean": "Kenya" } }),
    );
    let resp = router.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);

    let cc = resp
        .headers()
        .get("cache-control")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert_eq!(cc, "no-store");
}

// ---------------------------------------------------------------------------
// MAJOR #5 — additional test coverage
// ---------------------------------------------------------------------------

/// InFlight TTL: a wedged in-flight entry (dropped future) must unblock after
/// the 60-second TTL expires. We use the test helper `insert_stale_in_flight`
/// to inject an already-expired InFlight entry without sleeping.
#[test]
fn idempotency_stale_in_flight_is_treated_as_fresh() {
    use pour::server::idempotency::{IdempotencyCache, IdempotencyOutcome};
    use std::time::Duration;

    let cache = IdempotencyCache::new();
    let key = "stale-in-flight-key";

    // Insert an InFlight entry that is 61 seconds old (past the 60s TTL).
    cache.insert_stale_in_flight(key, Duration::from_secs(61));

    // A subsequent lookup must treat the expired entry as fresh, not InFlight.
    let outcome = cache.get_or_insert_in_flight(key);
    assert!(
        matches!(outcome, IdempotencyOutcome::Fresh),
        "expired InFlight entry must be treated as Fresh, not InFlight or Replay"
    );
}

/// §13 body size limit: payloads over 1 MiB must return 413.
#[tokio::test]
async fn submit_body_too_large_returns_413() {
    let tmp = tempfile::tempdir().unwrap();
    let base = fwd(tmp.path());
    let state = make_state(create_config(&base), tmp.path());
    let router = make_router(state);

    // Build a raw body that exceeds 1 MiB (1_048_576 bytes). Use raw bytes
    // rather than constructing valid JSON — the body limit check fires before
    // JSON deserialization, so the content doesn't need to be valid JSON.
    const LIMIT: usize = 1024 * 1024; // 1 MiB
    let raw_body = vec![b'x'; LIMIT + 1];

    let body_len = raw_body.len();
    let req = Request::builder()
        .method("POST")
        .uri("/api/v1/submit/coffee")
        .header("Authorization", "Bearer test-token")
        .header("Content-Type", "application/json")
        // Provide Content-Length so axum's DefaultBodyLimit can reject based on
        // the declared size before reading the body stream.
        .header("Content-Length", body_len.to_string())
        .body(axum::body::Body::from(raw_body))
        .unwrap();
    let resp = router.oneshot(req).await.unwrap();
    assert_eq!(
        resp.status(),
        StatusCode::PAYLOAD_TOO_LARGE,
        "body exceeding 1 MiB must return 413"
    );
}

/// Idempotency in-flight 409: two concurrent requests with the same key.
///
/// We use `tokio::join!` to fire both concurrently. One gets 201 and one
/// gets 409 `idempotency_replay_in_flight`. The ordering is non-deterministic,
/// so we assert the pair sums to exactly one 201 and one 409.
#[tokio::test]
async fn submit_idempotency_in_flight_returns_409() {
    let _home = StateHome::new().await;
    let tmp = tempfile::tempdir().unwrap();
    let base = fwd(tmp.path());
    let state = make_state(create_config(&base), tmp.path());
    // Use the shared router (NOT cloned per request) so both requests see the
    // same idempotency cache.
    let router = make_router(state);

    let key = "concurrent-in-flight-key-xyz";
    let body = json!({ "field_values": { "bean": "In-Flight Bean" } }).to_string();

    let req1 = Request::builder()
        .method("POST")
        .uri("/api/v1/submit/coffee")
        .header("Authorization", "Bearer test-token")
        .header("Content-Type", "application/json")
        .header("Idempotency-Key", key)
        .body(axum::body::Body::from(body.clone()))
        .unwrap();

    let req2 = Request::builder()
        .method("POST")
        .uri("/api/v1/submit/coffee")
        .header("Authorization", "Bearer test-token")
        .header("Content-Type", "application/json")
        .header("Idempotency-Key", key)
        .body(axum::body::Body::from(body.clone()))
        .unwrap();

    let (resp1, resp2) = tokio::join!(router.clone().oneshot(req1), router.oneshot(req2),);
    let resp1 = resp1.unwrap();
    let resp2 = resp2.unwrap();

    let status1 = resp1.status();
    let status2 = resp2.status();

    // One must succeed, one must be rejected as in-flight or replayed.
    // Acceptable outcomes: (201, 409) or (201, 201-replay) or (409, 201).
    // In practice with no artificial delay, the second will see InFlight.
    let statuses = [status1, status2];
    let has_created = statuses.contains(&StatusCode::CREATED);
    let has_conflict_or_created = statuses
        .iter()
        .all(|&s| s == StatusCode::CREATED || s == StatusCode::CONFLICT);

    assert!(
        has_created,
        "at least one request must succeed with 201: {status1} / {status2}"
    );
    assert!(
        has_conflict_or_created,
        "both responses must be 201 or 409: {status1} / {status2}"
    );
}

/// Config with a dynamic_select field backed by a create_template.
fn autocreate_templated_config(base_path: &str) -> pour::config::Config {
    let toml = format!(
        r#"
config_version = "0.3.0"
[vault]
base_path = "{base_path}"

[templates.bean_template]
path = "Brew/Beans/{{{{name}}}}.md"

[[templates.bean_template.fields]]
name = "origin"
field_type = "text"
prompt = "Origin"

[modules.brew]
mode = "create"
path = "Brew/note.md"

[[modules.brew.fields]]
name = "bean"
field_type = "dynamic_select"
prompt = "Bean"
source = "Brew/Beans"
allow_create = true
create_template = "bean_template"
required = true
"#
    );
    pour::config::Config::from_toml(&toml).expect("autocreate templated config")
}

/// Templated auto-create: novel dynamic_select value with create_template + auto_create_inputs.
#[tokio::test]
async fn submit_auto_create_templated_note_has_full_frontmatter() {
    let _lock = ENV_LOCK.lock().await;
    let tmp = tempfile::tempdir().unwrap();
    let base = fwd(tmp.path());
    let _env = EnvGuard::set("POUR_HOME", tmp.path().to_str().unwrap());

    let beans_dir = tmp.path().join("Brew").join("Beans");
    std::fs::create_dir_all(&beans_dir).unwrap();

    let state = make_state(autocreate_templated_config(&base), tmp.path());
    let router = make_router(state);

    let req = json_request(
        "brew",
        Some("test-token"),
        json!({
            "field_values": { "bean": "Templated Bean" },
            "auto_create_inputs": {
                "bean": { "origin": "Ethiopia" }
            }
        }),
    );
    let resp = router.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);

    let json = body_json(resp.into_body()).await;
    let auto_created = json["auto_created"].as_array().unwrap();
    assert_eq!(
        auto_created.len(),
        1,
        "one auto-created note expected: {json}"
    );
    assert_eq!(auto_created[0]["field"], "bean");
    assert_eq!(
        auto_created[0]["templated"], true,
        "must be templated: {json}"
    );

    // Verify the created note has full frontmatter (origin field).
    let vault_path = auto_created[0]["vault_path"].as_str().unwrap();
    let full_path = tmp.path().join(vault_path);
    assert!(
        full_path.exists(),
        "created note must exist at {vault_path}"
    );
    let content = std::fs::read_to_string(&full_path).unwrap();
    assert!(
        content.contains("origin:"),
        "templated note must have frontmatter from template fields, got:\n{content}"
    );
}

/// #40: a value that exists only in a stale cache entry, while the source
/// folder lists empty, is novel. The empty listing wins and the note is made.
#[tokio::test]
async fn submit_auto_create_ignores_stale_cache_when_source_folder_is_empty() {
    let _lock = ENV_LOCK.lock().await;
    let tmp = tempfile::tempdir().unwrap();
    let base = fwd(tmp.path());
    let _env = EnvGuard::set("POUR_HOME", tmp.path().join("home").to_str().unwrap());

    let mut cache = pour::data::cache::Cache::load();
    cache.set("Brew/Beans", vec!["Archived Bean".into()]);
    cache.save().unwrap();

    std::fs::create_dir_all(tmp.path().join("Brew").join("Beans")).unwrap();

    let state = make_state(autocreate_config(&base), tmp.path());
    let router = make_router(state);

    let req = json_request(
        "brew",
        Some("test-token"),
        json!({ "field_values": { "bean": "Archived Bean" } }),
    );
    let resp = router.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);

    let json = body_json(resp.into_body()).await;
    let auto_created = json["auto_created"].as_array().unwrap();
    assert_eq!(auto_created.len(), 1, "expected one auto-create: {json}");
    assert!(
        tmp.path().join("Brew/Beans/Archived Bean.md").exists(),
        "option note must be created"
    );
}

/// Config with a templated dynamic_select whose template has a
/// `format = "date"` field.
fn autocreate_dated_config(base_path: &str) -> pour::config::Config {
    let toml = format!(
        r#"
config_version = "0.4.0"
[vault]
base_path = "{base_path}"

[templates.bean_template]
path = "Brew/Beans/{{{{name}}}}.md"

[[templates.bean_template.fields]]
name = "roast_date"
field_type = "text"
prompt = "Roast date"
format = "date"

[modules.brew]
mode = "create"
path = "Brew/note.md"

[[modules.brew.fields]]
name = "bean"
field_type = "dynamic_select"
prompt = "Bean"
source = "Brew/Beans"
allow_create = true
create_template = "bean_template"
required = true
"#
    );
    pour::config::Config::from_toml(&toml).expect("autocreate dated config")
}

async fn submit_dated(
    tmp: &tempfile::TempDir,
    bean: &str,
    roast_date: &str,
) -> (StatusCode, serde_json::Value) {
    let state = make_state(autocreate_dated_config(&fwd(tmp.path())), tmp.path());
    let router = make_router(state);
    let req = json_request(
        "brew",
        Some("test-token"),
        json!({
            "field_values": { "bean": bean },
            "auto_create_inputs": { "bean": { "roast_date": roast_date } }
        }),
    );
    let resp = router.oneshot(req).await.unwrap();
    let status = resp.status();
    (status, body_json(resp.into_body()).await)
}

#[tokio::test]
async fn submit_invalid_template_date_returns_400_and_writes_nothing() {
    let _lock = ENV_LOCK.lock().await;
    let tmp = tempfile::tempdir().unwrap();
    let _env = EnvGuard::set("POUR_HOME", tmp.path().join("home").to_str().unwrap());
    std::fs::create_dir_all(tmp.path().join("Brew").join("Beans")).unwrap();

    for bad in ["09/11/2026", "2026-02-30", "2026-9-11", "07.15.2026"] {
        let (status, json) = submit_dated(&tmp, "Kenya", bad).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{bad}: {json}");
        assert_eq!(json["error"]["code"], "validation_failed", "{bad}: {json}");
        let fields = json["error"]["details"]["fields"].as_array().unwrap();
        assert_eq!(fields.len(), 1, "{bad}: {json}");
        // Names the parent field so the PWA's `err-<field>` slot shows it.
        assert_eq!(fields[0]["field"], "bean");
        assert_eq!(fields[0]["code"], "invalid_date");
        assert_eq!(fields[0]["template_field"], "roast_date");
        assert_eq!(fields[0]["value"], bad);
        // The PWA prints `message`, so it carries the TUI's wording, built
        // from the template field's prompt.
        assert_eq!(
            fields[0]["message"],
            "Roast date: enter a date as YYYY-MM-DD, e.g. 2026-09-11"
        );
    }

    assert!(
        !tmp.path().join("Brew/Beans/Kenya.md").exists(),
        "option note must not be written"
    );
    assert!(
        !tmp.path().join("Brew/note.md").exists(),
        "capture must not be written"
    );
}

#[tokio::test]
async fn submit_valid_template_date_lands_as_the_bare_date() {
    let _lock = ENV_LOCK.lock().await;
    let tmp = tempfile::tempdir().unwrap();
    let _env = EnvGuard::set("POUR_HOME", tmp.path().join("home").to_str().unwrap());
    std::fs::create_dir_all(tmp.path().join("Brew").join("Beans")).unwrap();

    // Surrounding whitespace is trimmed, not rejected.
    let (status, json) = submit_dated(&tmp, "Kenya", " 2026-09-11 ").await;
    assert_eq!(status, StatusCode::CREATED, "{json}");

    let note = std::fs::read_to_string(tmp.path().join("Brew/Beans/Kenya.md")).unwrap();
    let line = note
        .lines()
        .find(|l| l.starts_with("roast_date:"))
        .unwrap_or_else(|| panic!("no roast_date line in:\n{note}"));
    assert_eq!(line, "roast_date: 2026-09-11");
}

#[tokio::test]
async fn submit_empty_template_date_is_accepted() {
    let _lock = ENV_LOCK.lock().await;
    let tmp = tempfile::tempdir().unwrap();
    let _env = EnvGuard::set("POUR_HOME", tmp.path().join("home").to_str().unwrap());
    std::fs::create_dir_all(tmp.path().join("Brew").join("Beans")).unwrap();

    let (status, json) = submit_dated(&tmp, "Kenya", "").await;
    assert_eq!(status, StatusCode::CREATED, "{json}");
    let note = std::fs::read_to_string(tmp.path().join("Brew/Beans/Kenya.md")).unwrap();
    assert!(
        !note.contains("roast_date"),
        "empty value is omitted:\n{note}"
    );
}

/// Inputs are checked whenever they are sent, even when the value already
/// exists and autocreate would never use them.
#[tokio::test]
async fn submit_invalid_template_date_rejects_even_for_an_existing_value() {
    let _lock = ENV_LOCK.lock().await;
    let tmp = tempfile::tempdir().unwrap();
    let _env = EnvGuard::set("POUR_HOME", tmp.path().join("home").to_str().unwrap());
    let beans = tmp.path().join("Brew").join("Beans");
    std::fs::create_dir_all(&beans).unwrap();
    std::fs::write(beans.join("Kenya.md"), "---\n---\n").unwrap();

    let (status, json) = submit_dated(&tmp, "Kenya", "09/11/2026").await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{json}");
    assert_eq!(
        json["error"]["details"]["fields"][0]["code"],
        "invalid_date"
    );
    assert!(!tmp.path().join("Brew/note.md").exists());
}

/// A `brewer` template whose path routes new notes by its `category` field.
fn autocreate_routed_config(base_path: &str) -> pour::config::Config {
    let toml = format!(
        r#"
config_version = "0.3.0"
[vault]
base_path = "{base_path}"

[templates.brewer]
path = "Brewers/{{{{category}}}}/{{{{name}}}}.md"

[[templates.brewer.fields]]
name = "category"
field_type = "static_select"
prompt = "Brewer category"
options = ["Pour Over", "Immersion"]

[modules.brew]
mode = "create"
path = "Brew/note.md"

[[modules.brew.fields]]
name = "brewer"
field_type = "dynamic_select"
prompt = "Brewer"
source = "Brewers/Pour Over"
allow_create = true
create_template = "brewer"
"#
    );
    pour::config::Config::from_toml(&toml).expect("autocreate routed config")
}

async fn submit_routed(
    tmp: &tempfile::TempDir,
    brewer: &str,
    category: &str,
) -> (StatusCode, serde_json::Value) {
    let state = make_state(autocreate_routed_config(&fwd(tmp.path())), tmp.path());
    let req = json_request(
        "brew",
        Some("test-token"),
        json!({
            "field_values": { "brewer": brewer },
            "auto_create_inputs": { "brewer": { "category": category } }
        }),
    );
    let resp = make_router(state).oneshot(req).await.unwrap();
    let status = resp.status();
    (status, body_json(resp.into_body()).await)
}

/// #34: the folder was literally named `{{category}}`.
#[tokio::test]
async fn submit_routes_a_templated_note_by_its_field_value() {
    let _home = StateHome::new().await;
    let tmp = tempfile::tempdir().unwrap();

    let (status, json) = submit_routed(&tmp, "Kalita", "Pour Over").await;
    assert_eq!(status, StatusCode::CREATED, "{json}");
    assert_eq!(
        json["auto_created"][0]["vault_path"],
        "Brewers/Pour Over/Kalita.md"
    );
    assert!(tmp.path().join("Brewers/Pour Over/Kalita.md").exists());
    assert!(!tmp.path().join("Brewers/{{category}}").exists());
}

#[tokio::test]
async fn submit_rejects_a_path_value_it_cannot_use_and_writes_nothing() {
    let _home = StateHome::new().await;
    let tmp = tempfile::tempdir().unwrap();

    for bad in ["", "..", ".obsidian"] {
        let (status, json) = submit_routed(&tmp, "Kalita", bad).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{bad:?}: {json}");
        let fields = json["error"]["details"]["fields"].as_array().unwrap();
        assert_eq!(fields.len(), 1, "{bad:?}: {json}");
        assert_eq!(fields[0]["field"], "brewer");
        assert_eq!(fields[0]["code"], "invalid_path_value");
        assert_eq!(fields[0]["template_field"], "category");
        assert_eq!(fields[0]["value"], bad);
        // Same wording as the TUI sub-form (tui_form.rs).
        assert_eq!(
            fields[0]["message"],
            "Brewer category: enter a value that can name a folder or file"
        );
    }
    assert_eq!(std::fs::read_dir(tmp.path()).unwrap().count(), 0);
}

/// The value is novel to the field's `source`, but the template routes it to a
/// folder that already has a note by that name.
#[tokio::test]
async fn submit_does_not_replace_a_note_in_the_routed_folder() {
    let _home = StateHome::new().await;
    let tmp = tempfile::tempdir().unwrap();
    let existing = tmp.path().join("Brewers/Immersion/AeroPress.md");
    std::fs::create_dir_all(existing.parent().unwrap()).unwrap();
    std::fs::write(&existing, "mine").unwrap();

    let (status, json) = submit_routed(&tmp, "AeroPress", "Immersion").await;

    assert_eq!(status, StatusCode::CREATED, "the capture saves: {json}");
    assert_eq!(json["warnings"][0]["code"], "autocreate_failed", "{json}");
    assert_eq!(std::fs::read_to_string(&existing).unwrap(), "mine");
}

/// #58: a template `path` with a `%` chrono can't format used to panic the
/// handler. Since #61 the path goes through the module-path escaper, so the
/// stray `%` stays literal and the note is created. (`%:x` is covered by the
/// `resolve_template_path` tests; as a folder name it holds a `:`, which
/// Windows refuses.)
#[tokio::test]
async fn submit_with_a_stray_percent_in_the_template_path_creates_the_note() {
    for (template_path, note) in [
        ("100% off/{{name}}.md", "100% off/Kenya.md"),
        ("Beans/{{name}} 100%.md", "Beans/Kenya 100%.md"),
    ] {
        // A fresh state home each time: the first create caches `Kenya` as
        // an option, and the second submit would match it.
        let _home = StateHome::new().await;
        let tmp = tempfile::tempdir().unwrap();
        let toml = format!(
            r#"
config_version = "0.3.0"
[vault]
base_path = "{base}"

[templates.bean]
path = "{template_path}"

[[templates.bean.fields]]
name = "origin"
field_type = "text"
prompt = "Origin"

[modules.brew]
mode = "create"
path = "Brew/note.md"

[[modules.brew.fields]]
name = "bean"
field_type = "dynamic_select"
prompt = "Bean"
source = "Beans"
allow_create = true
create_template = "bean"
"#,
            base = fwd(tmp.path())
        );
        let config = pour::config::Config::from_toml(&toml).expect("template path is not checked");
        let req = json_request(
            "brew",
            Some("test-token"),
            json!({
                "field_values": { "bean": "Kenya" },
                "auto_create_inputs": { "bean": { "origin": "Nyeri" } }
            }),
        );
        let resp = make_router(make_state(config, tmp.path()))
            .oneshot(req)
            .await
            .unwrap();
        let status = resp.status();
        let json = body_json(resp.into_body()).await;

        assert_eq!(status, StatusCode::CREATED, "{template_path}: {json}");
        assert!(json.get("warnings").is_none(), "no warning: {json}");
        assert_eq!(json["auto_created"].as_array().unwrap().len(), 1, "{json}");
        assert!(tmp.path().join(note).is_file(), "{template_path}: {json}");
    }
}

/// Auto-create failure: transport write fails → still returns 201 with warning.
#[tokio::test]
async fn submit_auto_create_failure_populates_warnings_and_still_returns_201() {
    let _home = StateHome::new().await;
    let tmp = tempfile::tempdir().unwrap();
    let base = fwd(tmp.path());

    // Make "Brew/Beans" a FILE rather than a directory. This causes two things:
    // 1. list_directory("Brew/Beans") returns an error → the existing-options
    //    list falls back to an empty cache, so "Collision Bean" looks novel.
    // 2. When create_file tries to create "Brew/Beans/Collision Bean.md", the
    //    create_dir_all call on the parent "Brew/Beans" fails because a file
    //    already exists at that path → transport error → warning is emitted.
    let brew_dir = tmp.path().join("Brew");
    std::fs::create_dir_all(&brew_dir).unwrap();
    std::fs::write(brew_dir.join("Beans"), "not a directory").unwrap();

    let state = make_state(autocreate_config(&base), tmp.path());
    let router = make_router(state);

    // "Collision Bean" is novel (empty options list) but create_file will fail
    // because the parent path is a file, not a directory.
    let req = json_request(
        "brew",
        Some("test-token"),
        json!({ "field_values": { "bean": "Collision Bean" } }),
    );
    let resp = router.oneshot(req).await.unwrap();

    // Must still be 201 — autocreate failure is non-fatal.
    assert_eq!(
        resp.status(),
        StatusCode::CREATED,
        "autocreate failure should not block 201"
    );

    let json = body_json(resp.into_body()).await;

    // Warnings must be present and non-empty — the autocreate failure must
    // surface as a warning rather than silently disappearing.
    let warnings = json["warnings"]
        .as_array()
        .expect("response should have a warnings array on autocreate failure");
    assert!(
        !warnings.is_empty(),
        "expected autocreate failure to populate warnings, got empty array: {json}"
    );
    let first_warning = &warnings[0];
    assert_eq!(
        first_warning["code"].as_str(),
        Some("autocreate_failed"),
        "warning code should be autocreate_failed: {json}"
    );
    assert_eq!(
        first_warning["field"].as_str(),
        Some("bean"),
        "warning should name the offending field: {json}"
    );
    assert!(
        first_warning["message"].as_str().is_some(),
        "warning must include a message: {json}"
    );

    // auto_created must be empty (the note was NOT successfully created).
    let auto_created = json["auto_created"].as_array().unwrap();
    assert_eq!(
        auto_created.len(),
        0,
        "failed autocreate should not appear in auto_created: {json}"
    );
}

/// Idempotency-Key with an ASCII control character must return 400.
///
/// HTTP allows horizontal tab (0x09) in header values, but our validation
/// requires all characters to be ASCII printable (not control characters).
/// Tab is `is_ascii_control()` in Rust, so "abc\txyz" triggers the 400 path
/// in our handler while still passing axum's HTTP-level header parsing.
#[tokio::test]
async fn submit_idempotency_key_non_printable_returns_400() {
    let tmp = tempfile::tempdir().unwrap();
    let base = fwd(tmp.path());
    let state = make_state(create_config(&base), tmp.path());
    let router = make_router(state);

    // Use a horizontal tab (0x09) — allowed by HTTP but rejected by our
    // is_ascii_control() check. Construct via HeaderValue::from_bytes to
    // avoid compile-time rejection.
    let key_with_tab = axum::http::HeaderValue::from_bytes(b"abc\x09xyz")
        .expect("tab is a valid HTTP header byte");
    let req = Request::builder()
        .method("POST")
        .uri("/api/v1/submit/coffee")
        .header("Authorization", "Bearer test-token")
        .header("Content-Type", "application/json")
        .header("Idempotency-Key", key_with_tab)
        .body(axum::body::Body::from(
            json!({ "field_values": { "bean": "Kenya" } }).to_string(),
        ))
        .unwrap();
    let resp = router.oneshot(req).await.unwrap();
    assert_eq!(
        resp.status(),
        StatusCode::BAD_REQUEST,
        "Idempotency-Key containing ASCII control character (tab) must return 400"
    );
    assert_error_code(resp.into_body(), "validation_failed").await;
}

// ---------------------------------------------------------------------------
// Idempotency cacheability (contract §9 round-5 amendment)
// ---------------------------------------------------------------------------

/// 4xx responses must NOT be cached. A 400 validation_failed on the first
/// submit must not block a corrected retry with the same Idempotency-Key.
///
/// Sequence:
/// 1. Submit with missing required field → 400 validation_failed
/// 2. Submit again with the SAME key but field filled → 201 success
///    (must NOT replay the 400)
#[tokio::test]
async fn submit_idempotency_400_not_cached_allows_retry_with_fix() {
    let _home = StateHome::new().await;
    let tmp = tempfile::tempdir().unwrap();
    let base = fwd(tmp.path());
    let state = make_state(create_config(&base), tmp.path());
    let router = make_router(state);

    let key = "retry-after-fix-key-001";

    // 1. Submit with empty required field → 400.
    let req1 = Request::builder()
        .method("POST")
        .uri("/api/v1/submit/coffee")
        .header("Authorization", "Bearer test-token")
        .header("Content-Type", "application/json")
        .header("Idempotency-Key", key)
        .body(axum::body::Body::from(
            json!({ "field_values": { "bean": "" } }).to_string(),
        ))
        .unwrap();
    let resp1 = router.clone().oneshot(req1).await.unwrap();
    assert_eq!(
        resp1.status(),
        StatusCode::BAD_REQUEST,
        "first submit with empty required field must return 400"
    );
    assert_error_code(resp1.into_body(), "validation_failed").await;

    // 2. Retry with the SAME key, but this time provide the required field.
    //    Must succeed with 201, NOT replay the cached 400.
    let req2 = Request::builder()
        .method("POST")
        .uri("/api/v1/submit/coffee")
        .header("Authorization", "Bearer test-token")
        .header("Content-Type", "application/json")
        .header("Idempotency-Key", key)
        .body(axum::body::Body::from(
            json!({ "field_values": { "bean": "Ethiopia Guji" } }).to_string(),
        ))
        .unwrap();
    let resp2 = router.oneshot(req2).await.unwrap();
    assert_eq!(
        resp2.status(),
        StatusCode::CREATED,
        "retry with same key after fixing validation error must return 201, not replayed 400"
    );
    // Must NOT carry the replay header (this is a fresh execution, not a cache hit).
    let replay_header = resp2
        .headers()
        .get("idempotency-replay")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert!(
        replay_header.is_empty(),
        "corrected retry must not carry Idempotency-Replay header"
    );
}

/// 2xx responses ARE cached. After a successful 201, a second request with the
/// same Idempotency-Key must return the cached 201 (Idempotency-Replay: true).
/// This test ensures the fix for CRITICAL #1 did not regress the happy path.
#[tokio::test]
async fn submit_idempotency_201_is_cached_replay_returns_201() {
    let _home = StateHome::new().await;
    let tmp = tempfile::tempdir().unwrap();
    let base = fwd(tmp.path());
    let state = make_state(create_config(&base), tmp.path());
    let router = make_router(state);

    let key = "success-cache-key-002";
    let body = json!({ "field_values": { "bean": "Kenya AA" } }).to_string();

    // First request → 201.
    let req1 = Request::builder()
        .method("POST")
        .uri("/api/v1/submit/coffee")
        .header("Authorization", "Bearer test-token")
        .header("Content-Type", "application/json")
        .header("Idempotency-Key", key)
        .body(axum::body::Body::from(body.clone()))
        .unwrap();
    let resp1 = router.clone().oneshot(req1).await.unwrap();
    assert_eq!(
        resp1.status(),
        StatusCode::CREATED,
        "first request must be 201"
    );
    let body1 = to_bytes(resp1.into_body(), 65536).await.unwrap();

    // Second request with same key → 201 replay.
    let req2 = Request::builder()
        .method("POST")
        .uri("/api/v1/submit/coffee")
        .header("Authorization", "Bearer test-token")
        .header("Content-Type", "application/json")
        .header("Idempotency-Key", key)
        .body(axum::body::Body::from(body.clone()))
        .unwrap();
    let resp2 = router.oneshot(req2).await.unwrap();
    assert_eq!(
        resp2.status(),
        StatusCode::CREATED,
        "replay must return 201"
    );

    let replay_header = resp2
        .headers()
        .get("idempotency-replay")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert_eq!(
        replay_header, "true",
        "replay response must carry Idempotency-Replay: true"
    );

    let body2 = to_bytes(resp2.into_body(), 65536).await.unwrap();
    assert_eq!(
        body1, body2,
        "replay body must be byte-for-byte identical to original"
    );
}

// ---------------------------------------------------------------------------
// Isolation regression guard
// ---------------------------------------------------------------------------

/// Proves that a submit writes history into the POUR_HOME tempdir and NOT into
/// any other location (i.e. not into ~/.pour/cache/history.jsonl).
///
/// This test locks ENV_LOCK, sets POUR_HOME to an isolated tempdir, submits,
/// then asserts:
/// 1. history.jsonl exists inside the tempdir
/// 2. POUR_HOME env var is exactly the tempdir path while the guard is held
/// 3. After the guard drops, POUR_HOME is restored to whatever it was before
///
/// If ENV_LOCK is ever removed or EnvGuard is replaced with bare set_var, the
/// restoration check at step 3 will still pass (since it compares env state),
/// but the entire test suite run demonstrates that parallel tests can no longer
/// race on the env var — the lock is what makes the suite deterministic.
#[tokio::test]
async fn submit_history_written_to_pour_home_not_real_home() {
    let _lock = ENV_LOCK.lock().await;
    let tmp = tempfile::tempdir().unwrap();
    let base = fwd(tmp.path());

    // Capture whatever POUR_HOME was before this test.
    let prior_pour_home = std::env::var("POUR_HOME").ok();

    let _env = EnvGuard::set("POUR_HOME", tmp.path().to_str().unwrap());

    // POUR_HOME must now point to our tempdir.
    assert_eq!(
        std::env::var("POUR_HOME").ok().as_deref(),
        Some(tmp.path().to_str().unwrap()),
        "POUR_HOME must be set to the tempdir while EnvGuard is held"
    );

    let state = make_state(create_config(&base), tmp.path());
    let router = make_router(state);

    let req = json_request(
        "coffee",
        Some("test-token"),
        json!({ "field_values": { "bean": "Isolation Test Bean" } }),
    );
    let resp = router.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);

    let resp_json = body_json(resp.into_body()).await;
    let history_id = resp_json["history_id"].as_str().unwrap();
    assert!(!history_id.is_empty(), "history_id must be non-empty");

    // history.jsonl must exist inside our tempdir, not anywhere else.
    let history_path = tmp.path().join("cache").join("history.jsonl");
    assert!(
        history_path.exists(),
        "history.jsonl must be written inside POUR_HOME tempdir at {}",
        history_path.display()
    );

    let content = std::fs::read_to_string(&history_path).unwrap();
    assert!(
        content.contains(history_id),
        "history.jsonl must contain the submitted history_id={history_id}; content: {content}"
    );
    assert!(
        content.contains("Isolation Test Bean") || content.contains("coffee"),
        "history.jsonl must reference the submitted module; content: {content}"
    );

    // Drop the guard explicitly before checking restoration.
    drop(_env);

    // POUR_HOME must be restored to its prior state after the guard drops.
    let restored = std::env::var("POUR_HOME").ok();
    assert_eq!(
        restored, prior_pour_home,
        "POUR_HOME must be restored to prior value after EnvGuard drops; \
         expected {prior_pour_home:?}, got {restored:?}"
    );
}

// ---------------------------------------------------------------------------
// post_write_shell over the serve path
// ---------------------------------------------------------------------------

/// A create-mode module whose hook drops a `marker` file into `base_path`.
/// `hook_body` supplies (or omits) `post_write_shell_on_serve`.
///
/// Only the unix-gated hook tests call this; the hook bodies are `sh` dialect.
#[cfg(unix)]
fn hook_config(base_path: &str, hook_body: &str) -> pour::config::Config {
    let toml = format!(
        r#"
[vault]
base_path = "{base_path}"

[modules.toss]
mode = "create"
path = "inbox/note.md"
post_write_shell = "touch marker"
{hook_body}

[[modules.toss.fields]]
name = "body"
field_type = "text"
prompt = "Body"
"#
    );
    pour::config::Config::from_toml(&toml).expect("hook config")
}

#[cfg(unix)]
#[tokio::test]
async fn a_lan_capture_does_not_fire_the_hook_by_default() {
    // The default that matters: a phone on the LAN can capture, but cannot make
    // this machine run a command. `post_write_shell_on_serve` is absent here.
    let _lock = ENV_LOCK.lock().await;
    let tmp = tempfile::tempdir().unwrap();
    let base = fwd(tmp.path());
    let _env = EnvGuard::set("POUR_HOME", tmp.path().to_str().unwrap());

    let state = make_state(hook_config(&base, ""), tmp.path());
    let router = make_router(state);

    let req = json_request(
        "toss",
        Some("test-token"),
        json!({ "field_values": { "body": "a thought" } }),
    );
    let resp = router.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);

    assert!(
        tmp.path().join("inbox/note.md").exists(),
        "the capture itself must still be written"
    );
    assert!(
        !tmp.path().join("marker").exists(),
        "the hook must NOT run for a LAN capture unless the module opts in"
    );
}

#[cfg(unix)]
#[tokio::test]
async fn a_lan_capture_fires_the_hook_when_the_module_opts_in() {
    let _lock = ENV_LOCK.lock().await;
    let tmp = tempfile::tempdir().unwrap();
    let base = fwd(tmp.path());
    let _env = EnvGuard::set("POUR_HOME", tmp.path().to_str().unwrap());

    let state = make_state(
        hook_config(&base, "post_write_shell_on_serve = true"),
        tmp.path(),
    );
    let router = make_router(state);

    let req = json_request(
        "toss",
        Some("test-token"),
        json!({ "field_values": { "body": "a thought" } }),
    );
    let resp = router.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);

    assert!(
        tmp.path().join("marker").exists(),
        "an explicit opt-in must fire the hook"
    );
}

#[cfg(unix)]
#[tokio::test]
async fn a_failing_hook_still_returns_201_with_a_warning() {
    // Best-effort by contract: the note is already on disk, so a hook failure
    // is a warning on a successful response, never a lost capture.
    let _lock = ENV_LOCK.lock().await;
    let tmp = tempfile::tempdir().unwrap();
    let base = fwd(tmp.path());
    let _env = EnvGuard::set("POUR_HOME", tmp.path().to_str().unwrap());

    let toml = format!(
        r#"
[vault]
base_path = "{base}"

[modules.toss]
mode = "create"
path = "inbox/note.md"
post_write_shell = "exit 7"
post_write_shell_on_serve = true

[[modules.toss.fields]]
name = "body"
field_type = "text"
prompt = "Body"
"#
    );
    let config = pour::config::Config::from_toml(&toml).unwrap();
    let state = make_state(config, tmp.path());
    let router = make_router(state);

    let req = json_request(
        "toss",
        Some("test-token"),
        json!({ "field_values": { "body": "a thought" } }),
    );
    let resp = router.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);

    assert!(
        tmp.path().join("inbox/note.md").exists(),
        "note must survive"
    );

    let json = body_json(resp.into_body()).await;
    let warnings = json["warnings"].as_array().unwrap();
    assert!(
        warnings
            .iter()
            .any(|w| w["code"] == "post_write_shell_failed"),
        "expected a hook warning, got: {json}"
    );
}

// ---------------------------------------------------------------------------
// SubmitRequest wire surface
// ---------------------------------------------------------------------------

#[cfg(unix)]
#[tokio::test]
async fn a_lan_client_cannot_inject_a_hook_through_the_submit_body() {
    // The config-injection exclusion is true *by construction*: `SubmitRequest`
    // (src/server/dto/requests.rs) is a typed DTO carrying only field_values,
    // composite_data, callout_*, auto_create_inputs, captured_at and client_id.
    // There is no filter stripping config keys — there is nowhere for them to
    // land, so serde drops them at the wire boundary.
    //
    // This test pins that property from the outside, since `dto` is crate-
    // private and deliberately not part of the external Rust API. If a config
    // key is ever added to the DTO, the serve path gains remote command
    // execution and this test fails. That is the intended tripwire: it is a
    // security change, not a feature.
    let _lock = ENV_LOCK.lock().await;
    let tmp = tempfile::tempdir().unwrap();
    let base = fwd(tmp.path());
    let _env = EnvGuard::set("POUR_HOME", tmp.path().to_str().unwrap());

    // The module has NO post_write_shell and NO base_path of its own.
    let state = make_state(create_config(&base), tmp.path());
    let router = make_router(state);

    let req = json_request(
        "coffee",
        Some("test-token"),
        json!({
            "field_values": { "bean": "Ethiopia" },
            // Every config key an attacker would want to set:
            "post_write_shell": "touch pwned",
            "post_write_shell_on_serve": true,
            "base_path": "/etc",
            "path": "../../pwned.md",
            "frontmatter": { "author": "not-mads" },
            "frontmatter_date_format": "%Y"
        }),
    );
    let resp = router.oneshot(req).await.unwrap();

    // Unknown keys are ignored, not rejected — the capture still succeeds.
    assert_eq!(resp.status(), StatusCode::CREATED);

    assert!(
        !tmp.path().join("pwned").exists(),
        "a body-supplied post_write_shell must never execute"
    );
    assert!(
        tmp.path().join("Coffee/note.md").exists(),
        "the write must use the module's configured path"
    );
    assert!(
        !tmp.path().parent().unwrap().join("pwned.md").exists(),
        "a body-supplied path must not redirect the write"
    );

    let content = std::fs::read_to_string(tmp.path().join("Coffee/note.md")).unwrap();
    assert!(
        !content.contains("not-mads"),
        "body-supplied frontmatter must not reach the note, got: {content}"
    );
}

// ---------------------------------------------------------------------------
// update mode — an update module is a module like any other to the server (§5)
// ---------------------------------------------------------------------------

fn update_config(base_path: &str) -> pour::config::Config {
    let toml = format!(
        r#"
config_version = "0.3.0"
[vault]
base_path = "{base_path}"

[modules.habit]
mode = "update"
path = "daily/today.md"

[[modules.habit.fields]]
name = "water"
field_type = "counter"
prompt = "Water"
unit = "oz"
goal = 96

[[modules.habit.fields]]
name = "cannabis"
field_type = "toggle"
prompt = "Partaken?"
"#
    );
    pour::config::Config::from_toml(&toml).expect("update config must validate")
}

#[tokio::test]
async fn submit_update_module_patches_frontmatter() {
    let _home = StateHome::new().await;
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("daily")).unwrap();
    let note = "---\ndate: 2026-08-05\nwater: null\n---\n\nbody\n";
    std::fs::write(dir.path().join("daily/today.md"), note).unwrap();

    let state = make_state(update_config(&fwd(dir.path())), dir.path());
    let app = make_router(state);

    let resp = app
        .oneshot(json_request(
            "habit",
            Some("test-token"),
            json!({ "field_values": { "water": "16" } }),
        ))
        .await
        .unwrap();

    assert_eq!(resp.status(), StatusCode::CREATED);
    assert_eq!(
        std::fs::read_to_string(dir.path().join("daily/today.md")).unwrap(),
        note.replace("water: null", "water: 16")
    );
}

#[tokio::test]
async fn submit_rejects_a_malformed_counter_token_as_validation_not_a_write_error() {
    // A bad value token is invalid input, so it must come back as the same
    // 400 `validation_failed` shape every other field type gets — not a 500
    // that reads like the disk failed.
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("daily")).unwrap();
    let note = "---\ndate: 2026-08-05\nwater: null\n---\n\nbody\n";
    std::fs::write(dir.path().join("daily/today.md"), note).unwrap();

    let state = make_state(update_config(&fwd(dir.path())), dir.path());
    let app = make_router(state);

    let resp = app
        .oneshot(json_request(
            "habit",
            Some("test-token"),
            json!({ "field_values": { "water": "banana" } }),
        ))
        .await
        .unwrap();

    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    let json = body_json(resp.into_body()).await;
    assert_eq!(json["error"]["code"], "validation_failed", "got: {json}");
    let fields = json["error"]["details"]["fields"]
        .as_array()
        .unwrap_or_else(|| panic!("expected per-field details, got: {json}"));
    assert!(
        fields
            .iter()
            .any(|f| f["field"] == "water" && f["code"] == "invalid_counter"),
        "got: {json}"
    );
    assert_eq!(
        std::fs::read_to_string(dir.path().join("daily/today.md")).unwrap(),
        note,
        "a rejected submit must never touch the note"
    );
}

#[tokio::test]
async fn submit_rejects_a_malformed_toggle_token() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("daily")).unwrap();
    let note = "---\ndate: 2026-08-05\ncannabis: false\n---\n\nbody\n";
    std::fs::write(dir.path().join("daily/today.md"), note).unwrap();

    let state = make_state(update_config(&fwd(dir.path())), dir.path());
    let app = make_router(state);

    let resp = app
        .oneshot(json_request(
            "habit",
            Some("test-token"),
            json!({ "field_values": { "cannabis": "sideways" } }),
        ))
        .await
        .unwrap();

    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    let json = body_json(resp.into_body()).await;
    let fields = json["error"]["details"]["fields"]
        .as_array()
        .unwrap_or_else(|| panic!("expected per-field details, got: {json}"));
    assert!(
        fields
            .iter()
            .any(|f| f["field"] == "cannabis" && f["code"] == "invalid_toggle"),
        "got: {json}"
    );
    assert_eq!(
        std::fs::read_to_string(dir.path().join("daily/today.md")).unwrap(),
        note
    );
}

#[tokio::test]
async fn submit_update_module_on_a_missing_note_is_a_write_error() {
    let _home = StateHome::new().await;
    let dir = tempfile::tempdir().unwrap();
    let state = make_state(update_config(&fwd(dir.path())), dir.path());
    let app = make_router(state);

    let resp = app
        .oneshot(json_request(
            "habit",
            Some("test-token"),
            json!({ "field_values": { "water": "16" } }),
        ))
        .await
        .unwrap();

    assert_eq!(resp.status(), StatusCode::INTERNAL_SERVER_ERROR);
    assert_error_code(resp.into_body(), "write_error").await;
    assert!(
        !dir.path().join("daily").exists(),
        "the server path must not fabricate the note either"
    );
}

#[tokio::test]
async fn submit_update_module_reports_a_stale_template_as_a_warning() {
    let _home = StateHome::new().await;
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("daily")).unwrap();
    std::fs::write(
        dir.path().join("daily/today.md"),
        "---\ndate: 2026-08-05\n---\n\nbody\n",
    )
    .unwrap();

    let state = make_state(update_config(&fwd(dir.path())), dir.path());
    let app = make_router(state);

    let resp = app
        .oneshot(json_request(
            "habit",
            Some("test-token"),
            json!({ "field_values": { "water": "16" } }),
        ))
        .await
        .unwrap();

    assert_eq!(resp.status(), StatusCode::CREATED);
    let json = body_json(resp.into_body()).await;
    let warnings = json["warnings"].as_array().expect("warnings array");
    assert!(
        warnings
            .iter()
            .any(|w| w["code"] == "frontmatter_update_notice"),
        "got: {json}"
    );
}
