use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use pour::app::App;
use pour::config::Config;
use pour::data::field_presets::FieldPresets;
use pour::data::history::History;
use pour::data::presets::Presets;
use pour::transport::Transport;
use pour::transport::fs::FsWriter;
use pour::tui::dashboard::{DashboardAction, MoveDirection, handle_key};

const DASH_TOML: &str = r####"
[vault]
base_path = "/tmp/vault"

[modules.coffee]
mode = "create"
path = "Coffee/test.md"
display_name = "Coffee"

[[modules.coffee.fields]]
name = "bean"
field_type = "text"
prompt = "Bean"

[modules.me]
mode = "append"
path = "Journal/test.md"
append_under_header = "## Log"

[[modules.me.fields]]
name = "body"
field_type = "textarea"
prompt = "Entry"
"####;

const EMPTY_TOML: &str = r####"
[vault]
base_path = "/tmp/vault"

[modules]
"####;

fn make_app() -> App {
    let config = Config::from_toml(DASH_TOML).expect("parse");
    let transport = Transport::Fs(FsWriter::new(std::path::PathBuf::from("/tmp/vault")));
    App::new(
        config,
        transport,
        History::load_from(std::path::PathBuf::from("/tmp/test-dash-history.json")),
        Presets::empty(),
        FieldPresets::empty(),
    )
}

fn make_empty_app() -> App {
    let config = Config::from_toml(EMPTY_TOML).expect("parse");
    let transport = Transport::Fs(FsWriter::new(std::path::PathBuf::from("/tmp/vault")));
    App::new(
        config,
        transport,
        History::load_from(std::path::PathBuf::from("/tmp/test-dash-history.json")),
        Presets::empty(),
        FieldPresets::empty(),
    )
}

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

fn ctrl_key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::CONTROL)
}

// ── Basic actions ──

#[test]
fn q_quits() {
    let mut app = make_app();
    assert_eq!(
        handle_key(&mut app, key(KeyCode::Char('q'))),
        DashboardAction::Quit
    );
}

#[test]
fn enter_selects_module() {
    let mut app = make_app();
    assert_eq!(
        handle_key(&mut app, key(KeyCode::Enter)),
        DashboardAction::SelectModule
    );
}

#[test]
fn enter_on_empty_modules_returns_none() {
    let mut app = make_empty_app();
    assert_eq!(
        handle_key(&mut app, key(KeyCode::Enter)),
        DashboardAction::None
    );
}

#[test]
fn e_opens_configure() {
    let mut app = make_app();
    assert_eq!(
        handle_key(&mut app, key(KeyCode::Char('e'))),
        DashboardAction::ConfigureModule
    );
}

#[test]
fn e_on_empty_modules_returns_none() {
    let mut app = make_empty_app();
    assert_eq!(
        handle_key(&mut app, key(KeyCode::Char('e'))),
        DashboardAction::None
    );
}

#[test]
fn v_opens_vault_settings() {
    let mut app = make_app();
    assert_eq!(
        handle_key(&mut app, key(KeyCode::Char('v'))),
        DashboardAction::ConfigureVault
    );
}

#[test]
fn n_opens_new_module() {
    let mut app = make_app();
    assert_eq!(
        handle_key(&mut app, key(KeyCode::Char('n'))),
        DashboardAction::NewModule
    );
}

#[test]
fn r_refreshes_transport() {
    let mut app = make_app();
    assert_eq!(
        handle_key(&mut app, key(KeyCode::Char('r'))),
        DashboardAction::RefreshTransport
    );
}

#[test]
fn unrecognized_key_returns_none() {
    let mut app = make_app();
    assert_eq!(
        handle_key(&mut app, key(KeyCode::Char('z'))),
        DashboardAction::None
    );
}

// ── Navigation ──

#[test]
fn down_advances_selection() {
    let mut app = make_app();
    assert_eq!(app.selected_module, 0);
    handle_key(&mut app, key(KeyCode::Down));
    assert_eq!(app.selected_module, 1);
}

#[test]
fn up_wraps_to_last() {
    let mut app = make_app();
    assert_eq!(app.selected_module, 0);
    handle_key(&mut app, key(KeyCode::Up));
    assert_eq!(app.selected_module, app.module_keys.len() - 1);
}

#[test]
fn down_wraps_to_first() {
    let mut app = make_app();
    app.selected_module = app.module_keys.len() - 1;
    handle_key(&mut app, key(KeyCode::Down));
    assert_eq!(app.selected_module, 0);
}

// ── Ctrl+Arrow reordering ──

#[test]
fn ctrl_up_reorders_up() {
    let mut app = make_app();
    app.selected_module = 1;
    assert_eq!(
        handle_key(&mut app, ctrl_key(KeyCode::Up)),
        DashboardAction::ReorderModule(MoveDirection::Up)
    );
}

#[test]
fn ctrl_down_reorders_down() {
    let mut app = make_app();
    app.selected_module = 0;
    assert_eq!(
        handle_key(&mut app, ctrl_key(KeyCode::Down)),
        DashboardAction::ReorderModule(MoveDirection::Down)
    );
}

#[test]
fn ctrl_up_at_top_returns_none() {
    let mut app = make_app();
    app.selected_module = 0;
    assert_eq!(
        handle_key(&mut app, ctrl_key(KeyCode::Up)),
        DashboardAction::None
    );
}

#[test]
fn ctrl_down_at_bottom_returns_none() {
    let mut app = make_app();
    app.selected_module = app.module_keys.len() - 1;
    assert_eq!(
        handle_key(&mut app, ctrl_key(KeyCode::Down)),
        DashboardAction::None
    );
}

// ── Help overlay ──

#[test]
fn question_mark_opens_help() {
    let mut app = make_app();
    assert!(!app.help_open);
    let action = handle_key(&mut app, key(KeyCode::Char('?')));
    assert!(app.help_open);
    assert_eq!(action, DashboardAction::None);
}

#[test]
fn help_overlay_esc_closes() {
    let mut app = make_app();
    app.help_open = true;
    handle_key(&mut app, key(KeyCode::Esc));
    assert!(!app.help_open);
}

#[test]
fn help_overlay_question_mark_closes() {
    let mut app = make_app();
    app.help_open = true;
    handle_key(&mut app, key(KeyCode::Char('?')));
    assert!(!app.help_open);
}

#[test]
fn help_overlay_blocks_other_keys() {
    let mut app = make_app();
    app.help_open = true;
    // 'q' should NOT quit while help is open
    let action = handle_key(&mut app, key(KeyCode::Char('q')));
    assert_eq!(action, DashboardAction::None);
    assert!(app.help_open); // still open
}

// ── Startup warnings overlay ──

#[test]
fn startup_warnings_enter_dismisses() {
    let mut app = make_app();
    app.startup_warnings = vec!["module 'coffee': path not found".to_string()];
    handle_key(&mut app, key(KeyCode::Enter));
    assert!(app.startup_warnings.is_empty());
}

#[test]
fn startup_warnings_block_other_keys() {
    let mut app = make_app();
    app.startup_warnings = vec!["warning".to_string()];
    let action = handle_key(&mut app, key(KeyCode::Char('q')));
    assert_eq!(action, DashboardAction::None);
    assert!(!app.startup_warnings.is_empty()); // not dismissed
}

#[test]
fn startup_warnings_e_opens_configure_for_warned_module() {
    let mut app = make_app();
    app.startup_warnings = vec!["module 'me': path does not exist".to_string()];
    let action = handle_key(&mut app, key(KeyCode::Char('e')));
    assert_eq!(action, DashboardAction::ConfigureModule);
    assert!(app.startup_warnings.is_empty());
    // Should have selected the 'me' module
    let me_idx = app.module_keys.iter().position(|k| k == "me").unwrap();
    assert_eq!(app.selected_module, me_idx);
}

// ── `a`: the shelf screen ──

/// [`DASH_TOML`] with a `pick` select on `coffee` whose template has an
/// archive table, so `coffee` (highlighted first) has a shelf and `me` has
/// none.
fn shelf_app() -> App {
    shelf_app_with("source = \"Beans\"")
}

/// [`shelf_app`] with `pick`'s `source` line replaced by `source`.
fn shelf_app_with(source: &str) -> App {
    shelf_app_with_extra(source, "")
}

/// [`shelf_app_with`], with `extra` TOML appended to the config.
fn shelf_app_with_extra(source: &str, extra: &str) -> App {
    let toml = format!(
        "{DASH_TOML}\n\
[[modules.coffee.fields]]\nname = \"pick\"\nfield_type = \"dynamic_select\"\nprompt = \"Pick\"\n{source}\nallow_create = true\ncreate_template = \"bean\"\n\n\
[templates.bean]\npath = \"Beans/{{{{name}}}}.md\"\n\n\
[[templates.bean.fields]]\nname = \"price\"\nfield_type = \"number\"\nprompt = \"Price\"\n\n\
[templates.bean.archive]\nfolder = \"archive\"\nrestock = [\"price\"]\n{extra}"
    );
    let config = Config::from_toml(&toml).expect("parse");
    let transport = Transport::Fs(FsWriter::new(std::path::PathBuf::from("/tmp/vault")));
    App::new(
        config,
        transport,
        History::load_from(std::path::PathBuf::from("/tmp/test-dash-history.json")),
        Presets::empty(),
        FieldPresets::empty(),
    )
}

fn draw(app: &App, width: u16, height: u16) -> Vec<String> {
    let mut terminal =
        ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, height)).unwrap();
    terminal
        .draw(|frame| pour::tui::dashboard::render(app, frame))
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

const WITH_SHELF: &str =
    " ↑↓ navigate  Enter select  r refresh  o open  a shelf  s serve  ? help  q quit";
const NO_SHELF: &str = " ↑↓ navigate  Enter select  r refresh  o open  s serve  ? help  q quit";

fn footer(app: &App) -> String {
    draw(app, 80, 24)[22].trim_end().to_string()
}

fn select(app: &mut App, module: &str) {
    app.selected_module = app.module_keys.iter().position(|k| k == module).unwrap();
}

#[test]
fn a_opens_the_shelf_screen_only_on_a_module_with_a_shelf() {
    assert_eq!(
        handle_key(&mut make_app(), key(KeyCode::Char('a'))),
        DashboardAction::None
    );
    let mut app = shelf_app();
    select(&mut app, "coffee");
    assert_eq!(
        handle_key(&mut app, key(KeyCode::Char('a'))),
        DashboardAction::Shelf
    );
    // The config has a shelf, but not on `me`.
    select(&mut app, "me");
    assert_eq!(
        handle_key(&mut app, key(KeyCode::Char('a'))),
        DashboardAction::None
    );
}

#[test]
fn the_footer_fits_a_shelf_at_80_columns_in_filesystem_mode() {
    let mut app = shelf_app();
    select(&mut app, "coffee");
    assert_eq!(footer(&app), WITH_SHELF);
    assert_eq!(footer(&make_app()), NO_SHELF);
}

#[test]
fn the_footer_follows_the_highlight() {
    let mut app = shelf_app();
    assert_eq!(app.module_keys, ["coffee", "me"]);
    assert_eq!(footer(&app), WITH_SHELF);
    handle_key(&mut app, key(KeyCode::Down));
    assert_eq!(footer(&app), NO_SHELF, "on me");
    handle_key(&mut app, key(KeyCode::Down));
    assert_eq!(footer(&app), WITH_SHELF, "wrapped round to coffee");
    handle_key(&mut app, key(KeyCode::Up));
    assert_eq!(footer(&app), NO_SHELF, "wrapped back to me");

    // `Ctrl+Up` moves `me` above `coffee`, and the highlight with it, as the
    // event loop applies it: the hint stays with the module.
    assert_eq!(
        handle_key(&mut app, ctrl_key(KeyCode::Up)),
        DashboardAction::ReorderModule(MoveDirection::Up)
    );
    app.module_keys.swap(1, 0);
    app.selected_module = 0;
    assert_eq!(footer(&app), NO_SHELF, "still on me");
    handle_key(&mut app, key(KeyCode::Down));
    assert_eq!(footer(&app), WITH_SHELF, "coffee, now second");
}

#[test]
fn no_module_means_no_hint_and_a_does_nothing() {
    let mut app = make_empty_app();
    assert_eq!(footer(&app), NO_SHELF);
    assert_eq!(
        handle_key(&mut app, key(KeyCode::Char('a'))),
        DashboardAction::None
    );
}

#[test]
fn a_field_listing_the_vault_root_puts_its_module_on_no_shelf() {
    // `shelves` leaves out a `source` of a lone `\`, so `coffee` has none.
    // `me` keeps a real shelf, so a config-wide rule would still show the
    // hint on `coffee` and fail here.
    let mut app = shelf_app_with_extra(
        "source = '\\'",
        "\n[[modules.me.fields]]\nname = \"gift\"\nfield_type = \"dynamic_select\"\nprompt = \"Gift\"\nsource = \"Beans\"\nallow_create = true\ncreate_template = \"bean\"\n",
    );
    select(&mut app, "me");
    assert_eq!(footer(&app), WITH_SHELF, "me lists Beans, a real shelf");
    select(&mut app, "coffee");
    assert_eq!(footer(&app), NO_SHELF);
    assert_eq!(
        handle_key(&mut app, key(KeyCode::Char('a'))),
        DashboardAction::None
    );
}

#[test]
fn the_help_overlay_lists_a_only_on_a_module_with_a_shelf() {
    let mut app = shelf_app();
    select(&mut app, "coffee");
    app.help_open = true;
    let rows = draw(&app, 80, 24);
    let o = rows
        .iter()
        .position(|r| r.contains("o         open vault in Obsidian"))
        .expect("the help lists o");
    assert!(
        rows[o + 1].contains("a         shelf screen"),
        "a follows o: {rows:#?}"
    );
    let lists_a = |app: &App| draw(app, 80, 24).iter().any(|r| r.contains("shelf screen"));
    select(&mut app, "me");
    assert!(!lists_a(&app), "not on me");
    let mut app = make_app();
    app.help_open = true;
    assert!(!lists_a(&app));
}
