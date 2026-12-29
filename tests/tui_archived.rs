//! The TUI and archived options: a typed name that is in the field's archive
//! folder opens the D7 prompt from the dropdown, and is a use once at submit
//! (option-archive spec §3 D7, §6.3, §6.4). The prompt's keys are tested in
//! `tests/tui_shelf.rs`.
//!
//! Over the filesystem, or the stand-in Obsidian where a test needs to see
//! requests or provoke a 500. Names are invented.

mod common;
#[path = "support/obsidian.rs"]
mod obsidian;

use std::collections::BTreeMap;
use std::path::Path;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use pour::app::{App, Screen};
use pour::autocreate::use_once_message;
use pour::config::Config;
use pour::data::cache::Cache;
use pour::data::field_presets::FieldPresets;
use pour::data::history::History;
use pour::data::presets::Presets;
use pour::transport::Transport;
use pour::transport::fs::FsWriter;
use pour::tui::form::shelf::ShelfPrompt;
use pour::tui::form::{FormAction, handle_key};

use common::StateHome;
use obsidian::{Obsidian, Reply};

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

[[modules.brew.fields]]
name = "kettle"
field_type = "dynamic_select"
prompt = "Kettle"
source = "Kettles"
allow_create = true

[templates.bean]
path = "Beans/{{name}}.md"

[[templates.bean.fields]]
name = "price"
field_type = "number"
prompt = "Price"

[templates.bean.archive]
folder = "archive"
restock = ["price"]

[templates.grinder]
path = "Grinders/{{name}}.md"

[[templates.grinder.fields]]
name = "brand"
field_type = "text"
prompt = "Brand"
"#;

const SHELF: &str = "Beans/Night Owl - Porchlight.md";
const ARCHIVED: &str = "Beans/archive/Harbour - El Faro.md";
const LISTED: &str = "Harbour - El Faro";
/// The archived name, typed in another case.
const TYPED: &str = "harbour - el FARO";

type Files = BTreeMap<String, String>;

fn snapshot(root: &Path) -> Files {
    let mut found = Files::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else {
                let relative = path.strip_prefix(root).unwrap().to_string_lossy();
                found.insert(
                    relative.replace('\\', "/"),
                    std::fs::read_to_string(&path).unwrap(),
                );
            }
        }
    }
    found
}

/// A vault with `Brews/` and `files`, and the app's state files outside it.
struct Fixture {
    vault: tempfile::TempDir,
    _state: tempfile::TempDir,
    app: App,
    cache: Cache,
}

impl Fixture {
    fn new(files: &[&str], transport: impl FnOnce(&Path) -> Transport) -> Self {
        let vault = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(vault.path().join("Brews")).unwrap();
        for file in files {
            let path = vault.path().join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "---\ndate: 2026-03-02\n---\n").unwrap();
        }
        let state = tempfile::tempdir().unwrap();
        let mut app = App::new(
            Config::from_toml(CONFIG).expect("fixture config should load"),
            transport(vault.path()),
            History::load_from(state.path().join("history.json")),
            Presets::empty(),
            FieldPresets::empty(),
        );
        app.selected_module = app.module_keys.iter().position(|k| k == "brew").unwrap();
        let cache = Cache::load_from(state.path().join("cache.json"));
        Fixture {
            vault,
            _state: state,
            app,
            cache,
        }
    }

    fn fs(files: &[&str]) -> Self {
        Self::new(files, |root| {
            Transport::Fs(FsWriter::new(root.to_path_buf()))
        })
    }

    /// Open the form as the event loop does.
    async fn open_form(&mut self) {
        self.app.form_state = self.app.init_form("brew");
        self.app.screen = Screen::Form;
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 9).unwrap();
        pour::tui::fetch_dynamic_options(&mut self.app, "brew", &mut self.cache, today).await;
        pour::tui::fetch_current_values(&mut self.app, "brew").await;
        pour::tui::resolve_priors(&mut self.app, "brew").await;
    }

    /// Type `text` into field `index` (0 is the first field) and press Enter.
    fn enter(&mut self, index: usize, text: &str) -> FormAction {
        let form = self.app.form_state.as_mut().unwrap();
        form.active_field = index + 1; // 0 is the preset row
        form.active_config_idx = Some(index);
        let field = ["bean", "grinder", "kettle"][index];
        form.search_buffers
            .insert(field.to_string(), text.to_string());
        handle_key(
            &mut self.app,
            KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE),
        )
    }

    fn value(&self, field: &str) -> Option<&str> {
        let form = self.app.form_state.as_ref().unwrap();
        form.field_values.get(field).map(String::as_str)
    }

    fn status(&self) -> Option<&str> {
        self.app.status_message.as_ref().map(|m| m.text.as_str())
    }

    fn search(&self, field: &str) -> Option<&str> {
        let form = self.app.form_state.as_ref().unwrap();
        form.search_buffers.get(field).map(String::as_str)
    }

    fn sub_form_open(&self) -> bool {
        self.app.form_state.as_ref().unwrap().sub_form.is_some()
    }

    async fn submit_with(&mut self, bean: &str) {
        let form = self.app.form_state.as_mut().unwrap();
        form.field_values
            .insert("bean".to_string(), bean.to_string());
        pour::tui::handle_submit(&mut self.app, &mut self.cache).await;
    }

    fn summary(&self) -> &pour::app::SummaryState {
        self.app
            .summary_state
            .as_ref()
            .expect("the summary is shown")
    }
}

// ── The sub-form path ────────────────────────────────────────────────────────

#[tokio::test]
async fn enter_on_an_archived_name_opens_the_d7_prompt_and_no_sub_form() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&[SHELF, ARCHIVED]);
    f.open_form().await;
    let before = snapshot(f.vault.path());

    // The key press asks the loop to check; it opens nothing on its own.
    let action = f.enter(0, TYPED);
    assert_eq!(
        action,
        FormAction::CheckArchived {
            field_name: "bean".to_string(),
            value: TYPED.to_string(),
            sub_form: true,
        }
    );
    assert!(!f.sub_form_open());

    pour::tui::handle_check_archived(&mut f.app, "bean", TYPED, true).await;
    assert_eq!(
        d7(&f),
        Some((LISTED, true)),
        "the name as the folder lists it"
    );
    assert!(!f.sub_form_open());
    assert_eq!(f.value("bean"), Some(""), "nothing is linked yet");
    assert_eq!(f.search("bean"), Some(TYPED), "the typed text stays");
    assert_eq!(f.status(), None);
    assert_eq!(snapshot(f.vault.path()), before);
}

/// The open D7 prompt's name and whether the restock overlay fits.
fn d7(f: &Fixture) -> Option<(&str, bool)> {
    match f.app.form_state.as_ref()?.shelf_prompt.as_ref()? {
        ShelfPrompt::Archived(p) => Some((p.name.as_str(), p.fits)),
        _ => None,
    }
}

#[tokio::test]
async fn enter_on_a_name_that_is_not_archived_opens_the_sub_form() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&[SHELF, ARCHIVED]);
    f.open_form().await;
    pour::tui::handle_check_archived(&mut f.app, "bean", "Dusk Washed", true).await;
    assert!(f.sub_form_open());
    let sub_form = f
        .app
        .form_state
        .as_ref()
        .unwrap()
        .sub_form
        .as_ref()
        .unwrap();
    assert_eq!(sub_form.note_name, "Dusk Washed");
    assert_eq!(f.status(), None);
}

// ── The small-terminal fallback ──────────────────────────────────────────────

#[tokio::test]
async fn the_small_terminal_fallback_opens_the_d7_prompt_too() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&[SHELF, ARCHIVED]);
    f.open_form().await;
    let before = snapshot(f.vault.path());

    // `sub_form: false` is what Enter sends when the terminal is too small.
    pour::tui::handle_check_archived(&mut f.app, "bean", TYPED, false).await;
    assert_eq!(d7(&f), Some((LISTED, false)));
    assert!(!f.sub_form_open());
    assert_eq!(f.value("bean"), Some(""));
    assert_eq!(f.status(), None);
    assert_eq!(snapshot(f.vault.path()), before);

    // With no match it takes the typed text, as before.
    f.app.form_state.as_mut().unwrap().shelf_prompt = None;
    pour::tui::handle_check_archived(&mut f.app, "bean", "Dusk Washed", false).await;
    assert_eq!(f.value("bean"), Some("Dusk Washed"));
    assert!(!f.sub_form_open());
    assert_eq!(d7(&f), None);
}

// ── Submit ───────────────────────────────────────────────────────────────────

#[tokio::test]
async fn submit_links_an_archived_name_and_the_summary_says_so() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&[SHELF, ARCHIVED]);
    f.open_form().await;
    let before = snapshot(f.vault.path());

    // Straight into the field, as a preset would put it, past the dropdown.
    f.submit_with(TYPED).await;

    let summary = f.summary();
    assert_eq!(summary.file_path.as_deref(), Some("Brews/brew.md"));
    assert!(summary.auto_created_notes.is_empty());
    assert!(
        summary.message.contains(&use_once_message(LISTED)),
        "{}",
        summary.message
    );

    let mut after = snapshot(f.vault.path());
    let capture = after
        .remove("Brews/brew.md")
        .expect("the capture is written");
    assert!(capture.contains(TYPED), "{capture}");
    assert_eq!(after, before, "nothing but the capture is new");
}

// ── A failed read ────────────────────────────────────────────────────────────

fn failing_archive(root: &Path) -> Obsidian {
    Obsidian::over(root, |r| {
        (r.path == "/vault/Beans/archive/").then_some(Reply::Status(500))
    })
}

#[tokio::test]
async fn a_failed_archive_read_at_enter_opens_nothing_and_keeps_the_text() {
    let _home = StateHome::new().await;
    let mut f = Fixture::new(&[SHELF, ARCHIVED], |root| {
        failing_archive(root).transport(root)
    });
    f.open_form().await;
    let before = snapshot(f.vault.path());

    assert!(matches!(
        f.enter(0, TYPED),
        FormAction::CheckArchived { .. }
    ));
    pour::tui::handle_check_archived(&mut f.app, "bean", TYPED, true).await;

    assert!(!f.sub_form_open());
    assert_eq!(
        f.value("bean").unwrap_or_default(),
        "",
        "the field isn't set"
    );
    assert_eq!(f.search("bean"), Some(TYPED), "the typed text stays");
    let status = f.status().expect("the error is shown");
    assert!(
        status.starts_with(&format!(
            "couldn't check whether '{TYPED}' is archived, so no note was created: "
        )),
        "{status}"
    );
    assert!(status.contains("500"), "{status}");
    assert_eq!(snapshot(f.vault.path()), before);
}

#[tokio::test]
async fn a_failed_archive_read_at_submit_saves_the_capture_and_creates_nothing() {
    let _home = StateHome::new().await;
    let mut f = Fixture::new(&[SHELF, ARCHIVED], |root| {
        failing_archive(root).transport(root)
    });
    f.open_form().await;
    let before = snapshot(f.vault.path());

    f.submit_with("Dusk Washed").await;

    let summary = f.summary();
    assert_eq!(summary.file_path.as_deref(), Some("Brews/brew.md"));
    assert!(summary.auto_created_notes.is_empty());
    assert!(
        summary
            .message
            .contains("couldn't check whether 'Dusk Washed' is archived, so no note was created"),
        "{}",
        summary.message
    );
    let mut after = snapshot(f.vault.path());
    after
        .remove("Brews/brew.md")
        .expect("the capture is written");
    assert_eq!(after, before);
}

// ── What doesn't read the archive folder ─────────────────────────────────────

#[tokio::test]
async fn opening_the_form_reads_no_archive_folder() {
    let _home = StateHome::new().await;
    let mut obsidian = None;
    let mut f = Fixture::new(&[SHELF, ARCHIVED], |root| {
        let o = Obsidian::over(root, |_| None);
        let t = o.transport(root);
        obsidian = Some(o);
        t
    });
    f.open_form().await;
    let paths: Vec<String> = obsidian
        .unwrap()
        .requests()
        .into_iter()
        .map(|r| r.path)
        .collect();
    assert!(paths.contains(&"/vault/Beans/".to_string()), "{paths:?}");
    assert!(!paths.iter().any(|p| p.contains("archive")), "{paths:?}");
}

#[tokio::test]
async fn a_field_without_an_archive_table_takes_a_novel_name_at_once() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&["Grinders/archive/Burr One.md"]);
    f.open_form().await;

    // `grinder`'s template has no archive table: straight to the sub-form.
    assert_eq!(f.enter(1, "Burr One"), FormAction::None);
    assert!(f.sub_form_open());

    // `kettle` has no template: the typed text is taken.
    f.app.form_state.as_mut().unwrap().sub_form = None;
    assert_eq!(f.enter(2, "Gooseneck"), FormAction::None);
    assert_eq!(f.value("kettle"), Some("Gooseneck"));
}
