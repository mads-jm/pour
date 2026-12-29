//! Recent order in the TUI (option-archive spec §8.2, step 7b): a field with
//! `order = "recent"` opens with the options it last picked first, and a
//! save records its picks in `recent_options.json`.
//!
//! Recording at a fixed instant goes through `tui::recent::picks` and
//! `data::record_recent`, the two calls `handle_submit` makes. Tests that
//! drive `handle_submit` itself check names, never the time it stamps.
//! Names and notes are invented.

mod common;
#[path = "support/obsidian.rs"]
mod obsidian;

use std::collections::BTreeMap;

use chrono::{DateTime, NaiveDate, TimeZone, Utc};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use pour::app::{App, Screen};
use pour::config::Config;
use pour::data::cache::Cache;
use pour::data::field_presets::FieldPresets;
use pour::data::history::History;
use pour::data::presets::Presets;
use pour::data::recent_options::{RecentEntries, RecentOptions, load_recent, record_recent};
use pour::transport::Transport;
use pour::transport::fs::FsWriter;
use pour::tui::form::shelf::{ShelfAction, ShelfPrompt};
use pour::tui::form::{FormAction, handle_key};

use common::StateHome;
use obsidian::{Obsidian, Reply};

const CONFIG: &str = r###"
[vault]
base_path = "/tmp/vault"

[modules.brew]
mode = "create"
path = "Brews/{{note}}.md"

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
name = "note"
field_type = "text"
prompt = "Note"

[modules.plain]
mode = "create"
path = "Plain/{{title}}.md"

[[modules.plain.fields]]
name = "title"
field_type = "text"
prompt = "Title"

[[modules.plain.fields]]
name = "size"
field_type = "static_select"
prompt = "Size"
options = ["Small", "Large"]

[templates.bean]
path = "Beans/{{name}}.md"

[[templates.bean.fields]]
name = "roasted"
field_type = "text"
prompt = "Roasted"
format = "date"

[templates.bean.archive]
folder = "archive"
restock = ["roasted"]
heading = "## Bags"
"###;

const AMBER: &str = "Amber Hill";
const BLUE: &str = "Blue Door";
const CEDAR: &str = "Cedar Row";
/// Archived on 2000-01-01.
const JUNIPER: &str = "Juniper Lane";
/// Archived on 2001-01-01, so it lists ahead of Juniper.
const KESTREL: &str = "Kestrel Bay";

fn at(h: u32, m: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 10, h, m, 0).unwrap()
}

fn today() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 12, 10).unwrap()
}

fn on_shelf() -> String {
    "---\ndate: 2026-01-02\nroasted: 2026-10-10\nstatus: shelf\nstocked: 1\n---\n\n## Bags\n\n| added | roasted | removed |\n| --- | --- | --- |\n| 2026-01-02 |  |  |\n".to_string()
}

fn archived(removed: &str) -> String {
    format!(
        "---\nroasted: 2026-03-01\nstatus: archived\nstocked: 1\nlast_removed: {removed}\n---\n\n## Bags\n\n| added | roasted | removed |\n| --- | --- | --- |\n| 2026-01-02 | 2026-03-01 | 2026-03-20 |\n"
    )
}

/// Three beans on the shelf (listed Amber, Blue, Cedar), two archived, and
/// two kettles.
fn files() -> Vec<(String, String)> {
    vec![
        (format!("Beans/{AMBER}.md"), on_shelf()),
        (format!("Beans/{BLUE}.md"), on_shelf()),
        (format!("Beans/{CEDAR}.md"), on_shelf()),
        (
            format!("Beans/archive/{JUNIPER}.md"),
            archived("2000-01-01"),
        ),
        (
            format!("Beans/archive/{KESTREL}.md"),
            archived("2001-01-01"),
        ),
        ("Kettles/Copper Neck.md".into(), "---\n---\n".into()),
        ("Kettles/Steel Pour.md".into(), "---\n---\n".into()),
    ]
}

fn entries(list: &[(&str, &str)]) -> RecentEntries {
    list.iter()
        .map(|(n, t)| (n.to_string(), t.to_string()))
        .collect()
}

/// Write `recent_options.json` in the bound `StateHome`.
fn seed(recent: &[(&str, RecentEntries)]) {
    let recent: BTreeMap<_, _> = recent.iter().cloned().collect();
    let path = pour::paths::recent_options_path();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, serde_json::to_string_pretty(&recent).unwrap()).unwrap();
}

/// The option names stored for `key`, in name order.
fn recorded(key: &str) -> Vec<String> {
    load_recent()
        .get(key)
        .map(|e| e.keys().cloned().collect())
        .unwrap_or_default()
}

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

fn ctrl(c: char) -> KeyEvent {
    KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL)
}

struct Fixture {
    vault: tempfile::TempDir,
    _state: tempfile::TempDir,
    app: App,
    cache: Cache,
    obsidian: Option<Obsidian>,
}

impl Fixture {
    fn vault() -> tempfile::TempDir {
        let vault = tempfile::tempdir().unwrap();
        for (file, content) in files() {
            let path = vault.path().join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, content).unwrap();
        }
        vault
    }

    fn over_fs() -> Self {
        Self::build(Self::vault(), None)
    }

    /// Over the stand-in; `first` answers a request instead of the vault.
    fn over_api(first: impl Fn(&obsidian::Request) -> Option<Reply> + Send + 'static) -> Self {
        let vault = Self::vault();
        let obsidian = Obsidian::over(vault.path(), first);
        Self::build(vault, Some(obsidian))
    }

    fn build(vault: tempfile::TempDir, obsidian: Option<Obsidian>) -> Self {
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

    async fn open(&mut self, module: &str) {
        self.app.selected_module = self
            .app
            .module_keys
            .iter()
            .position(|k| k == module)
            .unwrap();
        self.app.form_state = self.app.init_form(module);
        self.app.screen = Screen::Form;
        pour::tui::fetch_dynamic_options(&mut self.app, module, &mut self.cache, today()).await;
    }

    fn form(&self) -> &pour::app::FormState {
        self.app.form_state.as_ref().unwrap()
    }

    fn form_mut(&mut self) -> &mut pour::app::FormState {
        self.app.form_state.as_mut().unwrap()
    }

    fn options(&self, field: &str) -> Vec<String> {
        self.form().field_options[field].clone()
    }

    fn set(&mut self, field: &str, value: &str) {
        self.form_mut()
            .field_values
            .insert(field.to_string(), value.to_string());
    }

    /// Focus `brew` field `index` (0 is `bean`), dropdown open or closed.
    fn focus(&mut self, index: usize, dropdown: bool) {
        let form = self.form_mut();
        form.active_field = index + 1; // 0 is the preset row
        form.active_config_idx = Some(index);
        form.dropdown_open = dropdown;
    }

    fn press(&mut self, key: KeyEvent) -> FormAction {
        handle_key(&mut self.app, key)
    }

    async fn run(&mut self, action: FormAction) {
        let FormAction::Shelf(action) = action else {
            panic!("expected a shelf action, got {action:?}");
        };
        pour::tui::handle_shelf_action(&mut self.app, &mut self.cache, action).await;
    }

    /// Record what a save of the open form would, at `now`.
    fn record_at(&self, now: DateTime<Utc>) {
        let form = self.form();
        let visible = form.field_values.clone();
        let picks = pour::tui::recent::picks(
            &self.app.config,
            "brew",
            &visible,
            &form.field_options,
            &form.options_tiers,
            &[],
        );
        record_recent(&picks, now).unwrap();
    }

    async fn submit(&mut self) {
        pour::tui::handle_submit(&mut self.app, &mut self.cache).await;
    }

    fn summary(&self) -> &pour::app::SummaryState {
        self.app.summary_state.as_ref().expect("summary shown")
    }

    /// The rows inside the " Options " box at 80x24, spaces collapsed.
    fn box_text(&self) -> Vec<String> {
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 24)).unwrap();
        terminal
            .draw(|frame| pour::tui::form::render(&self.app, frame))
            .unwrap();
        let buffer = terminal.backend().buffer();
        let rows: Vec<Vec<char>> = (0..24)
            .map(|y| {
                (0..80)
                    .map(|x| buffer[(x, y)].symbol().chars().next().unwrap_or(' '))
                    .collect()
            })
            .collect();
        let top = rows
            .iter()
            .position(|r| r.iter().collect::<String>().contains(" Options "))
            .expect("dropdown open");
        let left = rows[top].iter().position(|&c| c == '┌').unwrap();
        let right = rows[top].iter().rposition(|&c| c == '┐').unwrap();
        rows[top + 1..]
            .iter()
            .take_while(|r| r[left] != '└')
            .map(|r| {
                r[left + 1..right]
                    .iter()
                    .collect::<String>()
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect()
    }
}

// ─── Order at form open ──────────────────────────────────────────────────────

#[tokio::test]
async fn a_recent_static_select_opens_newest_pick_first_and_cycles_in_that_order() {
    let _home = StateHome::new().await;
    seed(&[(
        "brew.grind",
        entries(&[
            ("Medium", "2026-12-09T08:00:00Z"),
            ("Fine", "2026-12-10T08:00:00Z"),
        ]),
    )]);
    let mut f = Fixture::over_fs();
    f.open("brew").await;
    assert_eq!(f.options("grind"), ["Fine", "Medium", "Coarse"]);

    f.focus(1, true);
    f.set("grind", "Fine");
    assert_eq!(f.box_text(), ["▸ Fine", "Medium", "Coarse"]);

    f.focus(1, false);
    f.press(key(KeyCode::Right));
    assert_eq!(f.form().field_values["grind"], "Medium");
    f.press(key(KeyCode::Right));
    assert_eq!(f.form().field_values["grind"], "Coarse");
    f.press(key(KeyCode::Right));
    assert_eq!(f.form().field_values["grind"], "Fine");
    f.press(key(KeyCode::Left));
    assert_eq!(f.form().field_values["grind"], "Coarse");
}

#[tokio::test]
async fn a_recent_dynamic_select_on_an_archive_template_sorts_with_no_hint_and_no_reads() {
    let _home = StateHome::new().await;
    seed(&[(
        "brew.bean",
        entries(&[
            (CEDAR, "2026-12-09T08:00:00Z"),
            (BLUE, "2026-12-10T08:00:00Z"),
        ]),
    )]);
    let mut f = Fixture::over_api(|_| None);
    f.open("brew").await;
    assert_eq!(f.options("bean"), [BLUE, CEDAR, AMBER]);
    assert!(f.form().shelf_hints["bean"].is_empty());

    let paths: Vec<String> = f
        .obsidian
        .as_ref()
        .unwrap()
        .requests()
        .into_iter()
        .map(|r| r.path)
        .collect();
    assert_eq!(paths, ["/vault/Beans/", "/vault/Kettles/"]);

    f.focus(0, true);
    f.set("bean", BLUE);
    assert_eq!(
        f.box_text(),
        [format!("▸ {BLUE}"), CEDAR.into(), AMBER.into()]
    );
}

#[tokio::test]
async fn the_order_is_fixed_at_form_open() {
    let _home = StateHome::new().await;
    let mut f = Fixture::over_fs();
    f.open("brew").await;
    seed(&[("brew.bean", entries(&[(CEDAR, "2026-12-10T08:00:00Z")]))]);
    assert_eq!(f.options("bean"), [AMBER, BLUE, CEDAR]);
    f.open("brew").await;
    assert_eq!(f.options("bean"), [CEDAR, AMBER, BLUE]);
}

#[tokio::test]
async fn ctrl_e_on_a_recent_field_lists_archived_newest_removed_first() {
    let _home = StateHome::new().await;
    let mut f = Fixture::over_fs();
    f.open("brew").await;
    f.focus(0, true);
    f.set("bean", CEDAR);
    let action = f.press(ctrl('e'));
    f.run(action).await;
    let rows = f.box_text();
    assert_eq!(rows.len(), 5, "{rows:?}");
    assert!(rows[3].starts_with(KESTREL), "{rows:?}");
    assert!(rows[4].starts_with(JUNIPER), "{rows:?}");
}

// ─── What a save records ─────────────────────────────────────────────────────

#[tokio::test]
async fn a_save_records_each_recent_field_under_the_lists_spelling_at_one_time() {
    let _home = StateHome::new().await;
    let mut f = Fixture::over_fs();
    f.open("brew").await;
    f.set("bean", "amber hill");
    f.set("grind", "Fine");
    f.set("kettle", "Steel Pour.");
    f.record_at(at(8, 30));

    let mut expected = RecentOptions::new();
    expected.insert(
        "brew.bean".into(),
        entries(&[(AMBER, "2026-12-10T08:30:00Z")]),
    );
    expected.insert(
        "brew.grind".into(),
        entries(&[("Fine", "2026-12-10T08:30:00Z")]),
    );
    expected.insert(
        "brew.kettle".into(),
        entries(&[("Steel Pour", "2026-12-10T08:30:00Z")]),
    );
    assert_eq!(load_recent(), expected);
}

#[tokio::test]
async fn empty_values_and_hidden_fields_record_nothing() {
    let _home = StateHome::new().await;
    let mut f = Fixture::over_fs();
    f.open("brew").await;
    f.set("bean", "  ");
    f.set("grind", "Fine");
    let form = f.form();
    let mut visible = form.field_values.clone();
    // handle_submit drops a field `show_when` hides before it gets here.
    visible.remove("grind");
    let picks = pour::tui::recent::picks(
        &f.app.config,
        "brew",
        &visible,
        &form.field_options,
        &form.options_tiers,
        &[],
    );
    assert!(picks.is_empty(), "{picks:?}");
}

#[tokio::test]
async fn a_restocked_name_is_recorded() {
    let _home = StateHome::new().await;
    let mut f = Fixture::over_fs();
    f.open("brew").await;
    f.focus(0, true);
    f.set("bean", CEDAR);
    let action = f.press(ctrl('e'));
    f.run(action).await;
    f.press(key(KeyCode::Down)); // Kestrel, the newest removed
    assert_eq!(f.form().field_values["bean"], KESTREL);
    f.press(key(KeyCode::Enter));
    let action = f.press(key(KeyCode::Char('r')));
    assert!(matches!(
        action,
        FormAction::Shelf(ShelfAction::OpenRestock { .. })
    ));
    f.run(action).await;
    loop {
        let Some(ShelfPrompt::Restock(o)) = &f.form().shelf_prompt else {
            panic!("expected the restock overlay");
        };
        if o.form.active_field >= o.rows.len() {
            break;
        }
        f.press(key(KeyCode::Down));
    }
    let action = f.press(key(KeyCode::Enter));
    f.run(action).await;
    assert!(f.vault.path().join(format!("Beans/{KESTREL}.md")).exists());
    assert_eq!(f.options("bean"), [AMBER, BLUE, CEDAR, KESTREL]);

    f.record_at(at(9, 0));
    assert_eq!(recorded("brew.bean"), [KESTREL]);
}

#[tokio::test]
async fn an_archived_option_loses_its_entry_on_a_save_from_a_listing_that_answered() {
    let _home = StateHome::new().await;
    seed(&[
        (
            "brew.bean",
            entries(&[
                (JUNIPER, "2026-11-01T08:00:00Z"),
                (AMBER, "2026-11-02T08:00:00Z"),
            ]),
        ),
        (
            "brew.grind",
            entries(&[
                ("Extra Fine", "2026-11-01T08:00:00Z"),
                ("Coarse", "2026-11-02T08:00:00Z"),
            ]),
        ),
        ("gone.field", entries(&[("Old", "2026-11-01T08:00:00Z")])),
    ]);
    let mut f = Fixture::over_fs();
    f.open("brew").await;
    f.set("bean", BLUE);
    f.set("grind", "Fine");
    f.record_at(at(8, 0));
    assert_eq!(recorded("brew.bean"), [AMBER, BLUE]);
    assert_eq!(recorded("brew.grind"), ["Coarse", "Fine"]);
    assert_eq!(recorded("gone.field"), ["Old"]);
}

#[tokio::test]
async fn options_from_the_cache_tier_prune_nothing() {
    let _home = StateHome::new().await;
    seed(&[("brew.bean", entries(&[(JUNIPER, "2026-11-01T08:00:00Z")]))]);
    let mut f = Fixture::over_api(|r| r.path.ends_with('/').then_some(Reply::Status(500)));
    f.cache.set("Beans", vec![AMBER.into(), BLUE.into()]);
    f.open("brew").await;
    assert_eq!(f.options("bean"), [AMBER, BLUE]);
    f.set("bean", BLUE);
    f.record_at(at(8, 0));
    assert_eq!(recorded("brew.bean"), [BLUE, JUNIPER]);
}

#[tokio::test]
async fn a_later_stored_pick_is_not_pushed_down() {
    let _home = StateHome::new().await;
    seed(&[("brew.bean", entries(&[(BLUE, "2026-12-10T09:00:00Z")]))]);
    let mut f = Fixture::over_fs();
    f.open("brew").await;
    f.set("bean", BLUE);
    f.record_at(at(8, 0));
    assert_eq!(
        load_recent()["brew.bean"],
        entries(&[(BLUE, "2026-12-10T09:00:00Z")])
    );
}

// ─── handle_submit ───────────────────────────────────────────────────────────

#[tokio::test]
async fn a_saved_pick_tops_both_selects_at_the_next_form_open() {
    let _home = StateHome::new().await;
    let mut f = Fixture::over_fs();
    f.open("brew").await;
    assert_eq!(f.options("bean"), [AMBER, BLUE, CEDAR]);
    assert_eq!(f.options("grind"), ["Coarse", "Medium", "Fine"]);
    f.set("bean", CEDAR);
    f.set("grind", "Fine");
    f.set("note", "first");
    f.submit().await;
    assert!(f.summary().file_path.is_some(), "{}", f.summary().message);

    f.open("brew").await;
    assert_eq!(f.options("bean"), [CEDAR, AMBER, BLUE]);
    assert_eq!(f.options("grind"), ["Fine", "Coarse", "Medium"]);
}

#[tokio::test]
async fn sanitized_names_are_recorded_by_their_stem_for_a_listed_option_and_a_created_note() {
    let _home = StateHome::new().await;
    let mut f = Fixture::over_fs();
    f.open("brew").await;
    // `Amber Hill.` names the listed Amber Hill once sanitized.
    f.set("bean", "Amber Hill.");
    // A new kettle: autocreate writes `Kettles/Fog- Lot.md`.
    f.set("kettle", "Fog: Lot.");
    f.set("note", "stems");
    f.submit().await;
    assert!(f.summary().file_path.is_some(), "{}", f.summary().message);
    assert!(f.vault.path().join("Kettles/Fog- Lot.md").exists());

    assert_eq!(recorded("brew.bean"), [AMBER]);
    assert_eq!(recorded("brew.kettle"), ["Fog- Lot"]);
}

#[tokio::test]
async fn a_use_once_records_nothing() {
    let _home = StateHome::new().await;
    let mut f = Fixture::over_fs();
    f.open("brew").await;
    f.set("bean", JUNIPER);
    f.set("note", "use once");
    f.submit().await;
    let summary = f.summary();
    assert!(summary.file_path.is_some(), "{}", summary.message);
    assert!(summary.message.contains("archived"), "{}", summary.message);
    assert!(recorded("brew.bean").is_empty());
}

#[tokio::test]
async fn a_pick_another_writer_recorded_since_form_open_survives_the_save() {
    let _home = StateHome::new().await;
    let mut f = Fixture::over_fs();
    f.open("brew").await;
    // `pour serve` on this host records a kettle pick meanwhile.
    seed(&[(
        "brew.kettle",
        entries(&[("Copper Neck", "2026-12-10T07:00:00Z")]),
    )]);
    f.set("bean", BLUE);
    f.set("note", "two writers");
    f.submit().await;
    assert!(f.summary().file_path.is_some(), "{}", f.summary().message);
    assert_eq!(
        load_recent()["brew.kettle"],
        entries(&[("Copper Neck", "2026-12-10T07:00:00Z")])
    );
    assert_eq!(recorded("brew.bean"), [BLUE]);
}

#[tokio::test]
async fn a_failed_record_keeps_the_save_and_warns_in_the_summary() {
    let _home = StateHome::new().await;
    std::fs::create_dir_all(pour::paths::recent_options_path()).unwrap();
    let mut f = Fixture::over_fs();
    f.open("brew").await;
    f.set("bean", BLUE);
    f.set("note", "blocked");
    f.submit().await;
    let summary = f.summary();
    assert_eq!(summary.file_path.as_deref(), Some("Brews/blocked.md"));
    assert!(f.vault.path().join("Brews/blocked.md").exists());
    assert!(
        summary.message.starts_with("Entry saved successfully."),
        "{}",
        summary.message
    );
    assert!(
        summary
            .message
            .contains("(Warning: recent options not recorded: "),
        "{}",
        summary.message
    );
}

#[tokio::test]
async fn a_failed_write_records_nothing() {
    let _home = StateHome::new().await;
    let mut f = Fixture::over_fs();
    std::fs::create_dir_all(f.vault.path().join("Brews")).unwrap();
    std::fs::write(f.vault.path().join("Brews/taken.md"), "already here\n").unwrap();
    f.open("brew").await;
    f.set("bean", BLUE);
    f.set("note", "taken");
    f.submit().await;
    let summary = f.summary();
    assert!(summary.file_path.is_none(), "{}", summary.message);
    assert!(!pour::paths::recent_options_path().exists());
}

#[tokio::test]
async fn a_module_with_no_recent_field_never_writes_the_file() {
    let _home = StateHome::new().await;
    let mut f = Fixture::over_fs();
    f.open("plain").await;
    f.set("title", "plain");
    f.set("size", "Large");
    f.submit().await;
    assert!(f.summary().file_path.is_some(), "{}", f.summary().message);
    assert!(!pour::paths::recent_options_path().exists());
}
