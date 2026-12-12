//! Archived options in the TUI dropdown (option-archive spec §8.1, §8.2,
//! step 6b): `Ctrl+E` shows them under the on-shelf options, `Up` and `Down`
//! move through them, `Enter` on one opens the D7 prompt, and leaving any
//! other way puts the field's value back.
//!
//! Key presses go through `handle_key`, and the event loop's half through
//! `handle_shelf_action`, over the filesystem or the stand-in Obsidian. Names,
//! dates and notes are invented.

mod common;
#[path = "support/obsidian.rs"]
mod obsidian;

use std::collections::BTreeMap;
use std::path::Path;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use pour::app::{App, Screen};
use pour::autocreate::use_once_message;
use pour::config::Config;
use pour::data::ArchivedOption;
use pour::data::cache::Cache;
use pour::data::field_presets::FieldPresets;
use pour::data::history::History;
use pour::data::presets::{PresetEntry, Presets};
use pour::transport::Transport;
use pour::transport::fs::FsWriter;
use pour::tui::form::render::select::{NO_ARCHIVED, NO_ARCHIVED_MATCH};
use pour::tui::form::shelf::archived::{self, ARCHIVED_UNAVAILABLE};
use pour::tui::form::shelf::{ShelfAction, ShelfPrompt, too_small};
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

[[modules.brew.fields]]
name = "note"
field_type = "text"
prompt = "Note"

[[modules.brew.fields]]
name = "notes"
field_type = "textarea"
prompt = "Notes"

[templates.bean]
path = "Beans/{{name}}.md"

[[templates.bean.fields]]
name = "price"
field_type = "number"
prompt = "Price"

[templates.bean.archive]
folder = "archive"
restock = ["price"]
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
/// Archived on 2026-05-12, the newest.
const JUNIPER: &str = "Juniper Lane";
/// Archived on 2026-04-01.
const HARBOUR: &str = "Harbour - El Faro";
/// Archived, with no `last_removed`.
const KESTREL: &str = "Kestrel Bay";

/// An on-shelf bean with one open row added on 2026-03-02.
fn on_shelf() -> String {
    "---\n\
date: 2026-03-02\n\
price: \"18\"\n\
status: shelf\n\
stocked: 1\n\
last_added: 2026-03-02\n\
---\n\
\n\
## Bags\n\
\n\
| added | price | finished |\n\
| --- | --- | --- |\n\
| 2026-03-02 | 18 |  |\n"
        .to_string()
}

/// [`on_shelf`] archived on `removed`, or with that key missing.
fn archived_on(removed: Option<&str>) -> String {
    let date = removed.unwrap_or("2026-03-20");
    let key = removed.map_or(String::new(), |d| format!("last_removed: {d}\n"));
    on_shelf()
        .replace("status: shelf\n", "status: archived\n")
        .replace(
            "last_added: 2026-03-02\n",
            &format!("last_added: 2026-03-02\n{key}"),
        )
        .replace("| 18 |  |\n", &format!("| 18 | {date} |\n"))
}

fn shelf_path(name: &str) -> String {
    format!("Beans/{name}.md")
}

fn archive_path(name: &str) -> String {
    format!("Beans/archive/{name}.md")
}

/// Three beans on the shelf and three archived.
fn beans() -> Vec<(String, String)> {
    let mut files: Vec<(String, String)> = [AMBER, BLUE, CEDAR]
        .iter()
        .map(|n| (shelf_path(n), on_shelf()))
        .collect();
    files.push((archive_path(HARBOUR), archived_on(Some("2026-04-01"))));
    files.push((archive_path(JUNIPER), archived_on(Some("2026-05-12"))));
    files.push((archive_path(KESTREL), archived_on(None)));
    files
}

/// The archived part, as it lists for [`beans`].
const LISTED: [&str; 3] = [JUNIPER, HARBOUR, KESTREL];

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

fn ctrl(c: char) -> KeyEvent {
    KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL)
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
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 9).unwrap();
        pour::tui::fetch_dynamic_options(&mut self.app, "brew", &mut self.cache, today).await;
    }

    fn form(&self) -> &pour::app::FormState {
        self.app.form_state.as_ref().unwrap()
    }

    fn form_mut(&mut self) -> &mut pour::app::FormState {
        self.app.form_state.as_mut().unwrap()
    }

    /// Focus field `index` (0 is `bean`) with `value` in it.
    fn focus(&mut self, index: usize, value: &str) {
        let field = ["bean", "grinder", "kettle", "note", "notes"][index];
        let form = self.form_mut();
        form.active_field = index + 1; // 0 is the preset row
        form.active_config_idx = Some(index);
        form.field_values
            .insert(field.to_string(), value.to_string());
    }

    /// Focus field `index` with its dropdown open on `value`.
    fn dropdown(&mut self, index: usize, value: &str) {
        self.focus(index, value);
        self.form_mut().dropdown_open = true;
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

    /// Open `bean`'s dropdown on `value` and show its archived options,
    /// listing them as the loop would on the first press.
    async fn show(&mut self, value: &str) {
        self.dropdown(0, value);
        let action = self.press(ctrl('e'));
        if action != FormAction::None {
            assert_eq!(
                action,
                FormAction::Shelf(ShelfAction::ListArchived {
                    field_name: "bean".to_string()
                })
            );
            self.run(action).await;
        }
        assert!(self.shown(), "status: {:?}", self.status());
    }

    fn shown(&self) -> bool {
        archived::is_shown(self.form(), "bean")
    }

    /// The archived part's names, as the dropdown shows them now.
    fn archived(&self) -> Vec<String> {
        let search = self.search("bean").unwrap_or("");
        archived::shown(self.form(), "bean", search)
            .into_iter()
            .map(|o| o.name.clone())
            .collect()
    }

    fn listed(&self) -> Option<&Vec<ArchivedOption>> {
        self.form().archived.lists.get("bean")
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

    /// The D7 prompt's option name.
    fn d7(&self) -> &str {
        match self.prompt() {
            Some(ShelfPrompt::Archived(p)) => &p.name,
            other => panic!("expected the D7 prompt, got {other:?}"),
        }
    }

    fn requests(&self) -> Vec<Request> {
        self.obsidian.as_ref().unwrap().requests()
    }

    fn snapshot(&self) -> Files {
        snapshot(self.vault.path())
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

    /// The footer's key-hint row at `width` by 24, trailing spaces dropped.
    fn footer(&self, width: u16) -> String {
        let screen = self.render(width, 24);
        screen.lines().nth(22).unwrap().trim_end().to_string()
    }

    /// The rows inside the box whose top border holds `title`, in a `width`
    /// by `height` terminal, each with its spaces collapsed. The form drawn
    /// beside the box is left out.
    fn box_rows(&self, width: u16, height: u16, title: &str) -> Vec<String> {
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
            let inside: String = row[left + 1..right].iter().collect();
            text.push(inside.split_whitespace().collect::<Vec<_>>().join(" "));
        }
        text
    }

    /// The top and bottom borders of the box whose top border holds
    /// `title`, corners included.
    fn box_borders(&self, width: u16, height: u16, title: &str) -> (String, String) {
        let screen = self.render(width, height);
        let rows: Vec<Vec<char>> = screen.lines().map(|l| l.chars().collect()).collect();
        let top = rows
            .iter()
            .position(|r| r.iter().collect::<String>().contains(title))
            .unwrap_or_else(|| panic!("no box titled {title:?}:\n{screen}"));
        let left = rows[top].iter().position(|&c| c == '┌').unwrap();
        let right = rows[top].iter().rposition(|&c| c == '┐').unwrap();
        let bottom = (top + 1..rows.len())
            .find(|&y| rows[y][left] == '└')
            .unwrap_or_else(|| panic!("box {title:?} has no bottom:\n{screen}"));
        let border = |y: usize| rows[y][left..=right].iter().collect::<String>();
        (border(top), border(bottom))
    }

    /// The dropdown's rows, joined with ` | `.
    fn options_box(&self, width: u16, height: u16) -> String {
        self.box_rows(width, height, " Options ").join(" | ")
    }
}

// ─── Where Ctrl+E works ──────────────────────────────────────────────────────

#[tokio::test]
async fn ctrl_e_shows_the_archived_options_and_a_second_press_hides_them() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&beans());
    f.open_form().await;
    f.dropdown(0, AMBER);

    let action = f.press(ctrl('e'));
    assert_eq!(
        action,
        FormAction::Shelf(ShelfAction::ListArchived {
            field_name: "bean".to_string()
        })
    );
    assert!(!f.shown(), "nothing shows before the listing");
    f.run(action).await;
    assert!(f.shown());
    assert_eq!(f.archived(), LISTED);
    assert_eq!(f.status(), None);

    assert_eq!(f.press(ctrl('e')), FormAction::None);
    assert!(!f.shown());
    assert!(f.form().dropdown_open, "hiding keeps the dropdown open");
    assert_eq!(f.value("bean"), AMBER);
}

#[tokio::test]
async fn ctrl_e_does_nothing_anywhere_else_and_types_no_e() {
    let _home = StateHome::new().await;
    let mut files = beans();
    files.push(("Grinders/Burr One.md".to_string(), "x".to_string()));
    files.push(("Kettles/Gooseneck.md".to_string(), "x".to_string()));
    let mut f = Fixture::fs(&files);
    f.open_form().await;

    // A text field.
    f.focus(3, "bright");
    f.form_mut().cursor_position = 6;
    assert_eq!(f.press(ctrl('e')), FormAction::None);
    assert_eq!(f.value("note"), "bright");

    // An open textarea.
    f.focus(4, "line");
    f.form_mut().textarea_open = true;
    f.form_mut().cursor_position = 4;
    assert_eq!(f.press(ctrl('e')), FormAction::None);
    assert_eq!(f.value("notes"), "line");
    f.form_mut().textarea_open = false;

    // The preset row.
    f.form_mut().active_field = 0;
    f.form_mut().active_config_idx = None;
    assert_eq!(f.press(ctrl('e')), FormAction::None);
    assert_eq!(f.form().active_field, 0);

    // A select without an archive table, and one without a template, whose
    // search text gets no `e`.
    f.dropdown(1, "Burr One");
    assert_eq!(f.press(ctrl('e')), FormAction::None);
    f.dropdown(2, "Gooseneck");
    f.type_text("Goo");
    assert_eq!(f.press(ctrl('e')), FormAction::None);
    assert_eq!(f.search("kettle"), Some("Goo"));

    // `bean` with its dropdown closed.
    f.form_mut().search_buffers.clear();
    f.focus(0, AMBER);
    f.form_mut().dropdown_open = false;
    assert_eq!(f.press(ctrl('e')), FormAction::None);
    assert!(!f.form().dropdown_open);

    assert!(f.form().archived.lists.is_empty(), "nothing was listed");
    assert!(f.form().archived.shown.is_none());
    assert_eq!(f.status(), None);
}

#[tokio::test]
async fn ctrl_e_types_no_e_into_an_archive_enabled_search() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&beans());
    f.open_form().await;
    f.dropdown(0, AMBER);
    f.type_text("ar");
    f.show(AMBER).await;
    assert_eq!(f.search("bean"), Some("ar"));
}

#[tokio::test]
async fn the_shelf_prompts_take_ctrl_e() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&beans());
    f.open_form().await;
    f.show(CEDAR).await;
    f.press(key(KeyCode::Down));
    f.press(key(KeyCode::Enter));
    assert_eq!(f.d7(), JUNIPER);

    assert_eq!(f.press(ctrl('e')), FormAction::None);
    assert_eq!(f.d7(), JUNIPER, "the prompt stays open");
    assert!(f.shown(), "and the list stays shown behind it");
}

// ─── One listing per field per form ──────────────────────────────────────────

#[tokio::test]
async fn the_archive_folder_is_listed_once_per_form() {
    let _home = StateHome::new().await;
    let mut f = Fixture::api(&beans());
    f.open_form().await;
    let before = f.requests().len();

    f.show(AMBER).await;
    let listed = f.requests()[before..].to_vec();
    assert_eq!(listed[0].path, "/vault/Beans/archive/");
    assert_eq!(listed.len(), 4, "one listing and three reads: {listed:?}");
    assert!(listed.iter().all(|r| r.method == "GET"));

    // Hide, show, close the dropdown and open it again: no request.
    f.press(ctrl('e'));
    assert_eq!(f.press(ctrl('e')), FormAction::None);
    assert!(f.shown());
    f.press(key(KeyCode::Esc));
    assert!(!f.form().dropdown_open);
    f.press(key(KeyCode::Enter));
    assert!(f.form().dropdown_open);
    assert!(
        !f.shown(),
        "a new dropdown opens with on-shelf options only"
    );
    assert_eq!(f.press(ctrl('e')), FormAction::None);
    assert!(f.shown());
    assert_eq!(f.requests().len(), before + 4);

    // A new form lists again.
    f.open_form().await;
    f.dropdown(0, AMBER);
    assert!(matches!(
        f.press(ctrl('e')),
        FormAction::Shelf(ShelfAction::ListArchived { .. })
    ));
}

// ─── What the list shows ─────────────────────────────────────────────────────

#[tokio::test]
async fn archived_options_follow_the_on_shelf_ones_with_their_dates() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&beans());
    f.open_form().await;
    f.show(AMBER).await;

    // The on-shelf rows carry their age hints (step 7a), in the column the
    // archived dates use.
    let rows = f.box_rows(80, 24, " Options ");
    assert_eq!(
        rows,
        [
            format!("▸ {AMBER} 282d"),
            format!("{BLUE} 282d"),
            format!("{CEDAR} 282d"),
            format!("{JUNIPER} 2026-05-12"),
            format!("{HARBOUR} 2026-04-01"),
            format!("{KESTREL} —"),
        ]
    );
    // The on-shelf options and the cache are as they were.
    assert_eq!(f.options("bean"), [AMBER, BLUE, CEDAR]);
}

#[tokio::test]
async fn a_name_also_on_the_shelf_shows_once_in_the_on_shelf_part() {
    let _home = StateHome::new().await;
    let mut files = beans();
    files.push((archive_path("blue door"), archived_on(Some("2026-06-01"))));
    let mut f = Fixture::fs(&files);
    f.open_form().await;
    f.show(AMBER).await;
    assert_eq!(f.listed().unwrap().len(), 4, "the listing holds it");
    assert_eq!(f.archived(), LISTED, "the dropdown doesn't");
    let shown = f.options_box(80, 24);
    assert_eq!(
        shown.to_lowercase().matches("blue door").count(),
        1,
        "{shown}"
    );
}

#[tokio::test]
async fn a_search_filters_the_archived_options_too() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&beans());
    f.open_form().await;
    f.dropdown(0, AMBER);
    f.type_text("ar");
    f.show(AMBER).await;
    assert_eq!(f.archived(), [HARBOUR]);
    let shown = f.options_box(80, 24);
    assert!(shown.contains(&format!("{HARBOUR} 2026-04-01")), "{shown}");
    assert!(!shown.contains(JUNIPER), "{shown}");

    // A search that no option of either kind holds keeps the "+ Create" box.
    f.type_text("zzz");
    let screen = f.render(80, 24);
    assert!(screen.contains("Create \"arzzz\""), "{screen}");
}

#[tokio::test]
async fn an_empty_or_missing_archive_folder_says_there_are_no_archived_options() {
    let _home = StateHome::new().await;
    let shelf: Vec<(String, String)> = [AMBER, BLUE]
        .iter()
        .map(|n| (shelf_path(n), on_shelf()))
        .collect();
    for api in [false, true] {
        let mut f = if api {
            Fixture::api(&shelf)
        } else {
            Fixture::fs(&shelf)
        };
        f.open_form().await;
        f.show(AMBER).await;
        assert_eq!(f.status(), None);
        let shown = f.options_box(80, 24);
        assert!(shown.ends_with(&format!("| {NO_ARCHIVED}")), "{shown}");
    }

    // With archived options that a search hides.
    let mut f = Fixture::fs(&beans());
    f.open_form().await;
    f.dropdown(0, AMBER);
    f.type_text("amb");
    f.show(AMBER).await;
    let shown = f.options_box(80, 24);
    assert_eq!(shown, format!("▸ {AMBER} 282d | {NO_ARCHIVED_MATCH}"));
}

#[tokio::test]
async fn a_failed_listing_shows_nothing_and_says_why() {
    let _home = StateHome::new().await;
    let mut f = Fixture::new(
        &beans(),
        Some(|root| {
            Obsidian::over(root, |r| {
                (r.path == "/vault/Beans/archive/").then_some(Reply::Status(500))
            })
        }),
    );
    f.open_form().await;
    f.dropdown(0, AMBER);
    let action = f.press(ctrl('e'));
    f.run(action).await;

    assert!(!f.shown());
    assert!(
        f.listed().is_none(),
        "nothing kept, so the next press retries"
    );
    let status = f.status().expect("the error is on the status line");
    assert!(
        status.starts_with("couldn't list the archived options for bean: "),
        "{status}"
    );
    assert!(status.contains("500"), "{status}");

    // The form still works, and the next press asks again.
    f.press(key(KeyCode::Down));
    assert_eq!(f.value("bean"), BLUE);
    assert!(matches!(
        f.press(ctrl('e')),
        FormAction::Shelf(ShelfAction::ListArchived { .. })
    ));
}

fn listing_fails(root: &Path) -> Obsidian {
    Obsidian::over(root, |r| {
        (r.path == "/vault/Beans/").then_some(Reply::Status(500))
    })
}

#[tokio::test]
async fn ctrl_e_on_options_from_the_cache_or_nothing_says_the_vault_is_unavailable() {
    let _home = StateHome::new().await;
    for cached in [true, false] {
        let mut f = Fixture::new(&beans(), Some(listing_fails));
        if cached {
            f.cache
                .set("Beans", vec![AMBER.to_string(), BLUE.to_string()]);
        }
        f.open_form().await;
        let before = f.requests().len();
        f.dropdown(0, if cached { AMBER } else { "" });

        assert_eq!(f.press(ctrl('e')), FormAction::None);
        assert!(!f.shown());
        assert_eq!(f.status(), Some(ARCHIVED_UNAVAILABLE));
        assert_eq!(f.requests().len(), before, "no request");
    }
}

// ─── The cache stays on-shelf only ───────────────────────────────────────────

#[tokio::test]
async fn archived_names_stay_out_of_the_cache_and_the_inline_cycle() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&beans());
    f.open_form().await;
    f.show(CEDAR).await;
    f.press(key(KeyCode::Down));
    assert_eq!(f.value("bean"), JUNIPER);
    f.press(key(KeyCode::Esc));
    f.cache.save().unwrap();

    let saved = std::fs::read_to_string(f._state.path().join("cache.json")).unwrap();
    for name in LISTED {
        assert!(!saved.contains(name), "{name} in {saved}");
    }
    assert_eq!(f.cache.get("Beans").unwrap(), [AMBER, BLUE, CEDAR]);
    assert_eq!(f.options("bean"), [AMBER, BLUE, CEDAR]);

    // `Left` and `Right` with the dropdown closed.
    assert!(!f.form().dropdown_open);
    for code in [KeyCode::Right, KeyCode::Left] {
        for _ in 0..8 {
            f.press(key(code));
            assert!(
                [AMBER, BLUE, CEDAR].contains(&f.value("bean")),
                "{}",
                f.value("bean")
            );
        }
    }
}

// ─── Up and Down ─────────────────────────────────────────────────────────────

#[tokio::test]
async fn up_and_down_move_through_both_parts_and_wrap() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&beans());
    f.open_form().await;
    f.show(CEDAR).await;

    let mut seen = Vec::new();
    for _ in 0..4 {
        f.press(key(KeyCode::Down));
        seen.push(f.value("bean").to_string());
    }
    assert_eq!(seen, [JUNIPER, HARBOUR, KESTREL, AMBER]);
    f.press(key(KeyCode::Up));
    assert_eq!(f.value("bean"), KESTREL);

    // The highlight shows on screen, dated.
    let shown = f.options_box(80, 24);
    assert!(shown.contains(&format!("▸ {KESTREL} —")), "{shown}");
}

// ─── Leaving without Enter ───────────────────────────────────────────────────

/// `bean` on `CEDAR` with the archived options shown, then `Down` twice, onto
/// `HARBOUR`.
async fn on_an_archived_option() -> Fixture {
    let mut f = Fixture::fs(&beans());
    f.open_form().await;
    f.show(CEDAR).await;
    f.press(key(KeyCode::Down));
    f.press(key(KeyCode::Down));
    assert_eq!(f.value("bean"), HARBOUR);
    f
}

#[tokio::test]
async fn esc_puts_the_value_back() {
    let _home = StateHome::new().await;
    let mut f = on_an_archived_option().await;
    f.press(key(KeyCode::Esc));
    assert!(!f.form().dropdown_open);
    assert_eq!(f.value("bean"), CEDAR);
}

#[tokio::test]
async fn tab_puts_the_value_back() {
    let _home = StateHome::new().await;
    let mut f = on_an_archived_option().await;
    f.press(key(KeyCode::Tab));
    assert_eq!(f.form().active_field, 2);
    assert_eq!(f.value("bean"), CEDAR);
}

#[tokio::test]
async fn shift_tab_puts_the_value_back() {
    let _home = StateHome::new().await;
    let mut f = on_an_archived_option().await;
    f.press(key(KeyCode::BackTab));
    assert_eq!(f.form().active_field, 0);
    assert_eq!(f.value("bean"), CEDAR);
}

#[tokio::test]
async fn ctrl_e_hiding_the_list_puts_the_value_back() {
    let _home = StateHome::new().await;
    let mut f = on_an_archived_option().await;
    f.press(ctrl('e'));
    assert!(f.form().dropdown_open);
    assert!(!f.shown());
    assert_eq!(f.value("bean"), CEDAR);
}

#[tokio::test]
async fn moving_back_to_the_shelf_keeps_the_on_shelf_value() {
    let _home = StateHome::new().await;
    let mut f = on_an_archived_option().await;
    f.press(key(KeyCode::Up));
    f.press(key(KeyCode::Up));
    f.press(key(KeyCode::Up));
    assert_eq!(f.value("bean"), BLUE);
    f.press(key(KeyCode::Esc));
    assert_eq!(f.value("bean"), BLUE);
}

#[tokio::test]
async fn an_archived_name_from_an_earlier_use_once_stays() {
    let _home = StateHome::new().await;
    let mut f = on_an_archived_option().await;
    f.press(key(KeyCode::Enter));
    f.press(key(KeyCode::Char('o')));
    assert_eq!(f.value("bean"), HARBOUR);
    assert!(!f.form().dropdown_open);

    // Open the dropdown again and show the list: the highlight is on it.
    f.press(key(KeyCode::Enter));
    assert!(f.form().dropdown_open);
    assert!(!f.shown());
    f.press(ctrl('e'));
    assert!(f.shown());
    f.press(key(KeyCode::Esc));
    assert_eq!(f.value("bean"), HARBOUR);

    // Moving to another archived option and leaving gives it back too.
    f.press(key(KeyCode::Enter));
    f.press(ctrl('e'));
    f.press(key(KeyCode::Down));
    assert_eq!(f.value("bean"), KESTREL);
    f.press(key(KeyCode::Tab));
    assert_eq!(f.value("bean"), HARBOUR);
}

/// From `HARBOUR` (`CEDAR` before), type `zzz`, which nothing matches, and
/// press `Enter`. The archive check finds no `zzz` and goes on as the loop
/// does: the sub-form when `sub_form` is set, or else the typed text.
async fn novel_from_an_archived_option(sub_form: bool) -> Fixture {
    let mut f = on_an_archived_option().await;
    f.type_text("zzz");
    assert_eq!(
        f.press(key(KeyCode::Enter)),
        FormAction::CheckArchived {
            field_name: "bean".to_string(),
            value: "zzz".to_string(),
            sub_form: true,
        }
    );
    pour::tui::handle_check_archived(&mut f.app, "bean", "zzz", sub_form).await;
    assert!(!f.form().dropdown_open);
    f
}

#[tokio::test]
async fn esc_on_the_sub_form_opened_from_an_archived_option_puts_the_value_back() {
    let _home = StateHome::new().await;
    let mut f = novel_from_an_archived_option(true).await;
    assert!(f.form().sub_form.is_some());
    assert_eq!(f.value("bean"), CEDAR, "the field behind the sub-form");

    f.press(key(KeyCode::Esc));
    assert!(f.form().sub_form.is_none());
    assert_eq!(f.value("bean"), CEDAR);

    // Submit logs Cedar Row, with no use once of the option browsed past.
    pour::tui::handle_submit(&mut f.app, &mut f.cache).await;
    let summary = f.app.summary_state.as_ref().expect("the summary is shown");
    assert!(
        !summary.message.contains(&use_once_message(HARBOUR)),
        "{}",
        summary.message
    );
    let capture = f.snapshot().remove("Brews/brew.md").expect("the capture");
    assert!(capture.contains(CEDAR), "{capture}");
    assert!(!capture.contains(HARBOUR), "{capture}");
}

#[tokio::test]
async fn enter_on_an_on_shelf_match_from_an_archived_option_is_a_pick() {
    let _home = StateHome::new().await;
    let mut f = on_an_archived_option().await;
    f.type_text("amb");
    f.press(key(KeyCode::Enter));
    assert!(!f.form().dropdown_open);
    assert_eq!(f.value("bean"), AMBER);
    f.press(key(KeyCode::Tab));
    assert_eq!(f.value("bean"), AMBER);
}

#[tokio::test]
async fn a_typed_novel_value_is_a_pick_and_stays() {
    let _home = StateHome::new().await;
    let mut f = novel_from_an_archived_option(false).await;
    assert!(f.form().sub_form.is_none());
    assert_eq!(f.value("bean"), "zzz");
    f.press(key(KeyCode::Tab));
    assert_eq!(f.value("bean"), "zzz");
}

/// Give `brew` `preset_axes = [axis]` and one preset, `Daily`, holding
/// `values`, and mark `bean` `preset_exclude` when `exclude` is set. Call
/// before `open_form`.
fn with_preset(f: &mut Fixture, axis: &str, exclude: bool, values: &[(&str, &str)]) {
    let module = f.app.config.modules.get_mut("brew").unwrap();
    module.preset_axes = vec![axis.to_string()];
    module.fields[0].preset_exclude = exclude.then_some(true);
    f.app.presets.set(
        "brew",
        PresetEntry {
            name: "Daily".to_string(),
            description: None,
            values: values
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
        },
    );
}

/// `bean` on `CEDAR`, then the archived options shown and `Down` twice onto
/// `HARBOUR`, then `Ctrl+P` and `Enter` until the picker applies a preset.
async fn preset_from_an_archived_option(f: &mut Fixture) {
    f.open_form().await;
    f.show(CEDAR).await;
    f.press(key(KeyCode::Down));
    f.press(key(KeyCode::Down));
    assert_eq!(f.value("bean"), HARBOUR);
    f.press(ctrl('p'));
    assert!(f.form().preset_picker.is_some());
    for _ in 0..5 {
        if f.form().preset_picker.is_none() {
            break;
        }
        f.press(key(KeyCode::Enter));
    }
    assert!(f.form().preset_picker.is_none(), "the picker applied Daily");
    assert_eq!(f.form().selected_preset_name.as_deref(), Some("Daily"));
    assert!(!f.form().dropdown_open);
}

#[tokio::test]
async fn a_preset_that_skips_an_excluded_field_puts_its_value_back() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&beans());
    with_preset(&mut f, "note", true, &[("note", "slow")]);
    preset_from_an_archived_option(&mut f).await;
    assert_eq!(f.value("note"), "slow");
    assert_eq!(f.value("bean"), CEDAR);
}

#[tokio::test]
async fn a_preset_that_sets_the_field_is_a_pick() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&beans());
    with_preset(&mut f, "note", false, &[("note", "slow"), ("bean", BLUE)]);
    preset_from_an_archived_option(&mut f).await;
    assert_eq!(f.value("bean"), BLUE);
    f.press(key(KeyCode::Down));
    assert_eq!(f.value("bean"), BLUE);
}

#[tokio::test]
async fn ctrl_s_on_an_archived_option_saves_the_value_before_it() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&beans());
    with_preset(&mut f, "bean", false, &[]);
    f.open_form().await;
    f.show(CEDAR).await;
    f.press(key(KeyCode::Down));
    f.press(key(KeyCode::Down));
    assert_eq!(f.value("bean"), HARBOUR);

    f.press(ctrl('s'));
    let overlay = f.form().preset_overlay.as_ref().expect("the save dialog");
    assert_eq!(overlay.name_buffer, CEDAR, "the suggested name");
    let FormAction::SavePreset { values, .. } = f.press(key(KeyCode::Enter)) else {
        panic!("expected SavePreset");
    };
    assert_eq!(values.get("bean").map(String::as_str), Some(CEDAR));

    // The dropdown is still open on Harbour, and Esc still puts Cedar back.
    assert!(f.shown());
    assert_eq!(f.value("bean"), HARBOUR);
    f.press(key(KeyCode::Esc));
    assert_eq!(f.value("bean"), CEDAR);
}

// ─── Ctrl+D on an archived option ────────────────────────────────────────────

#[tokio::test]
async fn ctrl_d_does_nothing_on_an_archived_option_and_its_hint_hides() {
    let _home = StateHome::new().await;
    let mut f = on_an_archived_option().await;
    let before = f.snapshot();
    assert_eq!(f.press(ctrl('d')), FormAction::None);
    assert!(f.prompt().is_none());
    assert_eq!(f.snapshot(), before);
    let footer = f.footer(80);
    assert!(!footer.contains("^D"), "{footer}");
    assert!(footer.contains("^E hide archived"), "{footer}");
}

// ─── Enter on an archived option ─────────────────────────────────────────────

#[tokio::test]
async fn enter_on_a_highlighted_archived_option_opens_the_d7_prompt() {
    let _home = StateHome::new().await;
    let mut f = Fixture::api(&beans());
    f.open_form().await;
    f.show(CEDAR).await;
    f.press(key(KeyCode::Down));
    let before = f.requests().len();
    let vault = f.snapshot();

    assert_eq!(f.press(key(KeyCode::Enter)), FormAction::None);
    assert_eq!(f.d7(), JUNIPER);
    assert_eq!(f.requests().len(), before, "no request");
    assert_eq!(f.value("bean"), JUNIPER);
    assert!(f.form().dropdown_open);
    assert_eq!(f.snapshot(), vault);
}

#[tokio::test]
async fn enter_with_search_text_opens_the_d7_prompt_when_it_would_take_an_archived_option() {
    let _home = StateHome::new().await;
    let mut f = Fixture::api(&beans());
    f.open_form().await;
    f.dropdown(0, AMBER);
    f.show(AMBER).await;
    f.type_text("jun");
    let before = f.requests().len();

    // No on-shelf option holds `jun`, so Enter would take Juniper Lane.
    assert_eq!(f.press(key(KeyCode::Enter)), FormAction::None);
    assert_eq!(f.d7(), JUNIPER);
    assert_eq!(f.requests().len(), before, "no request");
    assert_eq!(f.search("bean"), Some("jun"), "the search is kept");

    // With an on-shelf match, Enter takes it, as before.
    f.press(key(KeyCode::Esc));
    f.press(key(KeyCode::Esc));
    assert_eq!(f.search("bean"), Some(""));
    assert!(f.shown());
    f.type_text("r");
    assert_eq!(f.press(key(KeyCode::Enter)), FormAction::None);
    assert!(f.prompt().is_none());
    assert_eq!(f.value("bean"), AMBER);
}

#[tokio::test]
async fn esc_on_the_d7_prompt_keeps_the_archived_option_highlighted() {
    let _home = StateHome::new().await;
    let mut f = on_an_archived_option().await;
    f.press(key(KeyCode::Enter));
    f.press(key(KeyCode::Esc));
    assert!(f.prompt().is_none());
    assert!(f.form().dropdown_open);
    assert!(f.shown());
    assert_eq!(f.value("bean"), HARBOUR);
    let shown = f.options_box(80, 24);
    assert!(
        shown.contains(&format!("▸ {HARBOUR} 2026-04-01")),
        "{shown}"
    );
}

#[tokio::test]
async fn o_on_the_d7_prompt_uses_the_option_once_and_writes_nothing() {
    let _home = StateHome::new().await;
    let mut f = on_an_archived_option().await;
    let before = f.snapshot();
    f.press(key(KeyCode::Enter));
    f.press(key(KeyCode::Char('o')));
    assert!(f.prompt().is_none());
    assert_eq!(f.value("bean"), HARBOUR);
    assert!(!f.form().dropdown_open);
    assert_eq!(f.status(), None);
    assert_eq!(f.snapshot(), before);
    assert_eq!(f.options("bean"), [AMBER, BLUE, CEDAR]);
}

#[tokio::test]
async fn r_on_the_d7_prompt_in_a_small_terminal_writes_nothing() {
    let _home = StateHome::new().await;
    let mut f = on_an_archived_option().await;
    let before = f.snapshot();
    f.press(key(KeyCode::Enter));
    if let Some(ShelfPrompt::Archived(p)) = f.form_mut().shelf_prompt.as_mut() {
        p.fits = false;
    }
    assert_eq!(f.press(key(KeyCode::Char('r'))), FormAction::None);
    match f.prompt() {
        Some(ShelfPrompt::Archived(p)) => assert_eq!(p.error, Some(too_small())),
        other => panic!("{other:?}"),
    }
    assert_eq!(f.snapshot(), before);
}

/// Move to the overlay's `[ restock ]` button and press Enter.
fn confirm(f: &mut Fixture) -> FormAction {
    let rows = |f: &Fixture| match f.prompt() {
        Some(ShelfPrompt::Restock(o)) => (o.form.active_field, o.rows.len()),
        other => panic!("expected the restock overlay, got {other:?}"),
    };
    while rows(f).0 < rows(f).1 {
        f.press(key(KeyCode::Down));
    }
    f.press(key(KeyCode::Enter))
}

#[tokio::test]
async fn a_restock_from_the_list_puts_the_name_on_the_shelf() {
    let _home = StateHome::new().await;
    for api in [false, true] {
        let mut f = if api {
            Fixture::api(&beans())
        } else {
            Fixture::fs(&beans())
        };
        f.open_form().await;
        f.show(CEDAR).await;
        f.press(key(KeyCode::Down));
        f.press(key(KeyCode::Enter));
        let action = f.press(key(KeyCode::Char('r')));
        assert_eq!(
            action,
            FormAction::Shelf(ShelfAction::OpenRestock {
                field_name: "bean".to_string(),
                name: JUNIPER.to_string(),
            })
        );
        f.run(action).await;
        let action = confirm(&mut f);
        f.run(action).await;

        assert!(f.prompt().is_none(), "{:?}", f.status());
        assert_eq!(f.value("bean"), JUNIPER);
        assert!(!f.form().dropdown_open);
        assert!(f.options("bean").contains(&JUNIPER.to_string()));
        assert!(f.vault.path().join(shelf_path(JUNIPER)).exists());
        assert!(
            !f.listed().unwrap().iter().any(|o| o.name == JUNIPER),
            "it left the archived list"
        );

        // Open the dropdown again and show the list: it isn't there, and
        // wouldn't be even if a lagging listing still held it.
        let before = f.obsidian.as_ref().map(|o| o.requests().len());
        f.press(key(KeyCode::Enter));
        assert_eq!(f.value("bean"), JUNIPER, "the restock was a pick");
        assert_eq!(f.press(ctrl('e')), FormAction::None);
        assert_eq!(f.archived(), [HARBOUR, KESTREL]);
        f.form_mut().archived.lists.get_mut("bean").unwrap().insert(
            0,
            ArchivedOption {
                name: JUNIPER.to_string(),
                removed: Some("2026-05-12".to_string()),
            },
        );
        assert_eq!(f.archived(), [HARBOUR, KESTREL]);
        assert_eq!(f.obsidian.as_ref().map(|o| o.requests().len()), before);
    }
}

#[tokio::test]
async fn a_refused_restock_leaves_both_lists_as_they_were() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&beans());
    f.open_form().await;
    f.show(CEDAR).await;
    f.press(key(KeyCode::Down));
    f.press(key(KeyCode::Enter));
    let action = f.press(key(KeyCode::Char('r')));
    f.run(action).await;
    // A copy turns up on the shelf while the overlay is open.
    std::fs::write(f.vault.path().join(shelf_path(JUNIPER)), on_shelf()).unwrap();
    let listed = f.listed().cloned();
    let action = confirm(&mut f);
    f.run(action).await;

    assert!(f.status().is_some(), "the refusal is on the status line");
    assert_eq!(f.listed().cloned(), listed);
    assert_eq!(f.options("bean"), [AMBER, BLUE, CEDAR]);
}

// ─── Archiving with the list loaded ──────────────────────────────────────────

#[tokio::test]
async fn an_archive_with_the_list_loaded_adds_the_option_dated_and_sorted() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&beans());
    f.open_form().await;
    f.show(CEDAR).await;
    f.press(ctrl('d'));
    for _ in 0..10 {
        f.press(key(KeyCode::Backspace));
    }
    f.type_text("2026-04-15");
    let action = f.press(key(KeyCode::Enter));
    f.run(action).await;

    assert!(f.prompt().is_none(), "{:?}", f.status());
    assert_eq!(f.options("bean"), [AMBER, BLUE]);
    assert_eq!(f.value("bean"), BLUE, "the highlight stays on the shelf");
    let names: Vec<_> = f
        .listed()
        .unwrap()
        .iter()
        .map(|o| o.name.as_str())
        .collect();
    assert_eq!(names, [JUNIPER, CEDAR, HARBOUR, KESTREL]);
    assert_eq!(
        f.listed().unwrap()[1].removed.as_deref(),
        Some("2026-04-15")
    );
    assert_eq!(f.archived(), [JUNIPER, CEDAR, HARBOUR, KESTREL]);
}

#[tokio::test]
async fn archiving_the_last_on_shelf_option_never_highlights_an_archived_one() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&[
        (shelf_path(AMBER), on_shelf()),
        (archive_path(HARBOUR), archived_on(Some("2026-04-01"))),
    ]);
    f.open_form().await;
    f.show(AMBER).await;
    f.press(ctrl('d'));
    let action = f.press(key(KeyCode::Enter));
    f.run(action).await;
    assert_eq!(f.value("bean"), "");
    assert_eq!(f.archived(), [AMBER, HARBOUR]);
}

// ─── Submit ──────────────────────────────────────────────────────────────────

#[tokio::test]
async fn submit_links_an_archived_option_picked_from_the_list_as_a_use_once() {
    let _home = StateHome::new().await;
    let mut f = on_an_archived_option().await;
    f.press(key(KeyCode::Enter));
    f.press(key(KeyCode::Char('o')));
    let before = f.snapshot();

    pour::tui::handle_submit(&mut f.app, &mut f.cache).await;
    let summary = f.app.summary_state.as_ref().expect("the summary is shown");
    assert!(
        summary.message.contains(&use_once_message(HARBOUR)),
        "{}",
        summary.message
    );
    let mut after = f.snapshot();
    let capture = after.remove("Brews/brew.md").expect("the capture");
    assert!(capture.contains(HARBOUR), "{capture}");
    assert_eq!(after, before, "no new note");
}

// ─── Footer ──────────────────────────────────────────────────────────────────

const FOOTER: &str = " s save  d delete  ←→ cycle  ↑↓/Tab navigate  Enter interact  Esc clear/back";

#[tokio::test]
async fn the_footer_shows_both_shelf_keys_at_80_columns() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&beans());
    f.open_form().await;

    f.dropdown(0, AMBER);
    let footer = f.footer(80);
    assert!(footer.contains("^D archive  ^E show archived"), "{footer}");
    assert!(!footer.contains("s save"), "{footer}");

    f.show(AMBER).await;
    let footer = f.footer(80);
    assert!(footer.contains("^D archive  ^E hide archived"), "{footer}");
}

#[tokio::test]
async fn footers_elsewhere_are_unchanged() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&beans());
    f.open_form().await;

    f.focus(0, AMBER);
    assert_eq!(f.footer(120), FOOTER, "bean, dropdown closed");
    f.dropdown(1, "");
    assert_eq!(f.footer(120), FOOTER, "grinder, dropdown open");
    f.dropdown(2, "");
    assert_eq!(f.footer(120), FOOTER, "kettle, dropdown open");
    f.form_mut().dropdown_open = false;
    f.focus(3, "");
    assert_eq!(f.footer(120), FOOTER, "a text field");
}

// ─── Drawing at other sizes ──────────────────────────────────────────────────

#[tokio::test]
async fn a_narrow_dropdown_keeps_the_names_and_drops_the_dates_first() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&beans());
    f.open_form().await;
    f.show(CEDAR).await;
    f.press(key(KeyCode::Down));
    f.press(key(KeyCode::Down));

    // 40 by 12: the box is 32 columns, and the list scrolls to the highlight.
    // The `▲` and `▼` hints sit on the box's borders (#63), so both rows keep
    // all 30 inner columns and both dates fit.
    let rows = f.box_rows(40, 12, " Options ");
    assert_eq!(
        rows,
        [
            format!("{JUNIPER} 2026-05-12"),
            format!("▸ {HARBOUR} 2026-04-01")
        ]
    );
    let (top, bottom) = f.box_borders(40, 12, " Options ");
    assert!(top.ends_with("▲┐"), "{top}");
    assert!(bottom.ends_with("▼┘"), "{bottom}");

    // 38 by 12: the box is 30 columns, too narrow for Harbour's name and
    // date, so its date goes and its name stays whole.
    let rows = f.box_rows(38, 12, " Options ");
    assert_eq!(
        rows,
        [format!("{JUNIPER} 2026-05-12"), format!("▸ {HARBOUR}")]
    );

    f.press(key(KeyCode::Down));
    let rows = f.box_rows(40, 12, " Options ");
    assert!(rows.contains(&format!("▸ {KESTREL} —")), "{rows:?}");
}

/// Whether drawing the form at `width` by `height` panics.
fn panics(f: &Fixture, width: u16, height: u16) -> bool {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f.render(width, height))).is_err()
}

/// The archived list drawn at every size up to 50 by 14, with an on-shelf
/// option and then an archived one highlighted. Nothing may panic, including
/// in a terminal a few columns wide (#73).
#[tokio::test]
async fn the_archived_list_draws_at_any_small_size() {
    let _home = StateHome::new().await;
    for value in [CEDAR, HARBOUR] {
        let mut f = Fixture::fs(&beans());
        f.open_form().await;
        f.show(CEDAR).await;
        f.form_mut()
            .field_values
            .insert("bean".to_string(), value.to_string());
        for width in 1..=50 {
            for height in 1..=14 {
                assert!(
                    !panics(&f, width, height),
                    "a panic at {width}x{height} on {value}"
                );
            }
        }
    }
}
