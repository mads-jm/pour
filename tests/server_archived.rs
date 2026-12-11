// Server autocreate and archive-enabled templates (option-archive spec §6.4,
// §9): a new note gets its log, and a name in the archive folder is linked as
// a use once with an `option_archived` warning.
//
// Each test runs over the filesystem, over the stand-in Obsidian
// (tests/support/obsidian.rs), or both. Every submit reaches POUR_HOME (cache,
// history), so each test binds a `StateHome`. Names and dates are invented.

mod common;
#[path = "support/obsidian.rs"]
mod obsidian;

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use axum::body::to_bytes;
use axum::http::{Request, StatusCode};
use serde_json::{Value, json};
use tower::ServiceExt as _;

use common::StateHome;
use obsidian::{Obsidian, Reply};
use pour::app::App;
use pour::config::Config;
use pour::data::cache::Cache;
use pour::data::field_presets::FieldPresets;
use pour::data::history::History;
use pour::data::presets::Presets;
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
post_create_command = "templater:run"

[[modules.brew.fields]]
name = "grinder"
field_type = "dynamic_select"
prompt = "Grinder"
source = "Grinders"
allow_create = true
create_template = "grinder"

[[modules.brew.fields]]
name = "kettle"
field_type = "dynamic_select"
prompt = "Kettle"
source = "Kettles"
allow_create = true

[templates.bean]
path = "Beans/{{name}}.md"

[[templates.bean.fields]]
name = "roaster"
field_type = "text"
prompt = "Roaster"

[[templates.bean.fields]]
name = "roast_date"
field_type = "text"
prompt = "Roast date"
format = "date"

[[templates.bean.fields]]
name = "price"
field_type = "number"
prompt = "Price"
default = "18"

[templates.bean.archive]
folder = "archive"
restock = ["roast_date", "price"]

[templates.grinder]
path = "Grinders/{{name}}.md"

[[templates.grinder.fields]]
name = "brand"
field_type = "text"
prompt = "Brand"
"#;

const SHELF: &str = "Beans/Night Owl - Porchlight.md";
const ARCHIVED: &str = "Beans/archive/Harbour - El Faro.md";
const CAPTURE: &str = "Brews/brew.md";
const NOTE: &str = "---\ndate: 2026-03-02\nname: Harbour - El Faro\n---\n";

fn config() -> Config {
    Config::from_toml(CONFIG).expect("fixture config should load")
}

#[derive(Clone, Copy, Debug)]
enum Backend {
    Fs,
    Api,
}

/// Every file under `root`, by `/` path, with its text.
type Files = BTreeMap<String, String>;

fn snapshot(root: &Path) -> Files {
    let mut found = Files::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
                continue;
            }
            let relative = path.strip_prefix(root).unwrap().to_string_lossy();
            found.insert(
                relative.replace('\\', "/"),
                std::fs::read_to_string(&path).unwrap(),
            );
        }
    }
    found
}

/// A vault with the `Brews/` folder the capture goes in and `files`.
fn vault(files: &[&str]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("Brews")).unwrap();
    for file in files {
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
        config: Arc::new(config()),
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

/// What one submit did.
struct Submitted {
    status: StatusCode,
    body: Value,
    before: Files,
    after: Files,
    /// `METHOD path` of each request the stand-in saw, in order. Empty over
    /// the filesystem.
    requests: Vec<String>,
    /// The body of each PUT the stand-in saw, by path.
    puts: Vec<(String, String)>,
}

impl Submitted {
    /// The vault afterwards, without the capture.
    fn after_without_capture(&self) -> Files {
        let mut after = self.after.clone();
        after.remove(CAPTURE);
        after
    }
}

/// Today's date. Tests read it before and after their writes, so a run that
/// straddles midnight still passes.
fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

/// `text` with either reading of today replaced by `{today}`.
fn undated(text: &str, days: &[String; 2]) -> String {
    days.iter().fold(text.to_string(), |text, day| {
        text.replace(day.as_str(), "{today}")
    })
}

/// POST `body` to `/api/v1/submit/brew` on a vault of `files`. Over the API,
/// `first` can answer a request before the vault does.
async fn submit(
    backend: Backend,
    files: &[&str],
    body: Value,
    first: impl Fn(&obsidian::Request) -> Option<Reply> + Send + 'static,
) -> Submitted {
    let root = vault(files);
    let before = snapshot(root.path());
    let obsidian = match backend {
        Backend::Fs => None,
        Backend::Api => Some(Obsidian::over(root.path(), first)),
    };
    let (transport, mode) = match &obsidian {
        None => (
            Transport::Fs(FsWriter::new(root.path().to_path_buf())),
            TransportMode::FileSystem,
        ),
        Some(o) => (o.transport(root.path()), TransportMode::Api),
    };
    let request = Request::builder()
        .method("POST")
        .uri("/api/v1/submit/brew")
        .header("Content-Type", "application/json")
        .header("Authorization", "Bearer test-token")
        .body(axum::body::Body::from(body.to_string()))
        .unwrap();
    let response = router(transport, mode).oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 128 * 1024).await.unwrap();
    let seen = obsidian.map(|o| o.requests()).unwrap_or_default();
    Submitted {
        status,
        body: serde_json::from_slice(&bytes).unwrap(),
        before,
        after: snapshot(root.path()),
        requests: seen
            .iter()
            .map(|r| format!("{} {}", r.method, obsidian::percent_decode(&r.path)))
            .collect(),
        puts: seen
            .iter()
            .filter(|r| r.method == "PUT")
            .map(|r| {
                (
                    obsidian::percent_decode(&r.path),
                    String::from_utf8(r.body.clone()).unwrap(),
                )
            })
            .collect(),
    }
}

fn none(_: &obsidian::Request) -> Option<Reply> {
    None
}

/// The submit bodies to try: without `auto_create_inputs`, and with them.
fn with_and_without_inputs(value: &str) -> [Value; 2] {
    [
        json!({ "field_values": { "bean": value } }),
        json!({
            "field_values": { "bean": value },
            "auto_create_inputs": { "bean": { "roaster": "Harbour", "roast_date": "2026-11-20" } }
        }),
    ]
}

// ── Archived match ───────────────────────────────────────────────────────────

#[tokio::test]
async fn an_archived_name_is_linked_and_nothing_is_created() {
    let _home = StateHome::new().await;
    for backend in [Backend::Fs, Backend::Api] {
        // Differs from the archived note's name in case and spacing.
        for body in with_and_without_inputs("  harbour - EL FARO") {
            let run = submit(backend, &[SHELF, ARCHIVED], body.clone(), none).await;
            let at = format!("{backend:?}, {body}");
            assert_eq!(run.status, StatusCode::CREATED, "{at}: {}", run.body);
            assert_eq!(run.body["auto_created"], json!([]), "{at}");
            assert_eq!(run.body["post_create_commands"], json!([]), "{at}");

            let warnings = run.body["warnings"].as_array().expect("warnings");
            assert_eq!(warnings.len(), 1, "{at}: {warnings:?}");
            assert_eq!(warnings[0]["code"], "option_archived", "{at}");
            assert_eq!(warnings[0]["field"], "bean", "{at}");
            let message = warnings[0]["message"].as_str().unwrap().to_lowercase();
            for leak in ["harbour", "el faro", "beans", "archive/", ".md", "/"] {
                assert!(!message.contains(leak), "{at}: message holds {leak:?}");
            }

            // Only the capture is new, and it holds the value as submitted.
            assert_eq!(run.after_without_capture(), run.before, "{at}");
            assert!(run.after[CAPTURE].contains("harbour - EL FARO"), "{at}");
            assert!(
                !run.requests.iter().any(|r| r.contains("/commands/")),
                "{at}: no post_create_command fires: {:?}",
                run.requests
            );
        }
    }
}

#[tokio::test]
async fn inputs_sent_with_an_archived_name_are_still_validated() {
    let _home = StateHome::new().await;
    for backend in [Backend::Fs, Backend::Api] {
        let body = json!({
            "field_values": { "bean": "Harbour - El Faro" },
            "auto_create_inputs": { "bean": { "roast_date": "09/11/2026" } }
        });
        let run = submit(backend, &[SHELF, ARCHIVED], body, none).await;
        assert_eq!(run.status, StatusCode::BAD_REQUEST, "{backend:?}");
        assert_eq!(
            run.body["error"]["details"]["fields"][0]["code"], "invalid_date",
            "{backend:?}: {}",
            run.body
        );
        assert_eq!(run.after, run.before, "{backend:?}");
    }
}

#[tokio::test]
async fn a_500_on_the_archive_listing_saves_the_capture_and_creates_nothing() {
    let _home = StateHome::new().await;
    for body in with_and_without_inputs("Harbour - El Faro") {
        let run = submit(Backend::Api, &[SHELF, ARCHIVED], body.clone(), |r| {
            (r.path == "/vault/Beans/archive/").then_some(Reply::Status(500))
        })
        .await;
        assert_failed_read_saved(&run, &body.to_string());
    }
}

#[cfg(unix)]
#[tokio::test]
async fn an_unreadable_archive_folder_saves_the_capture_and_creates_nothing() {
    use std::os::unix::fs::PermissionsExt;

    let _home = StateHome::new().await;
    for body in with_and_without_inputs("Harbour - El Faro") {
        let root = vault(&[SHELF, ARCHIVED]);
        let archive = root.path().join("Beans/archive");
        std::fs::set_permissions(&archive, std::fs::Permissions::from_mode(0o000)).unwrap();
        if std::fs::read_dir(&archive).is_ok() {
            std::fs::set_permissions(&archive, std::fs::Permissions::from_mode(0o755)).unwrap();
            eprintln!("skipped: an 0000 folder is still readable here");
            return;
        }
        let before = snapshot_skipping(root.path(), &archive);
        let request = Request::builder()
            .method("POST")
            .uri("/api/v1/submit/brew")
            .header("Content-Type", "application/json")
            .header("Authorization", "Bearer test-token")
            .body(axum::body::Body::from(body.to_string()))
            .unwrap();
        let transport = Transport::Fs(FsWriter::new(root.path().to_path_buf()));
        let response = router(transport, TransportMode::FileSystem)
            .oneshot(request)
            .await
            .unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 128 * 1024).await.unwrap();
        let after = snapshot_skipping(root.path(), &archive);
        std::fs::set_permissions(&archive, std::fs::Permissions::from_mode(0o755)).unwrap();

        let run = Submitted {
            status,
            body: serde_json::from_slice(&bytes).unwrap(),
            before,
            after,
            requests: Vec::new(),
            puts: Vec::new(),
        };
        assert_failed_read_saved(&run, &body.to_string());
    }
}

/// [`snapshot`] without descending into `skip`, which the test can't read.
#[cfg(unix)]
fn snapshot_skipping(root: &Path, skip: &Path) -> Files {
    let mut found = Files::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path == skip {
                continue;
            }
            if path.is_dir() {
                pending.push(path);
            } else {
                let relative = path.strip_prefix(root).unwrap().to_string_lossy();
                found.insert(
                    relative.into_owned(),
                    std::fs::read_to_string(&path).unwrap(),
                );
            }
        }
    }
    found
}

/// A 201 with one `autocreate_failed` warning for `bean`, the capture
/// written with the value, and nothing else in the vault changed.
fn assert_failed_read_saved(run: &Submitted, at: &str) {
    assert_eq!(run.status, StatusCode::CREATED, "{at}: {}", run.body);
    assert_eq!(run.body["auto_created"], json!([]), "{at}");
    let warnings = run.body["warnings"].as_array().expect("warnings");
    assert_eq!(warnings.len(), 1, "{at}: {warnings:?}");
    assert_eq!(warnings[0]["code"], "autocreate_failed", "{at}");
    assert_eq!(warnings[0]["field"], "bean", "{at}");
    let message = warnings[0]["message"].as_str().unwrap();
    assert!(
        !message.contains("Harbour") && !message.contains('/'),
        "{message}"
    );
    assert_eq!(run.after_without_capture(), run.before, "{at}");
    assert!(run.after[CAPTURE].contains("Harbour - El Faro"), "{at}");
}

#[tokio::test]
async fn a_field_without_an_archive_table_sends_no_archive_request() {
    let _home = StateHome::new().await;
    // `grinder`'s template has no archive table; `kettle` has no template.
    let body = json!({
        "field_values": { "grinder": "Burr One", "kettle": "Gooseneck" },
        "auto_create_inputs": { "grinder": { "brand": "Mill Co" } }
    });
    // Both names are in an `archive/` child, which neither field reads.
    let files = [
        "Grinders/archive/Burr One.md",
        "Kettles/archive/Gooseneck.md",
    ];
    let start = today();
    let run = submit(Backend::Api, &files, body, none).await;
    let days = [start, today()];
    assert_eq!(run.status, StatusCode::CREATED, "{}", run.body);
    assert_eq!(run.body["auto_created"].as_array().unwrap().len(), 2);
    assert!(
        !run.requests.iter().any(|r| r.contains("archive/")),
        "{:?}",
        run.requests
    );
    // A template without an archive table writes what it always wrote.
    assert_eq!(
        undated(&run.after["Grinders/Burr One.md"], &days),
        "---\ndate: {today}\nname: Burr One\nbrand: Mill Co\n---\n"
    );
}

// ── The seed ─────────────────────────────────────────────────────────────────

#[tokio::test]
async fn a_new_note_has_its_log_in_the_first_write_before_the_command_fires() {
    let _home = StateHome::new().await;
    let body = json!({
        "field_values": { "bean": "Dusk Washed" },
        "auto_create_inputs": { "bean": { "roaster": "Harbour", "roast_date": "2026-11-20" } }
    });
    let start = today();
    let run = submit(Backend::Api, &[SHELF, ARCHIVED], body, none).await;
    let days = [start, today()];
    assert_eq!(run.status, StatusCode::CREATED, "{}", run.body);
    assert_eq!(run.body["warnings"], Value::Null, "{}", run.body);

    let (_, first) = run
        .puts
        .iter()
        .find(|(path, _)| path == "/vault/Beans/Dusk Washed.md")
        .expect("the note was PUT");
    // `price` comes from its default, in the key, bare, and in the cell.
    assert_eq!(
        undated(first, &days),
        "---\ndate: {today}\nname: Dusk Washed\nroaster: Harbour\nroast_date: 2026-11-20\nprice: 18\nstatus: shelf\nstocked: 1\nlast_added: {today}\n---\n\n## Log\n\n| added | roast_date | price | removed |\n| --- | --- | --- | --- |\n| {today} | 2026-11-20 | 18 |  |\n"
    );
    assert_eq!(&run.after["Beans/Dusk Washed.md"], first);

    let put = run
        .requests
        .iter()
        .position(|r| r == "PUT /vault/Beans/Dusk Washed.md")
        .unwrap();
    let command = run
        .requests
        .iter()
        .position(|r| r.starts_with("POST /commands/templater:run"))
        .expect("the command was sent");
    assert!(put < command, "{:?}", run.requests);
}

#[tokio::test]
async fn the_tui_and_the_server_write_the_same_note() {
    let _home = StateHome::new().await;
    let inputs = [("roaster", "Harbour | Co"), ("roast_date", " 2026-11-20 ")];
    let body = json!({
        "field_values": { "bean": "Dusk Washed" },
        "auto_create_inputs": { "bean": inputs.iter().cloned().collect::<BTreeMap<_, _>>() }
    });
    let start = today();
    let run = submit(Backend::Fs, &[SHELF], body, none).await;
    assert_eq!(run.status, StatusCode::CREATED, "{}", run.body);
    let server_note = &run.after["Beans/Dusk Washed.md"];

    // The TUI sub-form's create, on a copy of the same vault.
    let root = vault(&[SHELF]);
    let mut app = App::new(
        config(),
        Transport::Fs(FsWriter::new(root.path().to_path_buf())),
        History::load_from(root.path().join("history.json")),
        Presets::empty(),
        FieldPresets::empty(),
    );
    app.selected_module = app.module_keys.iter().position(|k| k == "brew").unwrap();
    app.form_state = app.init_form("brew");
    let mut cache = Cache::load_from(root.path().join("cache.json"));
    let values = inputs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    pour::tui::handle_create_from_template(
        &mut app,
        &mut cache,
        "bean",
        "bean",
        "Dusk Washed",
        &values,
    )
    .await;
    let tui_note = std::fs::read_to_string(root.path().join("Beans/Dusk Washed.md")).unwrap();
    let days = [start, today()];

    assert_eq!(undated(&tui_note, &days), undated(server_note, &days));
    assert!(
        tui_note.ends_with(" | 2026-11-20 | 18 |  |\n"),
        "{tui_note}"
    );
}

// ── Options endpoint ─────────────────────────────────────────────────────────

#[tokio::test]
async fn the_options_endpoint_lists_on_shelf_names_only() {
    let _home = StateHome::new().await;
    let root = vault(&[SHELF, ARCHIVED]);
    let transport = Transport::Fs(FsWriter::new(root.path().to_path_buf()));
    let request = Request::builder()
        .uri("/api/v1/options/brew/bean")
        .header("Authorization", "Bearer test-token")
        .body(axum::body::Body::empty())
        .unwrap();
    let response = router(transport, TransportMode::FileSystem)
        .oneshot(request)
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
    let body: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(body["options"], json!(["Night Owl - Porchlight"]), "{body}");
}
