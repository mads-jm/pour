//! The shelf screen (`pour shelf`, dashboard `a`; option-archive spec §8.3):
//! which shelves there are, what opening one reads, the lists, the history
//! pane and the rollups, archive and restock from it over the filesystem and
//! the stand-in Obsidian, the filter line, and drawing at every size.
//!
//! Names, dates and values are invented. Every date counts to [`TODAY`].

#[path = "../common/mod.rs"]
mod common;
mod entry;
mod filter;
mod fixes;
mod flags;
mod history;
mod keys;
mod load;
#[path = "../support/obsidian.rs"]
mod obsidian;
mod operations;
mod render;

use std::collections::BTreeMap;
use std::path::Path;

use chrono::NaiveDate;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use pour::app::App;
use pour::config::Config;
use pour::data::cache::Cache;
use pour::data::field_presets::FieldPresets;
use pour::data::history::History;
use pour::data::presets::Presets;
use pour::transport::Transport;
use pour::transport::fs::FsWriter;
use pour::tui::form::shelf::ShelfPrompt;
use pour::tui::shelf_screen::load::Lists;
use pour::tui::shelf_screen::{self, OpenShelf, Origin, ScreenAction, ShelfKey};

use obsidian::Obsidian;

/// `bean` is named by three fields across two folders (`Beans` spelled two
/// ways, and `Gifts`), so it has two shelves. `tea` has one. `unused` has an
/// archive table no field names, and `grinder` has none.
pub const CONFIG: &str = r###"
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
name = "gift"
field_type = "dynamic_select"
prompt = "Gift"
source = "Gifts"
allow_create = true
create_template = "bean"

[[modules.brew.fields]]
name = "grinder"
field_type = "dynamic_select"
prompt = "Grinder"
source = "Grinders"
allow_create = true
create_template = "grinder"

[modules.cupping]
mode = "create"
path = "Cuppings/cup.md"

[[modules.cupping.fields]]
name = "sample"
field_type = "dynamic_select"
prompt = "Sample"
source = "Beans/"
allow_create = true
create_template = "bean"

[[modules.cupping.fields]]
name = "tea"
field_type = "dynamic_select"
prompt = "Tea"
source = "Teas"
allow_create = true
create_template = "tea"

[templates.bean]
path = "Beans/{{name}}.md"

[[templates.bean.fields]]
name = "roast_date"
field_type = "text"
prompt = "Roast date"
format = "date"

[[templates.bean.fields]]
name = "grams"
field_type = "number"
prompt = "Grams"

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
restock = ["roast_date", "grams", "price", "shop"]
heading = "## Bags"
labels = { grams = "g", price = "$", removed = "finished" }
keys = { count = "bags" }

[templates.tea]
path = "Teas/{{name}}.md"

[[templates.tea.fields]]
name = "origin"
field_type = "text"
prompt = "Origin"

[templates.tea.archive]
folder = "old"
restock = []

[templates.unused]
path = "Unused/{{name}}.md"

[[templates.unused.fields]]
name = "origin"
field_type = "text"
prompt = "Origin"

[templates.unused.archive]
folder = "archive"
restock = []

[templates.grinder]
path = "Grinders/{{name}}.md"

[[templates.grinder.fields]]
name = "origin"
field_type = "text"
prompt = "Origin"
"###;

/// The date every test counts to.
pub const TODAY: NaiveDate = NaiveDate::from_ymd_opt(2026, 12, 10).unwrap();
pub const TODAY_ISO: &str = "2026-12-10";

pub const AMBER: &str = "Amber Hill";
pub const BLUE: &str = "Blue Door";
pub const CEDAR: &str = "Cedar Row";
pub const HARBOUR: &str = "Harbour - El Faro";
pub const JUNIPER: &str = "Juniper";
pub const KESTREL: &str = "Kestrel";

pub const HEADER: &str =
    "| added | roast_date | g | $ | shop | finished |\n| --- | --- | --- | --- | --- | --- |\n";

/// A bean note: `keys` as frontmatter, then `rows` under `## Bags`, or no
/// log when `rows` is `None`.
pub fn note(keys: &str, rows: Option<&str>) -> String {
    let mut text = format!("---\n{keys}---\n\nNotes.\n");
    if let Some(rows) = rows {
        text.push_str(&format!("\n## Bags\n\n{HEADER}{rows}"));
    }
    text
}

pub fn shelf_path(name: &str) -> String {
    format!("Beans/{name}.md")
}

pub fn archive_path(name: &str) -> String {
    format!("Beans/archive/{name}.md")
}

/// Three on the shelf, three archived:
///
/// - Amber Hill: two rows, the last open, `last_added` 60 days ago.
/// - Blue Door: no log. Its `date` is the shelf date, 154 days ago, a
///   fallback key, and its legacy `roast_date` goes into the seed row.
/// - Cedar Row: no date key, and one open row with a blank `added`.
/// - Harbour - El Faro: archived on 2026-04-01 after one row.
/// - Juniper: archived with no log and no `last_removed`, from last year.
/// - Kestrel: three rows, the first with a blank `finished` above the last,
///   a blank `g` and a non-numeric `$`.
pub fn beans() -> Vec<(String, String)> {
    vec![
        (
            shelf_path(AMBER),
            note(
                "date: 2026-04-02\nroast_date: 2026-10-01\ngrams: 250\nprice: \"22\"\nshop: web\nstatus: shelf\nbags: 2\nlast_added: 2026-10-11\nlast_removed: 2026-04-20\n",
                Some(
                    "| 2026-04-02 |  | 340 | 18 | market | 2026-04-20 |\n| 2026-10-11 | 2026-10-01 | 250 | 22 | web |  |\n",
                ),
            ),
        ),
        (
            shelf_path(BLUE),
            note(
                "date: 2026-07-09\nroast_date: 07.01.2026\ngrams: 250\nprice: 15\n",
                None,
            ),
        ),
        (
            shelf_path(CEDAR),
            note(
                "status: shelf\nbags: 1\n",
                Some("|  |  | 200 | 9 | market |  |\n"),
            ),
        ),
        (
            archive_path(HARBOUR),
            note(
                "date: 2026-03-02\nroast_date: 2026-02-20\ngrams: 340\nprice: \"18\"\nshop: market\nstatus: archived\nbags: 1\nlast_added: 2026-03-02\nlast_removed: 2026-04-01\n",
                Some("| 2026-03-02 | 2026-02-20 | 340 | 18 | market | 2026-04-01 |\n"),
            ),
        ),
        (
            archive_path(JUNIPER),
            note("date: 2025-11-20\ngrams: 200\n", None),
        ),
        (
            archive_path(KESTREL),
            note(
                "date: 2026-01-05\nstatus: archived\nbags: 3\nlast_added: 2026-05-01\nlast_removed: 2026-06-01\n",
                Some(
                    "| 2026-01-05 |  | 250 | 12 | web |  |\n| 2026-02-01 |  |  | 14 | web | 2026-02-20 |\n| 2026-05-01 |  | 300 | n/a | web | 2026-06-01 |\n",
                ),
            ),
        ),
        (
            "Gifts/Pine Gap.md".to_string(),
            note("date: 2026-11-01\n", None),
        ),
        (
            "Teas/Sencha.md".to_string(),
            "---\ndate: 2026-11-01\n---\n".to_string(),
        ),
    ]
}

pub fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

pub fn char(c: char) -> KeyEvent {
    key(KeyCode::Char(c))
}

pub fn config() -> Config {
    Config::from_toml(CONFIG).expect("fixture config should load")
}

pub type Files = BTreeMap<String, String>;

/// A vault of `files`, the app over the filesystem or a stand-in serving
/// it, and the cache outside it. Bind a `StateHome` first.
pub struct Fixture {
    pub vault: tempfile::TempDir,
    _state: tempfile::TempDir,
    pub app: App,
    pub cache: Cache,
    pub obsidian: Option<Obsidian>,
}

impl Fixture {
    pub fn new(files: &[(String, String)], obsidian: Option<fn(&Path) -> Obsidian>) -> Self {
        let vault = tempfile::tempdir().unwrap();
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
        let app = App::new(
            config(),
            transport,
            History::load_from(state.path().join("history.json")),
            Presets::empty(),
            FieldPresets::empty(),
        );
        let cache = Cache::load_from(state.path().join("cache.json"));
        Fixture {
            vault,
            _state: state,
            app,
            cache,
            obsidian,
        }
    }

    pub fn fs(files: &[(String, String)]) -> Self {
        Self::new(files, None)
    }

    pub fn api(files: &[(String, String)]) -> Self {
        Self::new(files, Some(|root| Obsidian::over(root, |_| None)))
    }

    /// Both transports, filesystem first.
    pub fn both(files: &[(String, String)]) -> [Self; 2] {
        [Self::fs(files), Self::api(files)]
    }

    /// Start the screen as `pour shelf <args>` would.
    pub async fn start(&mut self, args: &[&str], origin: Origin) {
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        let shelves = shelf_screen::entry(&self.app.config, &args).unwrap();
        shelf_screen::enter(&mut self.app, shelves, origin, TODAY).await;
    }

    /// Open the `Beans` shelf from `pour shelf bean`'s picker.
    pub async fn open_beans(&mut self) {
        self.start(&["bean"], Origin::Cli).await;
        self.run(ScreenAction::Open(0)).await;
    }

    pub fn press(&mut self, key: KeyEvent) -> ShelfKey {
        shelf_screen::handle_key(&mut self.app, key)
    }

    pub async fn run(&mut self, action: ScreenAction) {
        shelf_screen::handle_action(&mut self.app, &mut self.cache, action, TODAY).await;
    }

    /// Press `key`, and run what it asks of the loop.
    pub async fn act(&mut self, key: KeyEvent) {
        if let ShelfKey::Run(action) = self.press(key) {
            self.run(action).await;
        }
    }

    pub fn open(&self) -> &OpenShelf {
        self.app.shelf.as_ref().unwrap().open.as_ref().unwrap()
    }

    pub fn lists(&self) -> &Lists {
        self.open().view.as_ref().expect("both folders listed")
    }

    /// The on-shelf names, then the archived ones, as listed.
    pub fn names(&self) -> (Vec<String>, Vec<String>) {
        let names =
            |notes: &[shelf_screen::load::Note]| notes.iter().map(|n| n.name.clone()).collect();
        (names(&self.lists().on_shelf), names(&self.lists().archived))
    }

    pub fn highlighted(&self) -> String {
        self.lists()
            .get(self.open().selected)
            .unwrap()
            .0
            .name
            .clone()
    }

    /// Move the highlight onto `name`.
    pub fn select(&mut self, name: &str) {
        let at = (0..self.lists().len())
            .find(|&i| self.lists().get(i).unwrap().0.name == name)
            .unwrap_or_else(|| panic!("{name} isn't listed"));
        while self.open().selected > at {
            self.press(key(KeyCode::Up));
        }
        while self.open().selected < at {
            self.press(key(KeyCode::Down));
        }
    }

    pub fn prompt(&self) -> Option<&ShelfPrompt> {
        self.open().prompt.as_ref()
    }

    /// `r` on `name`, then the overlay's `[ restock ]` with what it holds.
    pub async fn restock(&mut self, name: &str) {
        self.select(name);
        self.act(char('r')).await;
        let Some(ShelfPrompt::Restock(overlay)) = self
            .app
            .shelf
            .as_mut()
            .unwrap()
            .open
            .as_mut()
            .unwrap()
            .prompt
            .as_mut()
        else {
            panic!("no restock overlay for {name}");
        };
        overlay.form.active_field = overlay.rows.len();
        self.act(key(KeyCode::Enter)).await;
    }

    /// `a` on `name`, then `Enter` on the date it holds.
    pub async fn archive(&mut self, name: &str) {
        self.select(name);
        self.act(char('a')).await;
        assert!(self.prompt().is_some(), "no date prompt for {name}");
        self.act(key(KeyCode::Enter)).await;
    }

    pub fn status(&self) -> Option<String> {
        self.app.status_message.as_ref().map(|m| m.text.clone())
    }

    pub fn read(&self, path: &str) -> String {
        std::fs::read_to_string(self.vault.path().join(path))
            .unwrap_or_else(|e| panic!("{path}: {e}"))
    }

    pub fn exists(&self, path: &str) -> bool {
        self.vault.path().join(path).exists()
    }

    pub fn snapshot(&self) -> Files {
        let mut found = Files::new();
        let mut pending = vec![self.vault.path().to_path_buf()];
        while let Some(dir) = pending.pop() {
            for entry in std::fs::read_dir(&dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    pending.push(path);
                } else {
                    let relative = path.strip_prefix(self.vault.path()).unwrap();
                    found.insert(
                        relative.to_string_lossy().replace('\\', "/"),
                        std::fs::read_to_string(&path).unwrap(),
                    );
                }
            }
        }
        found
    }

    /// The paths the stand-in was asked for, in order.
    pub fn requests(&self) -> Vec<String> {
        self.obsidian
            .as_ref()
            .map(|o| {
                o.requests()
                    .into_iter()
                    .map(|r| format!("{} {}", r.method, r.path))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The screen as drawn at `width` by `height`, one string per row.
    pub fn render(&self, width: u16, height: u16) -> Vec<String> {
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, height)).unwrap();
        terminal
            .draw(|frame| shelf_screen::render(&self.app, frame))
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

    /// [`Fixture::render`] with each row's runs of spaces collapsed.
    pub fn text(&self, width: u16, height: u16) -> Vec<String> {
        self.render(width, height)
            .iter()
            .map(|r| r.split_whitespace().collect::<Vec<_>>().join(" "))
            .collect()
    }
}
