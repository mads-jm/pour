//! Archive and restock from the TUI dropdown (option-archive spec §6, §8.1,
//! D7): `Ctrl+D` and its date prompt, the D7 prompt for a typed archived
//! name, and the restock overlay.
//!
//! Key presses go through `handle_key`, and the event loop's half through
//! `handle_shelf_action`, over the filesystem or the stand-in Obsidian. Names,
//! dates and notes are invented.

mod common;
#[path = "support/obsidian.rs"]
mod obsidian;

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use chrono::{Days, Local};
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
use pour::tui::form::shelf::{ADDED_ROW, ShelfAction, ShelfPrompt};
use pour::tui::form::{FormAction, handle_key};

use common::StateHome;
use obsidian::{Obsidian, Reply, Request};

const CONFIG: &str = r###"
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
name = "roast_date"
field_type = "text"
prompt = "Roast date"
format = "date"

[[templates.bean.fields]]
name = "price"
field_type = "number"
prompt = "Price"

[[templates.bean.fields]]
name = "shop"
field_type = "static_select"
prompt = "Bought from"
options = ["market", "web"]
allow_create = true

[templates.bean.archive]
folder = "archive"
restock = ["roast_date", "price", "shop"]
heading = "## Bags"
labels = { removed = "finished" }

[templates.grinder]
path = "Grinders/{{name}}.md"

[[templates.grinder.fields]]
name = "brand"
field_type = "text"
prompt = "Brand"
"###;

const AMBER: &str = "Amber Hill";
const BLUE: &str = "Blue Door";
const CEDAR: &str = "Cedar Row";
const HARBOUR: &str = "Harbour - El Faro";
/// The archived name, typed in another case.
const TYPED: &str = "harbour - el FARO";
const HARBOUR_ARCHIVED: &str = "Beans/archive/Harbour - El Faro.md";

/// An on-shelf bean with one open row added on 2026-03-02.
fn on_shelf() -> String {
    "---\n\
date: 2026-03-02\n\
roast_date: 2026-02-20\n\
price: \"18\"\n\
shop: market\n\
status: shelf\n\
stocked: 1\n\
last_added: 2026-03-02\n\
---\n\
\n\
## Bags\n\
\n\
| added | roast_date | price | shop | finished |\n\
| --- | --- | --- | --- | --- |\n\
| 2026-03-02 | 2026-02-20 | 18 | market |  |\n"
        .to_string()
}

/// [`on_shelf`] archived on 2026-04-01.
fn archived() -> String {
    on_shelf()
        .replace("status: shelf\n", "status: archived\n")
        .replace(
            "last_added: 2026-03-02\n",
            "last_added: 2026-03-02\nlast_removed: 2026-04-01\n",
        )
        .replace("| market |  |\n", "| market | 2026-04-01 |\n")
}

fn shelf_path(name: &str) -> String {
    format!("Beans/{name}.md")
}

/// Three beans on the shelf and one archived.
fn shelf_and_archive() -> Vec<(String, String)> {
    let mut files: Vec<(String, String)> = [AMBER, BLUE, CEDAR]
        .iter()
        .map(|n| (shelf_path(n), on_shelf()))
        .collect();
    files.push((HARBOUR_ARCHIVED.to_string(), archived()));
    files
}

fn today() -> String {
    Local::now().format("%Y-%m-%d").to_string()
}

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

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

fn ctrl_d() -> KeyEvent {
    KeyEvent::new(KeyCode::Char('d'), KeyModifiers::CONTROL)
}

/// A vault of `files` with `Brews/`, and the app's state files outside it.
struct Fixture {
    vault: tempfile::TempDir,
    _state: tempfile::TempDir,
    app: App,
    cache: Cache,
    obsidian: Option<Obsidian>,
}

impl Fixture {
    fn new(files: &[(String, String)], obsidian: Option<fn(&Path) -> Obsidian>) -> Self {
        let vault = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(vault.path().join("Brews")).unwrap();
        for (file, content) in files {
            let path = vault.path().join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, content).unwrap();
        }
        let obsidian = obsidian.map(|start| start(vault.path()));
        let transport = match &obsidian {
            Some(o) => o.transport(vault.path()),
            None => Transport::Fs(FsWriter::new(vault.path().to_path_buf())),
        };
        let state = tempfile::tempdir().unwrap();
        let mut app = App::new(
            Config::from_toml(CONFIG).expect("fixture config should load"),
            transport,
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
            obsidian,
        }
    }

    fn fs(files: &[(String, String)]) -> Self {
        Self::new(files, None)
    }

    fn api(files: &[(String, String)]) -> Self {
        Self::new(files, Some(|root| Obsidian::over(root, |_| None)))
    }

    /// Open the form as the event loop does.
    async fn open_form(&mut self) {
        self.app.form_state = self.app.init_form("brew");
        self.app.screen = Screen::Form;
        pour::tui::fetch_dynamic_options(&mut self.app, "brew", &mut self.cache).await;
    }

    fn form(&self) -> &pour::app::FormState {
        self.app.form_state.as_ref().unwrap()
    }

    fn form_mut(&mut self) -> &mut pour::app::FormState {
        self.app.form_state.as_mut().unwrap()
    }

    /// Focus field `index` (0 is `bean`) with its dropdown open on `value`.
    fn dropdown(&mut self, index: usize, value: &str) {
        let field = ["bean", "grinder", "kettle"][index];
        let form = self.form_mut();
        form.active_field = index + 1; // 0 is the preset row
        form.active_config_idx = Some(index);
        form.dropdown_open = true;
        form.field_values
            .insert(field.to_string(), value.to_string());
    }

    fn press(&mut self, key: KeyEvent) -> FormAction {
        handle_key(&mut self.app, key)
    }

    fn type_text(&mut self, text: &str) {
        for c in text.chars() {
            assert_eq!(self.press(key(KeyCode::Char(c))), FormAction::None);
        }
    }

    async fn run(&mut self, action: FormAction) {
        let FormAction::Shelf(action) = action else {
            panic!("expected a shelf action, got {action:?}");
        };
        pour::tui::handle_shelf_action(&mut self.app, &mut self.cache, action).await;
    }

    fn value(&self, field: &str) -> &str {
        self.form()
            .field_values
            .get(field)
            .map_or("", String::as_str)
    }

    fn options(&self, field: &str) -> Vec<String> {
        self.form()
            .field_options
            .get(field)
            .cloned()
            .unwrap_or_default()
    }

    fn search(&self, field: &str) -> Option<&str> {
        self.form().search_buffers.get(field).map(String::as_str)
    }

    fn status(&self) -> Option<&str> {
        self.app.status_message.as_ref().map(|m| m.text.as_str())
    }

    fn prompt(&self) -> Option<&ShelfPrompt> {
        self.form().shelf_prompt.as_ref()
    }

    fn date_prompt(&self) -> &pour::tui::form::shelf::DatePrompt {
        match self.prompt() {
            Some(ShelfPrompt::ArchiveDate(p)) => p,
            other => panic!("expected the date prompt, got {other:?}"),
        }
    }

    fn overlay(&self) -> &pour::tui::form::shelf::RestockOverlay {
        match self.prompt() {
            Some(ShelfPrompt::Restock(o)) => o,
            other => panic!("expected the restock overlay, got {other:?}"),
        }
    }

    /// Replace the date prompt's text with `date`.
    fn retype_date(&mut self, date: &str) {
        for _ in 0..20 {
            self.press(key(KeyCode::Backspace));
        }
        self.type_text(date);
    }

    fn cached(&self, source: &str) -> Vec<String> {
        self.cache.get(source).unwrap_or_default()
    }

    fn snapshot(&self) -> Files {
        snapshot(self.vault.path())
    }

    fn read(&self, path: &str) -> String {
        std::fs::read_to_string(self.vault.path().join(path)).unwrap()
    }

    fn render(&self, width: u16, height: u16) -> String {
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, height)).unwrap();
        terminal
            .draw(|frame| pour::tui::form::render(&self.app, frame))
            .unwrap();
        let buffer = terminal.backend().buffer();
        (0..height)
            .map(|y| {
                (0..width)
                    .map(|x| buffer[(x, y)].symbol())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The text inside the box whose top border holds `title`, row by row
    /// and joined with spaces, in a `width` by `height` terminal. Wrapped
    /// words come back together, and the form drawn beside the box is left
    /// out.
    fn boxed(&self, width: u16, height: u16, title: &str) -> String {
        let screen = self.render(width, height);
        let rows: Vec<Vec<char>> = screen.lines().map(|l| l.chars().collect()).collect();
        let top = rows
            .iter()
            .position(|r| r.iter().collect::<String>().contains(title))
            .unwrap_or_else(|| panic!("no box titled {title:?}:\n{screen}"));
        let left = rows[top].iter().position(|&c| c == '┌').unwrap();
        let right = rows[top].iter().rposition(|&c| c == '┐').unwrap();
        let mut text = Vec::new();
        for row in &rows[top + 1..] {
            if row[left] == '└' {
                break;
            }
            text.push(row[left + 1..right].iter().collect::<String>());
        }
        text.join(" ")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// Type `text` into `bean`, press Enter, and run the archive check as the
    /// loop would, with the terminal fitting the overlay or not.
    async fn retype_archived(&mut self, text: &str, fits: bool) {
        self.form_mut().active_field = 1;
        self.form_mut().active_config_idx = Some(0);
        self.type_text(text);
        let action = self.press(key(KeyCode::Enter));
        assert!(
            matches!(action, FormAction::CheckArchived { .. }),
            "{action:?}"
        );
        pour::tui::handle_check_archived(&mut self.app, "bean", text, fits).await;
        assert!(
            matches!(self.prompt(), Some(ShelfPrompt::Archived(p)) if p.name == HARBOUR),
            "{:?}",
            self.prompt()
        );
    }
}

// ─── Where Ctrl+D works ──────────────────────────────────────────────────────

#[tokio::test]
async fn ctrl_d_opens_the_date_prompt_on_the_highlighted_option() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&shelf_and_archive());
    f.open_form().await;
    f.dropdown(0, BLUE);

    assert_eq!(f.press(ctrl_d()), FormAction::None);
    let prompt = f.date_prompt();
    assert_eq!(prompt.name, BLUE);
    assert_eq!(prompt.buffer, today());
    assert_eq!(prompt.cursor, 10, "ready to edit at the end");
    assert_eq!(prompt.label, "finished", "the log's removed header");
    assert_eq!(f.status(), None);
}

#[tokio::test]
async fn ctrl_d_does_nothing_without_a_highlighted_option_or_an_open_dropdown() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&shelf_and_archive());
    f.open_form().await;

    // Nothing highlighted.
    f.dropdown(0, "");
    f.press(ctrl_d());
    assert!(f.prompt().is_none());

    // Highlighted, but the search hides it.
    f.dropdown(0, AMBER);
    f.type_text("blue");
    assert_eq!(f.press(ctrl_d()), FormAction::None);
    assert!(f.prompt().is_none());
    assert_eq!(f.search("bean"), Some("blue"), "no `d` typed");

    // The dropdown is closed.
    f.form_mut().search_buffers.clear();
    f.dropdown(0, AMBER);
    f.form_mut().dropdown_open = false;
    f.press(ctrl_d());
    assert!(f.prompt().is_none());
    assert_eq!(f.status(), None);
}

#[tokio::test]
async fn ctrl_d_on_an_empty_list_does_nothing() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&[(HARBOUR_ARCHIVED.to_string(), archived())]);
    f.open_form().await;
    assert!(f.options("bean").is_empty());
    f.dropdown(0, "");
    f.press(ctrl_d());
    assert!(f.prompt().is_none());
    assert_eq!(f.status(), None);
}

#[tokio::test]
async fn ctrl_d_does_nothing_on_a_select_without_an_archive_table() {
    let _home = StateHome::new().await;
    let mut files = shelf_and_archive();
    files.push(("Grinders/Burr One.md".to_string(), "x".to_string()));
    files.push(("Kettles/Gooseneck.md".to_string(), "x".to_string()));
    let mut f = Fixture::fs(&files);
    f.open_form().await;

    // `grinder`'s template has no archive table.
    f.dropdown(1, "Burr One");
    assert_eq!(f.press(ctrl_d()), FormAction::None);
    assert!(f.prompt().is_none());

    // `kettle` has no template, and its search text gets no `d`.
    f.dropdown(2, "Gooseneck");
    f.type_text("Goose");
    assert_eq!(f.press(ctrl_d()), FormAction::None);
    assert!(f.prompt().is_none());
    assert_eq!(f.search("kettle"), Some("Goose"));
    assert_eq!(f.status(), None);
}

#[tokio::test]
async fn ctrl_d_types_no_d_into_an_archive_enabled_search() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&shelf_and_archive());
    f.open_form().await;
    f.dropdown(0, BLUE);
    f.type_text("blu");
    f.press(ctrl_d());
    assert_eq!(f.search("bean"), Some("blu"));
    assert_eq!(f.date_prompt().name, BLUE);
}

#[tokio::test]
async fn ctrl_d_on_the_preset_row_asks_nothing() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&shelf_and_archive());
    f.open_form().await;
    let form = f.form_mut();
    form.active_field = 0;
    form.selected_preset_name = Some("Morning".to_string());
    assert_eq!(f.press(ctrl_d()), FormAction::None);
    assert!(
        !f.form().confirm_delete_preset,
        "Ctrl+D never reaches the `d` key"
    );
    assert!(f.prompt().is_none());
}

// ─── Vault unavailable ───────────────────────────────────────────────────────

fn listing_fails(root: &Path) -> Obsidian {
    Obsidian::over(root, |r| {
        (r.path == "/vault/Beans/").then_some(Reply::Status(500))
    })
}

#[tokio::test]
async fn ctrl_d_on_options_from_the_cache_or_nothing_says_the_vault_is_unavailable() {
    let _home = StateHome::new().await;
    for cached in [true, false] {
        let mut f = Fixture::new(&shelf_and_archive(), Some(listing_fails));
        if cached {
            f.cache
                .set("Beans", vec![AMBER.to_string(), BLUE.to_string()]);
        }
        f.open_form().await;
        let before = f.snapshot();
        f.dropdown(0, if cached { AMBER } else { "" });

        assert_eq!(f.press(ctrl_d()), FormAction::None);
        assert!(f.prompt().is_none());
        assert_eq!(f.status(), Some(pour::tui::form::shelf::VAULT_UNAVAILABLE));
        assert_eq!(f.snapshot(), before);
        let requests = f.obsidian.as_ref().unwrap().requests();
        assert!(requests.iter().all(|r| r.method == "GET"), "{requests:?}");
    }
}

// ─── The date prompt ─────────────────────────────────────────────────────────

#[tokio::test]
async fn the_date_prompt_takes_every_key_and_esc_cancels() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&shelf_and_archive());
    f.open_form().await;
    let before = f.snapshot();
    f.dropdown(0, BLUE);
    f.press(ctrl_d());

    // Keys that would move the form or the dropdown edit the prompt instead.
    f.press(key(KeyCode::Down));
    f.press(key(KeyCode::Tab));
    f.press(key(KeyCode::Char('s')));
    assert_eq!(f.value("bean"), BLUE);
    assert!(f.form().preset_overlay.is_none());
    assert_eq!(f.date_prompt().buffer, format!("{}s", today()));

    assert_eq!(f.press(key(KeyCode::Esc)), FormAction::None);
    assert!(f.prompt().is_none());
    assert_eq!(f.value("bean"), BLUE);
    assert!(f.form().dropdown_open);
    assert_eq!(f.snapshot(), before);
}

#[tokio::test]
async fn enter_archives_once_with_the_typed_date() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&shelf_and_archive());
    f.open_form().await;
    f.dropdown(0, BLUE);
    f.press(ctrl_d());
    f.retype_date("2026-03-20");
    let action = f.press(key(KeyCode::Enter));
    assert_eq!(
        action,
        FormAction::Shelf(ShelfAction::Archive {
            field_name: "bean".to_string(),
            name: BLUE.to_string(),
            removed: "2026-03-20".to_string(),
        })
    );
}

async fn refused_date(date: &str, reason: &str) {
    let mut f = Fixture::fs(&shelf_and_archive());
    f.open_form().await;
    let before = f.snapshot();
    f.dropdown(0, BLUE);
    f.press(ctrl_d());
    f.retype_date(date);
    let action = f.press(key(KeyCode::Enter));
    f.run(action).await;

    let prompt = f.date_prompt();
    assert_eq!(prompt.buffer, date, "the typed text stays");
    let error = prompt.error.as_deref().expect("the reason is shown");
    assert!(error.contains(reason), "{error}");
    assert_eq!(f.snapshot(), before);
    assert_eq!(f.options("bean"), [AMBER, BLUE, CEDAR]);
    assert_eq!(f.status(), None);
}

#[tokio::test]
async fn a_refused_date_keeps_the_prompt_open() {
    let _home = StateHome::new().await;
    let tomorrow = (Local::now().date_naive() + Days::new(1))
        .format("%Y-%m-%d")
        .to_string();
    refused_date(&tomorrow, "is after today").await;
    refused_date("03/05/26", "is not a date written YYYY-MM-DD").await;
    refused_date(
        "2026-03-01",
        "is before 2026-03-02, the earliest date the note's log allows",
    )
    .await;
}

// ─── Success ─────────────────────────────────────────────────────────────────

/// Archive `name` from a dropdown highlighting it, with today as the date.
async fn archive(f: &mut Fixture, name: &str) {
    f.dropdown(0, name);
    f.press(ctrl_d());
    let action = f.press(key(KeyCode::Enter));
    f.run(action).await;
}

#[tokio::test]
async fn archiving_moves_the_highlight_and_updates_the_list_and_the_cache() {
    let _home = StateHome::new().await;
    for api in [false, true] {
        let mut f = if api {
            Fixture::api(&shelf_and_archive())
        } else {
            Fixture::fs(&shelf_and_archive())
        };
        f.open_form().await;
        assert_eq!(f.cached("Beans"), [AMBER, BLUE, CEDAR]);

        // The middle one: the highlight moves down.
        archive(&mut f, BLUE).await;
        assert!(f.prompt().is_none());
        assert_eq!(f.status(), None);
        assert_eq!(f.options("bean"), [AMBER, CEDAR]);
        assert_eq!(f.value("bean"), CEDAR);
        assert_eq!(f.cached("Beans"), [AMBER, CEDAR]);
        let moved = f.read(&format!("Beans/archive/{BLUE}.md"));
        assert!(moved.contains("status: archived\n"), "{moved}");
        assert!(
            moved.contains(&format!("| market | {} |\n", today())),
            "{moved}"
        );
        assert!(!f.vault.path().join(shelf_path(BLUE)).exists());

        // The last one: the highlight moves up.
        archive(&mut f, CEDAR).await;
        assert_eq!(f.options("bean"), [AMBER]);
        assert_eq!(f.value("bean"), AMBER);

        // The only one: the field empties.
        archive(&mut f, AMBER).await;
        assert!(f.options("bean").is_empty());
        assert_eq!(f.value("bean"), "");
        assert!(f.cached("Beans").is_empty());

        // A form opened from the cache tier later doesn't offer them.
        let saved = Cache::load_from(f._state.path().join("cache.json"));
        assert_eq!(saved.get("Beans"), Some(Vec::new()));
    }
}

#[tokio::test]
async fn archiving_under_a_search_highlights_the_next_option_shown() {
    let _home = StateHome::new().await;
    let mut files = shelf_and_archive();
    files.push((shelf_path("Bluebird"), on_shelf()));
    let mut f = Fixture::fs(&files);
    f.open_form().await;
    f.dropdown(0, BLUE);
    f.type_text("blue");
    f.press(ctrl_d());
    let action = f.press(key(KeyCode::Enter));
    f.run(action).await;
    // `Cedar Row` is below in the full list, but the search hides it.
    assert_eq!(f.value("bean"), "Bluebird");
    assert_eq!(f.search("bean"), Some("blue"));
}

// ─── Other refusals and partial outcomes ─────────────────────────────────────

async fn archive_fails(f: &mut Fixture, name: &str, message: &str) {
    f.open_form().await;
    let options = f.options("bean");
    archive(f, name).await;
    assert!(f.prompt().is_none(), "the prompt closes");
    assert_eq!(f.options("bean"), options, "the list stays");
    assert_eq!(f.value("bean"), name);
    assert_eq!(f.cached("Beans"), options);
    let status = f.status().expect("the message is shown");
    assert!(status.contains(message), "{status}");
}

#[tokio::test]
async fn a_name_in_both_folders_is_refused_on_the_status_line() {
    let _home = StateHome::new().await;
    let mut files = shelf_and_archive();
    files.push((format!("Beans/archive/{BLUE}.md"), archived()));
    let mut f = Fixture::fs(&files);
    f.open_form().await;
    let before = f.snapshot();
    archive_fails(&mut f, BLUE, "the name is in both folders").await;
    assert_eq!(f.snapshot(), before);
}

#[tokio::test]
async fn a_log_with_no_open_row_is_refused_on_the_status_line() {
    let _home = StateHome::new().await;
    let mut files = shelf_and_archive();
    files[1].1 = archived().replace("status: archived\n", "status: shelf\n");
    let mut f = Fixture::fs(&files);
    f.open_form().await;
    let before = f.snapshot();
    archive_fails(&mut f, BLUE, "has no open row to close").await;
    assert!(
        f.status().unwrap().contains("\"finished\""),
        "{:?}",
        f.status()
    );
    assert_eq!(f.snapshot(), before);
}

#[tokio::test]
async fn an_unconfirmed_rewrite_leaves_the_option_listed() {
    let _home = StateHome::new().await;
    let mut f = Fixture::new(
        &shelf_and_archive(),
        Some(|root| Obsidian::over(root, |r| (r.method == "PUT").then_some(Reply::Status(500)))),
    );
    archive_fails(
        &mut f,
        BLUE,
        "may be marked archived while still on the shelf",
    )
    .await;
    assert!(f.vault.path().join(shelf_path(BLUE)).exists());
}

#[cfg(unix)]
#[tokio::test]
async fn a_failed_move_leaves_the_option_listed() {
    use std::os::unix::fs::PermissionsExt;

    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&shelf_and_archive());
    let folder = f.vault.path().join("Beans/archive");
    let chmod = |mode| {
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    chmod(0o555);
    if std::fs::write(folder.join("probe.md"), "").is_ok() {
        chmod(0o755);
        return; // Root, or a volume without permission bits, such as NTFS.
    }
    f.open_form().await;
    let options = f.options("bean");
    archive(&mut f, BLUE).await;
    chmod(0o755);

    assert!(f.prompt().is_none());
    assert_eq!(f.options("bean"), options);
    assert_eq!(f.cached("Beans"), options);
    let status = f.status().expect("the message is shown");
    assert!(
        status.contains("is marked archived but is still on the shelf"),
        "{status}"
    );
    assert!(f.read(&shelf_path(BLUE)).contains("status: archived\n"));
}

// ─── D7 ──────────────────────────────────────────────────────────────────────

#[tokio::test]
async fn o_links_the_archived_name_once_and_changes_nothing() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&shelf_and_archive());
    f.open_form().await;
    let before = f.snapshot();
    f.retype_archived(TYPED, true).await;

    // The prompt takes every key: Down doesn't reach the dropdown.
    assert_eq!(f.press(key(KeyCode::Down)), FormAction::None);
    assert_eq!(f.value("bean"), "");

    assert_eq!(f.press(key(KeyCode::Char('o'))), FormAction::None);
    assert!(f.prompt().is_none());
    assert_eq!(f.value("bean"), HARBOUR, "the name as the folder lists it");
    assert_eq!(f.search("bean"), None);
    assert!(!f.form().dropdown_open);
    assert_eq!(f.status(), None);
    assert_eq!(f.snapshot(), before);
}

#[tokio::test]
async fn esc_on_the_d7_prompt_puts_things_back() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&shelf_and_archive());
    f.open_form().await;
    let before = f.snapshot();
    f.form_mut()
        .field_values
        .insert("bean".to_string(), AMBER.to_string());
    f.retype_archived(TYPED, true).await;

    assert_eq!(f.press(key(KeyCode::Esc)), FormAction::None);
    assert!(f.prompt().is_none());
    assert_eq!(f.value("bean"), AMBER);
    assert_eq!(f.search("bean"), Some(TYPED));
    assert!(f.form().sub_form.is_none());
    assert_eq!(f.status(), None);
    assert_eq!(f.snapshot(), before);
}

#[tokio::test]
async fn r_in_a_terminal_too_small_says_why_and_o_still_works() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&shelf_and_archive());
    f.open_form().await;
    let before = f.snapshot();
    f.retype_archived(TYPED, false).await;

    assert_eq!(f.press(key(KeyCode::Char('r'))), FormAction::None);
    let Some(ShelfPrompt::Archived(prompt)) = f.prompt() else {
        panic!("the D7 prompt stays open");
    };
    assert_eq!(
        prompt.error.as_deref(),
        Some(pour::tui::form::shelf::too_small().as_str())
    );
    assert_eq!(f.snapshot(), before);

    f.press(key(KeyCode::Char('o')));
    assert_eq!(f.value("bean"), HARBOUR);
}

#[tokio::test]
async fn r_opens_the_restock_overlay_with_today_and_the_restock_defaults() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&shelf_and_archive());
    f.open_form().await;
    f.retype_archived(TYPED, true).await;

    let action = f.press(key(KeyCode::Char('r')));
    assert_eq!(
        action,
        FormAction::Shelf(ShelfAction::OpenRestock {
            field_name: "bean".to_string(),
            name: HARBOUR.to_string(),
        })
    );
    f.run(action).await;

    let overlay = f.overlay();
    let rows: Vec<(&str, &str)> = overlay
        .rows
        .iter()
        .map(|r| (r.name.as_str(), r.prompt.as_str()))
        .collect();
    assert_eq!(
        rows,
        [
            (ADDED_ROW, "added"),
            ("roast_date", "Roast date"),
            ("price", "Price"),
            ("shop", "Bought from"),
        ]
    );
    let value = |row: &str| overlay.form.field_values[row].as_str();
    assert_eq!(value(ADDED_ROW), today());
    assert_eq!(value("roast_date"), "", "a date field starts empty");
    assert_eq!(value("price"), "18");
    assert_eq!(value("shop"), "market");
    assert_eq!(f.value("bean"), "", "nothing is linked yet");
    assert_eq!(f.search("bean"), Some(TYPED));
}

#[tokio::test]
async fn a_refused_find_opens_no_overlay() {
    let _home = StateHome::new().await;
    let mut files = shelf_and_archive();
    files[3].1 = archived().replace("## Bags\n", "## Bags\n\n## Bags\n");
    let mut f = Fixture::fs(&files);
    f.open_form().await;
    f.retype_archived(TYPED, true).await;
    let action = f.press(key(KeyCode::Char('r')));
    f.run(action).await;

    assert!(f.prompt().is_none());
    let status = f.status().expect("the reason is shown");
    assert!(status.contains("nothing changed"), "{status}");
    assert_eq!(f.value("bean"), "");
    assert_eq!(f.search("bean"), Some(TYPED));
}

// ─── The restock overlay ─────────────────────────────────────────────────────

/// Retype the archived name, press `r`, and run the find.
async fn open_overlay(f: &mut Fixture) {
    f.open_form().await;
    f.retype_archived(TYPED, true).await;
    let action = f.press(key(KeyCode::Char('r')));
    f.run(action).await;
    f.overlay();
}

/// Move to the `[ restock ]` button and press Enter.
fn confirm(f: &mut Fixture) -> FormAction {
    while f.overlay().form.active_field < f.overlay().rows.len() {
        f.press(key(KeyCode::Down));
    }
    f.press(key(KeyCode::Enter))
}

#[tokio::test]
async fn overlay_rows_take_input_as_the_sub_form_does() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&shelf_and_archive());
    open_overlay(&mut f).await;

    // `number`: digits, `.` and `-` only.
    f.press(key(KeyCode::Down));
    f.press(key(KeyCode::Down));
    f.type_text("x.5");
    assert_eq!(f.overlay().form.field_values["price"], "18.5");

    // `static_select` with `allow_create`: cycles, and takes typed text.
    f.press(key(KeyCode::Down));
    f.press(key(KeyCode::Right));
    assert_eq!(f.overlay().form.field_values["shop"], "web");
    f.type_text("stall");
    assert_eq!(f.overlay().form.field_values["shop"], "stall");
}

#[tokio::test]
async fn confirming_passes_every_restock_field_and_a_cleared_one_is_written_empty() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&shelf_and_archive());
    open_overlay(&mut f).await;

    // Clear `price`.
    f.press(key(KeyCode::Down));
    f.press(key(KeyCode::Down));
    f.press(key(KeyCode::Backspace));
    f.press(key(KeyCode::Backspace));
    let action = confirm(&mut f);
    let values: HashMap<String, String> = [("roast_date", ""), ("price", ""), ("shop", "market")]
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    assert_eq!(
        action,
        FormAction::Shelf(ShelfAction::Restock {
            field_name: "bean".to_string(),
            name: HARBOUR.to_string(),
            added: today(),
            values,
        })
    );
    f.run(action).await;

    let note = f.read("Beans/Harbour - El Faro.md");
    assert!(note.lines().any(|l| l.trim_end() == "price:"), "{note}");
    assert!(
        note.contains(&format!("| {} |  |  | market |  |\n", today())),
        "{note}"
    );
}

#[tokio::test]
async fn a_refused_date_or_value_keeps_the_overlay_and_its_values() {
    let _home = StateHome::new().await;
    // Before the last row's `finished`, then a roast date not written
    // YYYY-MM-DD.
    for (row, typed, reason) in [
        (
            ADDED_ROW,
            "2026-03-15",
            "is before 2026-04-01, the earliest date the note's log allows",
        ),
        (
            "roast_date",
            "03/05/26",
            "Roast date: enter a date as YYYY-MM-DD",
        ),
    ] {
        let mut f = Fixture::fs(&shelf_and_archive());
        open_overlay(&mut f).await;
        let before = f.snapshot();
        let index = f.overlay().rows.iter().position(|r| r.name == row).unwrap();
        for _ in 0..index {
            f.press(key(KeyCode::Down));
        }
        for _ in 0..12 {
            f.press(key(KeyCode::Backspace));
        }
        f.type_text(typed);
        let action = confirm(&mut f);
        f.run(action).await;

        let overlay = f.overlay();
        let error = overlay.form.error_message.as_deref().expect("the reason");
        assert!(error.contains(reason), "{error}");
        assert_eq!(overlay.form.field_values[row], typed);
        assert_eq!(overlay.form.field_values["price"], "18");
        assert_eq!(f.snapshot(), before);
        assert_eq!(f.value("bean"), "");
    }
}

#[tokio::test]
async fn esc_on_the_overlay_writes_nothing_and_puts_things_back() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&shelf_and_archive());
    open_overlay(&mut f).await;
    let before = f.snapshot();
    f.press(key(KeyCode::Esc));
    assert!(f.prompt().is_none());
    assert_eq!(f.value("bean"), "");
    assert_eq!(f.search("bean"), Some(TYPED));
    assert_eq!(f.snapshot(), before);
}

#[tokio::test]
async fn a_restock_links_the_name_and_submit_creates_nothing() {
    let _home = StateHome::new().await;
    for api in [false, true] {
        let files = shelf_and_archive();
        let mut f = if api {
            Fixture::api(&files)
        } else {
            Fixture::fs(&files)
        };
        open_overlay(&mut f).await;
        let action = confirm(&mut f);
        f.run(action).await;

        assert!(f.prompt().is_none());
        assert_eq!(f.value("bean"), HARBOUR);
        assert_eq!(f.search("bean"), None);
        assert!(!f.form().dropdown_open);
        assert!(f.options("bean").contains(&HARBOUR.to_string()));
        assert!(f.cached("Beans").contains(&HARBOUR.to_string()));
        assert_eq!(f.status(), None);
        let note = f.read("Beans/Harbour - El Faro.md");
        assert!(note.contains("status: shelf\n"), "{note}");
        assert!(note.contains("stocked: 2\n"), "{note}");
        assert!(!f.vault.path().join(HARBOUR_ARCHIVED).exists());

        let before = f.snapshot();
        pour::tui::handle_submit(&mut f.app, &mut f.cache).await;
        let summary = f.app.summary_state.as_ref().expect("the summary is shown");
        assert_eq!(summary.file_path.as_deref(), Some("Brews/brew.md"));
        assert!(summary.auto_created_notes.is_empty());
        assert!(
            !summary.message.contains(&use_once_message(HARBOUR)),
            "{}",
            summary.message
        );
        assert!(
            f.app.deferred_stderr.is_empty(),
            "{:?}",
            f.app.deferred_stderr
        );
        let mut after = f.snapshot();
        let capture = after.remove("Brews/brew.md").expect("the capture");
        assert!(capture.contains(HARBOUR), "{capture}");
        assert_eq!(after, before, "no second note");
    }
}

/// Open the overlay over the stand-in with `put` answering every PUT.
async fn restock_when_put(status: u16) -> Fixture {
    let start: fn(&Path) -> Obsidian = match status {
        400 => |root| {
            Obsidian::over(root, |r: &Request| {
                (r.method == "PUT").then_some(Reply::Status(400))
            })
        },
        _ => |root| {
            Obsidian::over(root, |r: &Request| {
                (r.method == "PUT").then_some(Reply::Status(500))
            })
        },
    };
    let mut f = Fixture::new(&shelf_and_archive(), Some(start));
    open_overlay(&mut f).await;
    let action = confirm(&mut f);
    f.run(action).await;
    f
}

#[tokio::test]
async fn after_no_row_or_an_unconfirmed_rewrite_the_name_is_linked_and_the_status_says_so() {
    let _home = StateHome::new().await;
    for (status, message) in [
        (400, "is back on the shelf, without a new row in its log"),
        (500, "The new row may or may not be in the log"),
    ] {
        let f = restock_when_put(status).await;
        assert!(f.prompt().is_none());
        assert_eq!(f.value("bean"), HARBOUR);
        assert!(f.options("bean").contains(&HARBOUR.to_string()));
        assert!(f.cached("Beans").contains(&HARBOUR.to_string()));
        let shown = f.status().expect("the message is shown");
        assert!(shown.contains(message), "{shown}");
        assert_eq!(f.read("Beans/Harbour - El Faro.md"), archived());
    }
}

#[tokio::test]
async fn any_other_refusal_closes_the_overlay_and_leaves_the_field() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&shelf_and_archive());
    open_overlay(&mut f).await;
    // A copy lands on the shelf while the overlay is open.
    std::fs::write(f.vault.path().join("Beans/Harbour - El Faro.md"), "copy").unwrap();
    let before = f.snapshot();
    let action = confirm(&mut f);
    f.run(action).await;

    assert!(f.prompt().is_none());
    assert_eq!(f.value("bean"), "");
    assert!(!f.options("bean").contains(&HARBOUR.to_string()));
    let status = f.status().expect("the message is shown");
    assert!(status.contains("the name is in both folders"), "{status}");
    assert_eq!(f.snapshot(), before);
}

// ─── What's drawn ────────────────────────────────────────────────────────────

#[tokio::test]
async fn the_footer_offers_ctrl_d_only_on_an_open_archive_enabled_dropdown() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&shelf_and_archive());
    f.open_form().await;

    f.dropdown(0, AMBER);
    assert!(f.render(120, 30).contains("^D archive"));

    f.form_mut().dropdown_open = false;
    assert!(!f.render(120, 30).contains("^D archive"));

    f.dropdown(1, "");
    assert!(!f.render(120, 30).contains("^D archive"));
    f.dropdown(2, "");
    assert!(!f.render(120, 30).contains("^D archive"));
}

#[tokio::test]
async fn each_prompt_shows_its_own_keys() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&shelf_and_archive());
    f.open_form().await;

    f.dropdown(0, AMBER);
    f.press(ctrl_d());
    let screen = f.render(100, 30);
    assert!(screen.contains(&format!("Archive '{AMBER}'")), "{screen}");
    assert!(
        screen.contains(&format!("finished: {}", today())),
        "{screen}"
    );
    assert!(screen.contains("Enter archive  Esc cancel"), "{screen}");
    f.press(key(KeyCode::Esc));

    f.form_mut()
        .field_values
        .insert("bean".to_string(), String::new());
    f.retype_archived(TYPED, true).await;
    let screen = f.render(100, 30);
    assert!(
        screen.contains(&format!("'{HARBOUR}' is archived")),
        "{screen}"
    );
    assert!(
        screen.contains("r restock  o use once  Esc cancel"),
        "{screen}"
    );

    let action = f.press(key(KeyCode::Char('r')));
    f.run(action).await;
    let screen = f.render(100, 30);
    assert!(screen.contains(&format!("Restock: {HARBOUR}")), "{screen}");
    assert!(screen.contains("[ restock ]"), "{screen}");
    assert!(screen.contains("Roast date"), "{screen}");
    assert!(screen.contains("Esc cancel"), "{screen}");
}

// ─── Small terminals ─────────────────────────────────────────────────────────
//
// Each prompt takes every key while it's open, so it must be drawn at any
// size: in a terminal too small to draw it whole, it is clamped and clipped,
// never skipped.

#[tokio::test]
async fn the_d7_prompt_and_its_too_small_reason_show_in_small_terminals() {
    let _home = StateHome::new().await;
    let reason = pour::tui::form::shelf::too_small();
    for (width, height) in [(25, 24), (80, 7), (30, 9)] {
        let mut f = Fixture::fs(&shelf_and_archive());
        f.open_form().await;
        f.retype_archived(TYPED, false).await;
        let title = format!("'{HARBOUR}'");
        let shown = f.boxed(width, height, &title);
        assert!(
            shown.contains("r restock o use once Esc cancel"),
            "{width}x{height}: {shown}"
        );

        f.press(key(KeyCode::Char('r')));
        let shown = f.boxed(width, height, &title);
        assert!(
            shown.contains("r restock o use once Esc cancel"),
            "{width}x{height} after r: {shown}"
        );
        assert!(
            shown.contains(&format!("! {reason}")),
            "{width}x{height} after r: {shown}"
        );
    }
}

#[tokio::test]
async fn the_date_prompt_and_its_refusal_show_in_small_terminals() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&shelf_and_archive());
    f.open_form().await;
    f.dropdown(0, AMBER);
    f.press(ctrl_d());
    f.retype_date("03/05/26");
    let action = f.press(key(KeyCode::Enter));
    f.run(action).await;
    let error = f.date_prompt().error.clone().expect("the reason");

    for (width, height) in [(25, 24), (80, 7), (30, 9)] {
        let shown = f.boxed(width, height, &format!("'{AMBER}'"));
        assert!(
            shown.contains("finished: 03/05/26"),
            "{width}x{height}: {shown}"
        );
        assert!(
            shown.contains(&format!("! {error}")),
            "{width}x{height}: {shown}"
        );
        assert!(
            shown.contains("Enter archive Esc cancel"),
            "{width}x{height}: {shown}"
        );
    }
}

#[tokio::test]
async fn the_restock_overlay_shows_its_active_row_after_the_terminal_shrinks() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&shelf_and_archive());
    open_overlay(&mut f).await;
    let title = format!("Restock: {HARBOUR}");

    // 30 by 7 leaves room for three of the four rows.
    let shown = f.boxed(30, 7, &title);
    assert!(shown.contains("▸ added"), "{shown}");
    assert!(shown.contains("Esc cancel"), "{shown}");
    for _ in 0..3 {
        f.press(key(KeyCode::Down));
    }
    let shown = f.boxed(30, 7, &title);
    assert!(shown.contains("▸ Bought from market"), "{shown}");
    assert!(
        !shown.contains("added"),
        "the first row scrolled off: {shown}"
    );
    assert!(shown.contains("[ restock ]"), "{shown}");
    assert!(shown.contains("Esc cancel"), "{shown}");
}

/// Whether drawing the form at `width` by `height` panics.
fn panics(f: &Fixture, width: u16, height: u16) -> bool {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f.render(width, height))).is_err()
}

/// Draw the form with its open prompt at every size up to 50 by 14, and
/// fail where the prompt panics and the form without it doesn't. The form's
/// open dropdown can panic on its own in a terminal a few columns wide.
fn sweep(f: &mut Fixture) {
    for width in 1..=50 {
        for height in 1..=14 {
            if !panics(f, width, height) {
                continue;
            }
            let prompt = f.form_mut().shelf_prompt.take();
            let without = panics(f, width, height);
            f.form_mut().shelf_prompt = prompt;
            assert!(without, "the prompt panics at {width}x{height}");
        }
    }
}

#[tokio::test]
async fn no_prompt_panics_at_any_small_size() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&shelf_and_archive());
    f.open_form().await;

    f.dropdown(0, AMBER);
    f.press(ctrl_d());
    sweep(&mut f);
    f.press(key(KeyCode::Esc));

    f.form_mut()
        .field_values
        .insert("bean".to_string(), String::new());
    f.retype_archived(TYPED, true).await;
    sweep(&mut f);
    let action = f.press(key(KeyCode::Char('r')));
    f.run(action).await;
    f.overlay();
    sweep(&mut f);
}

// ─── Restock overlay: Ctrl letters and new options ───────────────────────────

#[tokio::test]
async fn a_ctrl_letter_types_nothing_into_an_overlay_row() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&shelf_and_archive());
    open_overlay(&mut f).await;
    let ctrl = |c| KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL);

    f.press(ctrl('d'));
    f.press(ctrl('r'));
    assert_eq!(f.overlay().form.field_values[ADDED_ROW], today());
    for _ in 0..3 {
        f.press(key(KeyCode::Down));
    }
    f.press(ctrl('d'));
    assert_eq!(f.overlay().form.field_values["shop"], "market");
    assert!(f.prompt().is_some(), "the overlay stays open");
}

#[tokio::test]
async fn an_altgr_character_still_types_into_an_overlay_row() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&shelf_and_archive());
    open_overlay(&mut f).await;

    // Windows reports AltGr+Q (`@` on a German layout) as Ctrl+Alt.
    f.press(key(KeyCode::Down));
    let before = f.overlay().form.field_values["roast_date"].clone();
    f.press(KeyEvent::new(
        KeyCode::Char('@'),
        KeyModifiers::CONTROL | KeyModifiers::ALT,
    ));
    assert_eq!(
        f.overlay().form.field_values["roast_date"],
        format!("{before}@")
    );
}

#[tokio::test]
async fn the_overlay_keeps_its_full_key_hints_above_the_size_floor() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&shelf_and_archive());
    open_overlay(&mut f).await;
    let title = format!("Restock: {HARBOUR}");

    // At 80 columns the box is narrower than the full hint line. It is cut
    // at the edge, as before, rather than swapped for the short one.
    let shown = f.boxed(80, 24, &title);
    assert!(shown.contains("↑↓ navigate"), "{shown}");
    assert!(shown.contains("Enter submit"), "{shown}");
}

/// Point `POUR_CONFIG` at a copy of the fixture's config. Hold a
/// [`StateHome`] for the guard's life.
fn config_on_disk() -> (tempfile::NamedTempFile, common::EnvGuard) {
    use std::io::Write;
    let mut file = tempfile::NamedTempFile::new().unwrap();
    file.write_all(CONFIG.as_bytes()).unwrap();
    file.flush().unwrap();
    let guard = common::EnvGuard::set("POUR_CONFIG", file.path().to_str().unwrap());
    (file, guard)
}

#[tokio::test]
async fn a_new_value_typed_in_the_overlay_joins_its_options_in_config() {
    let _home = StateHome::new().await;
    let (file, _config) = config_on_disk();
    let mut f = Fixture::fs(&shelf_and_archive());
    open_overlay(&mut f).await;
    for _ in 0..3 {
        f.press(key(KeyCode::Down));
    }
    f.type_text("stall");
    let action = confirm(&mut f);
    f.run(action).await;

    assert_eq!(f.value("bean"), HARBOUR);
    assert_eq!(shop_options_of(&f.app.config), ["market", "web", "stall"]);
    let on_disk = Config::from_toml(&std::fs::read_to_string(file.path()).unwrap()).unwrap();
    assert_eq!(shop_options_of(&on_disk), ["market", "web", "stall"]);
}

#[tokio::test]
async fn a_refused_or_partial_restock_adds_no_option() {
    let _home = StateHome::new().await;
    let (file, _config) = config_on_disk();
    let put_400: fn(&Path) -> Obsidian = |root| {
        Obsidian::over(root, |r: &Request| {
            (r.method == "PUT").then_some(Reply::Status(400))
        })
    };
    // An `added` before the last `finished` is refused and keeps the
    // overlay. A PUT 400 after the move is `NoRow`: the row, and the new
    // value with it, never reached the note.
    for (start, added) in [(None, "2026-03-15"), (Some(put_400), "")] {
        let mut f = Fixture::new(&shelf_and_archive(), start);
        open_overlay(&mut f).await;
        if !added.is_empty() {
            for _ in 0..12 {
                f.press(key(KeyCode::Backspace));
            }
            f.type_text(added);
        }
        for _ in 0..3 {
            f.press(key(KeyCode::Down));
        }
        f.type_text("stall");
        let action = confirm(&mut f);
        f.run(action).await;
        if start.is_none() {
            assert!(f.overlay().form.error_message.is_some());
        } else {
            assert_eq!(f.value("bean"), HARBOUR, "NoRow links the name");
        }
        assert_eq!(shop_options_of(&f.app.config), ["market", "web"]);
        assert_eq!(std::fs::read_to_string(file.path()).unwrap(), CONFIG);
    }
}

#[tokio::test]
async fn the_sub_form_still_adds_a_new_value_to_its_options() {
    let _home = StateHome::new().await;
    let (file, _config) = config_on_disk();
    let mut f = Fixture::fs(&shelf_and_archive());
    f.open_form().await;
    let values = [("roast_date", ""), ("price", "12"), ("shop", "stall")]
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    pour::tui::handle_create_from_template(
        &mut f.app,
        &mut f.cache,
        "bean",
        "bean",
        "Dusk Washed",
        &values,
    )
    .await;

    assert!(f.vault.path().join("Beans/Dusk Washed.md").exists());
    assert_eq!(shop_options_of(&f.app.config), ["market", "web", "stall"]);
    let on_disk = Config::from_toml(&std::fs::read_to_string(file.path()).unwrap()).unwrap();
    assert_eq!(shop_options_of(&on_disk), ["market", "web", "stall"]);
}

fn shop_options_of(config: &Config) -> Vec<String> {
    config.templates.as_ref().unwrap()["bean"].fields[2]
        .options
        .clone()
        .unwrap_or_default()
}
