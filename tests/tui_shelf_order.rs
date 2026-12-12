//! Shelf order and the age hint in the TUI dropdown (option-archive spec
//! §8.2, step 7a): an archive-enabled select lists its on-shelf options
//! oldest first, each with its age on the right, and keeps that order for
//! the rest of the form.
//!
//! The form opens as the event loop opens it, with a fixed today, over the
//! filesystem or the stand-in Obsidian. Names, dates and notes are invented.

mod common;
#[path = "support/obsidian.rs"]
mod obsidian;

use chrono::NaiveDate;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use pour::app::{App, Screen};
use pour::config::Config;
use pour::data::ShelfDate;
use pour::data::cache::Cache;
use pour::data::field_presets::FieldPresets;
use pour::data::history::History;
use pour::data::presets::Presets;
use pour::transport::Transport;
use pour::transport::fs::FsWriter;
use pour::tui::form::render::select::{NO_DATE, age_hint};
use pour::tui::form::shelf::{ShelfAction, ShelfPrompt};
use pour::tui::form::{FormAction, handle_key};

use common::StateHome;
use obsidian::Obsidian;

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
name = "bean_listed"
field_type = "dynamic_select"
prompt = "Bean, as listed"
source = "Beans"
allow_create = true
create_template = "bean"
order = "listing"

[[modules.brew.fields]]
name = "kettle"
field_type = "dynamic_select"
prompt = "Kettle"
source = "Kettles"
allow_create = true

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
order = ["roasted", "last_added", "date"]
"###;

/// The today every test opens the form on.
fn today() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 12, 9).unwrap()
}

/// Dated by `roasted`, 60 days before today.
const AMBER: &str = "Amber Hill";
/// A legacy `roasted`, so dated by `last_added`, 154 days before today.
const BLUE: &str = "Blue Door";
/// No usable date in any key.
const CEDAR: &str = "Cedar Row";
/// Archived on 2000-01-01, so an option archived with the real date in a
/// test always sorts ahead of it, whatever the clock says.
const JUNIPER: &str = "Juniper Lane";
/// Archived, with no `last_removed`.
const KESTREL: &str = "Kestrel Bay";

/// An on-shelf bean note with `lines` in its frontmatter and one open row.
fn on_shelf(lines: &str) -> String {
    format!(
        "---\n{lines}status: shelf\nstocked: 1\n---\n\n## Bags\n\n| added | roasted | removed |\n| --- | --- | --- |\n| 2026-01-02 |  |  |\n"
    )
}

/// An archived bean note, removed on `removed` if given.
fn archived(removed: Option<&str>) -> String {
    let key = removed.map_or(String::new(), |d| format!("last_removed: {d}\n"));
    format!(
        "---\nroasted: 2026-03-01\nstatus: archived\nstocked: 1\n{key}---\n\n## Bags\n\n| added | roasted | removed |\n| --- | --- | --- |\n| 2026-01-02 | 2026-03-01 | 2026-03-20 |\n"
    )
}

fn shelf_path(name: &str) -> String {
    format!("Beans/{name}.md")
}

fn archive_path(name: &str) -> String {
    format!("Beans/archive/{name}.md")
}

/// Three beans on the shelf, listed Amber, Blue, Cedar, and two archived.
fn beans() -> Vec<(String, String)> {
    vec![
        (
            shelf_path(AMBER),
            on_shelf(
                "date: 2026-01-02\nroasted: 2026-10-10  # second bag\nlast_added: 2026-10-12\n",
            ),
        ),
        (
            shelf_path(BLUE),
            on_shelf("date: 2026-01-02\nroasted: 03/05/26\nlast_added: 2026-07-08\n"),
        ),
        (
            shelf_path(CEDAR),
            on_shelf("date: 07.15.2026\nroasted: 9/11/2026\n"),
        ),
        (
            "Kettles/Steel Pour.md".to_string(),
            "---\n---\n".to_string(),
        ),
        (archive_path(JUNIPER), archived(Some("2000-01-01"))),
        (archive_path(KESTREL), archived(None)),
    ]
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
    fn new(files: &[(String, String)], api: bool) -> Self {
        let vault = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(vault.path().join("Brews")).unwrap();
        for (file, content) in files {
            let path = vault.path().join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, content).unwrap();
        }
        let obsidian = api.then(|| Obsidian::over(vault.path(), |_| None));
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

    async fn open_form(&mut self) {
        self.app.form_state = self.app.init_form("brew");
        self.app.screen = Screen::Form;
        pour::tui::fetch_dynamic_options(&mut self.app, "brew", &mut self.cache, today()).await;
    }

    fn form(&self) -> &pour::app::FormState {
        self.app.form_state.as_ref().unwrap()
    }

    fn form_mut(&mut self) -> &mut pour::app::FormState {
        self.app.form_state.as_mut().unwrap()
    }

    /// Focus field `index` (0 is `bean`) with its dropdown open on `value`.
    fn dropdown(&mut self, index: usize, value: &str) {
        let field = ["bean", "bean_listed", "kettle"][index];
        let form = self.form_mut();
        form.active_field = index + 1; // 0 is the preset row
        form.active_config_idx = Some(index);
        form.field_values
            .insert(field.to_string(), value.to_string());
        form.dropdown_open = true;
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

    /// Show `bean`'s archived options, listing them as the loop would.
    async fn show_archived(&mut self) {
        let action = self.press(ctrl('e'));
        if action != FormAction::None {
            self.run(action).await;
        }
    }

    fn options(&self, field: &str) -> Vec<String> {
        self.form()
            .field_options
            .get(field)
            .cloned()
            .unwrap_or_default()
    }

    fn render(&self, width: u16, height: u16) -> Vec<String> {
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
            .collect()
    }

    /// The rows inside the " Options " box, as drawn, border to border.
    fn box_rows(&self, width: u16, height: u16) -> Vec<String> {
        let screen = self.render(width, height);
        let rows: Vec<Vec<char>> = screen.iter().map(|l| l.chars().collect()).collect();
        let top = rows
            .iter()
            .position(|r| r.iter().collect::<String>().contains(" Options "))
            .unwrap_or_else(|| panic!("no dropdown:\n{}", screen.join("\n")));
        let left = rows[top].iter().position(|&c| c == '┌').unwrap();
        let right = rows[top].iter().rposition(|&c| c == '┐').unwrap();
        rows[top + 1..]
            .iter()
            .take_while(|r| r[left] != '└')
            .map(|r| r[left + 1..right].iter().collect())
            .collect()
    }

    /// [`Fixture::box_rows`] with each row's spaces collapsed.
    fn box_text(&self, width: u16, height: u16) -> Vec<String> {
        self.box_rows(width, height)
            .iter()
            .map(|r| r.split_whitespace().collect::<Vec<_>>().join(" "))
            .collect()
    }
}

// ─── Order and hints at form open ────────────────────────────────────────────

#[tokio::test]
async fn the_dropdown_lists_the_shelf_oldest_first_with_age_hints() {
    let _home = StateHome::new().await;
    let mut f = Fixture::new(&beans(), false);
    f.open_form().await;
    assert_eq!(f.options("bean"), [BLUE, AMBER, CEDAR]);

    f.dropdown(0, BLUE);
    assert_eq!(
        f.box_text(80, 24),
        [
            format!("▸ {BLUE} 154d~"),
            format!("{AMBER} 60d"),
            format!("{CEDAR} {NO_DATE}"),
        ]
    );
    // Each hint ends against the box's right border.
    let rows = f.box_rows(80, 24);
    for (row, hint) in rows.iter().zip(["154d~", "60d", NO_DATE]) {
        assert!(row.ends_with(hint), "{row:?}");
    }
}

#[tokio::test]
async fn the_hint_is_dimmed() {
    let _home = StateHome::new().await;
    let mut f = Fixture::new(&beans(), false);
    f.open_form().await;
    f.dropdown(0, BLUE);
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 24)).unwrap();
    terminal
        .draw(|frame| pour::tui::form::render(&f.app, frame))
        .unwrap();
    let buffer = terminal.backend().buffer();
    let (x, y) = (0..24)
        .flat_map(|y| (0..80).map(move |x| (x, y)))
        .find(|&(x, y)| buffer[(x, y)].symbol() == "~")
        .expect("the 154d~ hint");
    assert_eq!(buffer[(x, y)].fg, ratatui::style::Color::DarkGray);
}

#[tokio::test]
async fn archived_dates_line_up_with_the_age_hints() {
    let _home = StateHome::new().await;
    let mut f = Fixture::new(&beans(), false);
    f.open_form().await;
    f.dropdown(0, BLUE);
    f.show_archived().await;
    let rows = f.box_rows(80, 24);
    let expected = ["154d~", "60d", NO_DATE, "2000-01-01", NO_DATE];
    assert_eq!(rows.len(), expected.len(), "{rows:?}");
    for (row, hint) in rows.iter().zip(expected) {
        assert!(row.ends_with(hint), "{row:?} should end with {hint}");
    }
    assert!(
        rows[3].contains(JUNIPER) && rows[4].contains(KESTREL),
        "{rows:?}"
    );
}

#[tokio::test]
async fn listing_order_fields_draw_as_before() {
    let _home = StateHome::new().await;
    let mut f = Fixture::new(&beans(), false);
    f.open_form().await;
    assert_eq!(f.options("bean_listed"), [AMBER, BLUE, CEDAR]);
    f.dropdown(1, AMBER);
    assert_eq!(
        f.box_text(80, 24),
        [format!("▸ {AMBER}"), BLUE.into(), CEDAR.into()]
    );
    f.form_mut().dropdown_open = false;
    f.dropdown(2, "");
    assert_eq!(f.box_text(80, 24), ["Steel Pour"]);
}

#[tokio::test]
async fn a_narrow_dropdown_drops_the_hint_before_the_name() {
    let _home = StateHome::new().await;
    // 26 cells: with the marker it fits a 30-column box, with a hint it doesn't.
    let long = "Harbour - El Faro Lot Nine";
    let mut files = beans();
    files.push((
        shelf_path(long),
        on_shelf("date: 2026-01-02\nroasted: 2026-11-01\n"),
    ));
    let mut f = Fixture::new(&files, false);
    f.open_form().await;
    assert_eq!(f.options("bean"), [BLUE, AMBER, long, CEDAR]);

    // 40 by 12: the box is 32 columns, 30 inside, with room for two rows.
    f.dropdown(0, long);
    let rows = f.box_text(40, 12);
    assert_eq!(rows, [format!("{AMBER} 60d"), format!("▸ {long}")]);
    f.dropdown(0, CEDAR);
    assert_eq!(
        f.box_text(40, 12),
        [long.to_string(), format!("▸ {CEDAR} {NO_DATE}")]
    );
}

#[tokio::test]
async fn the_dropdown_draws_at_any_small_size() {
    let _home = StateHome::new().await;
    let mut f = Fixture::new(&beans(), false);
    f.open_form().await;
    f.dropdown(0, CEDAR);
    f.show_archived().await;
    for width in 1..=50 {
        for height in 1..=14 {
            let drawn =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f.render(width, height)));
            assert!(drawn.is_ok(), "a panic at {width}x{height}");
        }
    }
}

// ─── What it costs ───────────────────────────────────────────────────────────

#[tokio::test]
async fn only_the_shelf_order_field_reads_its_notes() {
    let _home = StateHome::new().await;
    let mut f = Fixture::new(&beans(), true);
    f.open_form().await;
    let paths: Vec<String> = f
        .obsidian
        .as_ref()
        .unwrap()
        .requests()
        .into_iter()
        .map(|r| r.path)
        .collect();
    // `bean`: its listing and one read per on-shelf note, none archived.
    // `bean_listed` and `kettle`: their listing only.
    assert_eq!(
        paths,
        [
            "/vault/Beans/",
            "/vault/Beans/Amber%20Hill.md",
            "/vault/Beans/Blue%20Door.md",
            "/vault/Beans/Cedar%20Row.md",
            "/vault/Beans/",
            "/vault/Kettles/",
        ]
    );
    assert_eq!(f.options("bean"), [BLUE, AMBER, CEDAR]);
}

// ─── In-form changes ─────────────────────────────────────────────────────────

#[tokio::test]
async fn a_restocked_option_goes_last_with_no_hint() {
    let _home = StateHome::new().await;
    let mut f = Fixture::new(&beans(), false);
    f.open_form().await;
    f.dropdown(0, CEDAR);
    f.show_archived().await;
    f.press(key(KeyCode::Down));
    assert_eq!(f.form().field_values["bean"], JUNIPER);
    restock_highlighted(&mut f).await;
    assert!(f.vault.path().join(shelf_path(JUNIPER)).exists());

    assert_eq!(f.options("bean"), [BLUE, AMBER, CEDAR, JUNIPER]);
    assert!(!f.form().shelf_hints["bean"].contains_key(JUNIPER));
    f.dropdown(0, JUNIPER);
    let rows = f.box_text(80, 24);
    assert_eq!(rows[3], format!("▸ {JUNIPER}"), "{rows:?}");
    assert_eq!(rows[0], format!("{BLUE} 154d~"), "the order isn't redone");
}

/// Restock the archived option the highlight is on, through the D7 prompt
/// and the restock overlay.
async fn restock_highlighted(f: &mut Fixture) {
    f.press(key(KeyCode::Enter));
    let action = f.press(key(KeyCode::Char('r')));
    assert!(matches!(
        action,
        FormAction::Shelf(ShelfAction::OpenRestock { .. })
    ));
    f.run(action).await;
    // Move to the overlay's `[ restock ]` button and confirm.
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
}

/// Archive the option the open dropdown's highlight is on, with today's
/// date as the prompt holds it.
async fn archive_highlighted(f: &mut Fixture) {
    let action = f.press(ctrl('d'));
    let action = match action {
        FormAction::None => f.press(key(KeyCode::Enter)),
        other => other,
    };
    f.run(action).await;
}

#[tokio::test]
async fn an_option_archived_and_restocked_in_one_form_loses_its_hint() {
    let _home = StateHome::new().await;
    let mut f = Fixture::new(&beans(), false);
    f.open_form().await;
    f.dropdown(0, AMBER);
    archive_highlighted(&mut f).await;
    assert_eq!(f.options("bean"), [BLUE, CEDAR]);

    f.dropdown(0, CEDAR);
    f.show_archived().await;
    f.press(key(KeyCode::Down));
    assert_eq!(
        f.form().field_values["bean"],
        AMBER,
        "newest archived first"
    );
    restock_highlighted(&mut f).await;
    assert!(f.vault.path().join(shelf_path(AMBER)).exists());

    assert_eq!(f.options("bean"), [BLUE, CEDAR, AMBER]);
    f.dropdown(0, AMBER);
    let rows = f.box_text(80, 24);
    assert_eq!(rows[2], format!("▸ {AMBER}"), "no stale 60d: {rows:?}");
}

#[tokio::test]
async fn an_archived_option_leaves_the_list_and_the_rest_keep_their_order() {
    let _home = StateHome::new().await;
    let mut f = Fixture::new(&beans(), false);
    f.open_form().await;
    f.dropdown(0, AMBER);
    archive_highlighted(&mut f).await;
    assert!(f.vault.path().join(archive_path(AMBER)).exists());
    assert_eq!(f.options("bean"), [BLUE, CEDAR]);
    assert_eq!(f.form().field_values["bean"], CEDAR);
    assert_eq!(
        f.box_text(80, 24),
        [format!("{BLUE} 154d~"), format!("▸ {CEDAR} {NO_DATE}")]
    );
}

// ─── The hint's text ─────────────────────────────────────────────────────────

#[test]
fn age_hints_count_whole_days_and_mark_a_fallback_key() {
    let on = |s: &str, fallback| {
        Some(ShelfDate {
            date: NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap(),
            fallback,
        })
    };
    assert_eq!(age_hint(on("2026-10-10", false), today()), "60d");
    assert_eq!(age_hint(on("2026-07-08", true), today()), "154d~");
    assert_eq!(age_hint(on("2026-12-09", false), today()), "0d");
    assert_eq!(age_hint(None, today()), NO_DATE);
    // A date after today shows 0, never a negative number.
    assert_eq!(age_hint(on("2027-01-09", false), today()), "0d");
    assert_eq!(age_hint(on("2027-01-09", true), today()), "0d~");
}
