//! `POST /api/v1/submit/{module}` for writes no resend can fix (contract §6.4,
//! round 13; #78).
//!
//! A rendered filename that is a Windows device name gets `422 invalid_path`
//! in every mode, on both transports. A `create` whose path holds a folder or
//! a file that isn't UTF-8 gets `409 note_exists`, and what's there is left
//! alone. The API cases run over the stand-in Obsidian
//! (tests/support/obsidian.rs). Every submit reaches POUR_HOME, so each test
//! binds a `StateHome`. Names are invented.

mod common;
#[path = "support/obsidian.rs"]
mod obsidian;

use std::io::Write;
use std::path::Path;
use std::sync::{Arc, Mutex};

use axum::body::to_bytes;
use axum::http::{Request, StatusCode};
use serde_json::{Value, json};
use tower::ServiceExt as _;

use common::StateHome;
use obsidian::Obsidian;
use pour::config::Config;
use pour::data::presets::Presets;
use pour::server::idempotency::IdempotencyCache;
use pour::server::{AppState, auth, handlers, not_found_handler};
use pour::transport::fs::FsWriter;
use pour::transport::{Transport, TransportMode};

const CONFIG: &str = r###"
[vault]
base_path = "{base}"

[modules.brew]
mode = "create"
path = "Brews/{{title}}.md"

[[modules.brew.fields]]
name = "title"
field_type = "text"
prompt = "Title"

[modules.log]
mode = "append"
path = "Log/{{title}}.md"
append_under_header = "## Log"
append_template = "- {{title}}"

[[modules.log.fields]]
name = "title"
field_type = "text"
prompt = "Title"

[modules.habit]
mode = "update"
path = "Daily/com1.md"

[[modules.habit.fields]]
name = "water"
field_type = "counter"
prompt = "Water"

[modules.side]
mode = "create"
path = "Side/{{title}}.md"
base_path = "{side}"

[[modules.side.fields]]
name = "title"
field_type = "text"
prompt = "Title"
"###;

/// Bytes that aren't UTF-8: a lone continuation byte and an invalid lead.
const NOT_UTF8: &[u8] = b"caf\xe9 \xff\n";

struct Vaults {
    main: tempfile::TempDir,
    side: tempfile::TempDir,
}

fn vaults() -> Vaults {
    Vaults {
        main: tempfile::tempdir().unwrap(),
        side: tempfile::tempdir().unwrap(),
    }
}

fn fwd(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn router(vaults: &Vaults, transport: Transport, mode: TransportMode) -> axum::Router {
    use axum::{Router, middleware, routing::post};

    let toml = CONFIG
        .replace("{base}", &fwd(vaults.main.path()))
        .replace("{side}", &fwd(vaults.side.path()));
    let config = Config::from_toml(&toml).expect("fixture config");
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

fn fs_router(vaults: &Vaults) -> axum::Router {
    let transport = Transport::Fs(FsWriter::new(vaults.main.path().to_path_buf()));
    router(vaults, transport, TransportMode::FileSystem)
}

fn api_router(vaults: &Vaults, obsidian: &Obsidian) -> axum::Router {
    let transport = obsidian.transport(vaults.main.path());
    router(vaults, transport, TransportMode::Api)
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

/// Every file and folder under `root`, with each file's bytes, sorted.
fn tree(root: &Path) -> Vec<(String, Option<Vec<u8>>)> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, Option<Vec<u8>>)>) {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            let name = fwd(path.strip_prefix(root).unwrap());
            if path.is_dir() {
                out.push((name, None));
                walk(root, &path, out);
            } else {
                out.push((name, Some(std::fs::read(&path).unwrap())));
            }
        }
    }
    let mut out = Vec::new();
    walk(root, root, &mut out);
    out.sort();
    out
}

/// The requests the stand-in saw that could have written.
fn writes(obsidian: &Obsidian) -> Vec<String> {
    obsidian
        .requests()
        .into_iter()
        .filter(|r| r.method != "GET")
        .map(|r| format!("{} {}", r.method, r.path))
        .collect()
}

/// One device-name submit per mode, with the path each renders.
fn device_name_submits() -> [(&'static str, Value, &'static str, &'static str); 3] {
    [
        (
            "brew",
            json!({ "field_values": { "title": "CON" } }),
            "Brews/CON.md",
            "CON.md",
        ),
        (
            "log",
            json!({ "field_values": { "title": "Nul" } }),
            "Log/Nul.md",
            "Nul.md",
        ),
        (
            "habit",
            json!({ "field_values": { "water": "1" } }),
            "Daily/com1.md",
            "com1.md",
        ),
    ]
}

fn assert_invalid_path(status: StatusCode, json: &Value, vault_path: &str, filename: &str) {
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{json}");
    assert_eq!(json["error"]["code"], "invalid_path", "{json}");
    assert_eq!(
        json["error"]["message"],
        format!(
            "Can't save to {vault_path}: {filename} is a Windows device name, which can't be a filename."
        )
    );
    assert!(json["error"].get("details").is_none(), "{json}");
}

// ── 422 invalid_path ─────────────────────────────────────────────────────────

#[tokio::test]
async fn a_device_name_is_422_invalid_path_in_every_mode_over_the_filesystem() {
    let _home = StateHome::new().await;
    let vaults = vaults();
    let before = tree(vaults.main.path());

    for (module, body, vault_path, filename) in device_name_submits() {
        let (status, json) = post(fs_router(&vaults), module, None, body).await;
        assert_invalid_path(status, &json, vault_path, filename);
        let message = json["error"]["message"].as_str().unwrap();
        assert!(
            !message.contains(&fwd(vaults.main.path())),
            "{module}: no path on disk: {message}"
        );
    }
    assert_eq!(tree(vaults.main.path()), before, "nothing is written");
}

#[tokio::test]
async fn a_device_name_is_422_invalid_path_in_every_mode_over_the_api() {
    let _home = StateHome::new().await;
    let vaults = vaults();
    let obsidian = Obsidian::over(vaults.main.path(), |_| None);
    let before = tree(vaults.main.path());

    for (module, body, vault_path, filename) in device_name_submits() {
        let (status, json) = post(api_router(&vaults, &obsidian), module, None, body).await;
        assert_invalid_path(status, &json, vault_path, filename);
    }
    assert!(writes(&obsidian).is_empty(), "{:?}", obsidian.requests());
    assert_eq!(tree(vaults.main.path()), before, "nothing is written");
}

/// A 422 isn't cached (§9): the same key gets the same answer again.
#[tokio::test]
async fn a_resent_device_name_gets_invalid_path_again() {
    let _home = StateHome::new().await;
    let vaults = vaults();
    let router = fs_router(&vaults);
    let body = json!({ "field_values": { "title": "aux" } });

    for _ in 0..2 {
        let (status, json) = post(router.clone(), "brew", Some("key-1"), body.clone()).await;
        assert_invalid_path(status, &json, "Brews/aux.md", "aux.md");
    }
}

/// A queued capture edited to a safe title resends under its original key
/// (contract §10) and saves.
#[tokio::test]
async fn the_same_key_with_a_safe_title_saves() {
    let _home = StateHome::new().await;
    let vaults = vaults();
    let router = fs_router(&vaults);

    let refused = json!({ "field_values": { "title": "CON" } });
    let (status, _) = post(router.clone(), "brew", Some("key-2"), refused).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    let edited = json!({ "field_values": { "title": "Console" } });
    let (status, json) = post(router, "brew", Some("key-2"), edited).await;
    assert_eq!(status, StatusCode::CREATED, "{json}");
    assert_eq!(json["vault_path"], "Brews/Console.md");
    assert!(vaults.main.path().join("Brews/Console.md").is_file());
}

// ── 409 note_exists for a folder or a file that isn't UTF-8 ──────────────────

#[tokio::test]
async fn a_folder_at_a_create_path_is_409_note_exists_and_not_called_a_note() {
    let _home = StateHome::new().await;
    let vaults = vaults();
    let folder = vaults.main.path().join("Brews/cup.md");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("inside.md"), "kept\n").unwrap();
    let before = tree(vaults.main.path());

    let body = json!({ "field_values": { "title": "cup" } });
    let (status, json) = post(fs_router(&vaults), "brew", None, body).await;

    assert_eq!(status, StatusCode::CONFLICT, "{json}");
    assert_eq!(json["error"]["code"], "note_exists", "{json}");
    assert_eq!(
        json["error"]["message"],
        "A folder already exists at Brews/cup.md."
    );
    assert!(json["error"].get("details").is_none(), "{json}");
    assert_eq!(tree(vaults.main.path()), before, "the folder is unchanged");
}

#[tokio::test]
async fn a_non_utf8_file_at_a_create_path_is_409_note_exists_over_the_filesystem() {
    let _home = StateHome::new().await;
    let vaults = vaults();
    std::fs::create_dir_all(vaults.main.path().join("Brews")).unwrap();
    std::fs::write(vaults.main.path().join("Brews/cup.md"), NOT_UTF8).unwrap();
    let before = tree(vaults.main.path());

    let body = json!({ "field_values": { "title": "cup" } });
    let (status, json) = post(fs_router(&vaults), "brew", None, body).await;

    assert_eq!(status, StatusCode::CONFLICT, "{json}");
    assert_eq!(json["error"]["code"], "note_exists", "{json}");
    assert_eq!(
        json["error"]["message"],
        "A note already exists at Brews/cup.md."
    );
    assert_eq!(tree(vaults.main.path()), before, "the file is unchanged");
}

/// The API read decodes the body lossily, so the GET finds the file and no PUT
/// is sent. Checked here; this cycle changed nothing on the API path.
#[tokio::test]
async fn a_non_utf8_file_at_a_create_path_is_409_note_exists_over_the_api() {
    let _home = StateHome::new().await;
    let vaults = vaults();
    std::fs::create_dir_all(vaults.main.path().join("Brews")).unwrap();
    std::fs::write(vaults.main.path().join("Brews/cup.md"), NOT_UTF8).unwrap();
    let obsidian = Obsidian::over(vaults.main.path(), |_| None);
    let before = tree(vaults.main.path());

    let body = json!({ "field_values": { "title": "cup" } });
    let (status, json) = post(api_router(&vaults, &obsidian), "brew", None, body).await;

    assert_eq!(status, StatusCode::CONFLICT, "{json}");
    assert_eq!(json["error"]["code"], "note_exists", "{json}");
    assert_eq!(
        json["error"]["message"],
        "A note already exists at Brews/cup.md."
    );
    assert!(writes(&obsidian).is_empty(), "{:?}", obsidian.requests());
    assert_eq!(tree(vaults.main.path()), before, "the file is unchanged");
}

/// A module with its own root writes over the filesystem even when the app
/// is on the API (`Transport::for_module`).
#[tokio::test]
async fn a_folder_at_a_create_path_under_a_module_root_is_409_note_exists() {
    let _home = StateHome::new().await;
    let vaults = vaults();
    std::fs::create_dir_all(vaults.side.path().join("Side/cup.md")).unwrap();
    let obsidian = Obsidian::over(vaults.main.path(), |_| None);
    let before = tree(vaults.side.path());

    let body = json!({ "field_values": { "title": "cup" } });
    let (status, json) = post(api_router(&vaults, &obsidian), "side", None, body).await;

    assert_eq!(status, StatusCode::CONFLICT, "{json}");
    assert_eq!(json["error"]["code"], "note_exists", "{json}");
    assert_eq!(
        json["error"]["message"],
        "A folder already exists at Side/cup.md."
    );
    assert!(obsidian.requests().is_empty(), "{:?}", obsidian.requests());
    assert_eq!(tree(vaults.side.path()), before, "the folder is unchanged");
}

// ── Logs (§14) ───────────────────────────────────────────────────────────────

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
async fn the_log_line_has_the_module_and_code_and_no_path_or_value() {
    let _home = StateHome::new().await;
    let logs = Logs::default();
    let writer = logs.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(move || writer.clone())
        .with_ansi(false)
        .with_max_level(tracing::Level::WARN)
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);

    let vaults = vaults();
    std::fs::create_dir_all(vaults.main.path().join("Brews/Kettle.md")).unwrap();
    for (title, code) in [("Prn", "invalid_path"), ("Kettle", "note_exists")] {
        let body = json!({ "field_values": { "title": title } });
        let (_, json) = post(fs_router(&vaults), "brew", None, body).await;
        assert_eq!(json["error"]["code"], code, "{json}");
    }

    let logged = String::from_utf8(logs.0.lock().unwrap().clone()).unwrap();
    let lines: Vec<&str> = logged
        .lines()
        .filter(|l| l.contains("submit failed"))
        .collect();
    assert_eq!(lines.len(), 2, "{logged}");
    for (line, code) in lines.iter().zip(["invalid_path", "note_exists"]) {
        assert!(line.contains("module=brew"), "{line}");
        assert!(line.contains(&format!("code={code}")), "{line}");
        for leak in ["Brews", "Prn", "Kettle", &fwd(vaults.main.path())] {
            assert!(!line.contains(leak), "{leak} in {line}");
        }
    }
}
