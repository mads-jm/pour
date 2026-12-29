use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use pour::app::{App, Screen, SummaryState};
use pour::config::Config;
use pour::data::field_presets::FieldPresets;
use pour::data::history::History;
use pour::data::presets::Presets;
use pour::transport::fs::FsWriter;
use pour::transport::{Transport, TransportMode};
use pour::tui::{Action, handle_event};

const TOML: &str = r####"
[vault]
base_path = "/tmp/vault"

[modules.test]
mode = "create"
path = "test.md"

[[modules.test.fields]]
name = "title"
field_type = "text"
prompt = "Title"
"####;

fn make_app() -> App {
    let config = Config::from_toml(TOML).expect("parse");
    let transport = Transport::Fs(FsWriter::new(std::path::PathBuf::from("/tmp/vault")));
    App::new(
        config,
        transport,
        History::load_from(std::path::PathBuf::from("/tmp/test-dispatch-history.json")),
        Presets::empty(),
        FieldPresets::empty(),
    )
}

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

// ── Dashboard dispatch ──

#[test]
fn dashboard_quit() {
    let mut app = make_app();
    assert_eq!(app.screen, Screen::Dashboard);
    assert_eq!(
        handle_event(&mut app, key(KeyCode::Char('q'))),
        Action::Quit
    );
}

#[test]
fn dashboard_enter_navigates_to_form() {
    let mut app = make_app();
    let action = handle_event(&mut app, key(KeyCode::Enter));
    assert_eq!(action, Action::Navigate(Screen::Form));
    assert_eq!(app.screen, Screen::Form);
    assert!(app.form_state.is_some());
}

// ── Form dispatch ──

#[test]
fn form_esc_on_empty_cancels_to_dashboard() {
    let mut app = make_app();
    // Set up form screen
    app.form_state = app.init_form("test");
    app.screen = Screen::Form;

    let action = handle_event(&mut app, key(KeyCode::Esc));
    assert_eq!(action, Action::Navigate(Screen::Dashboard));
    assert_eq!(app.screen, Screen::Dashboard);
    assert!(app.form_state.is_none());
}

#[test]
fn form_tab_returns_none() {
    let mut app = make_app();
    app.form_state = app.init_form("test");
    app.screen = Screen::Form;

    assert_eq!(handle_event(&mut app, key(KeyCode::Tab)), Action::None);
}

#[test]
fn form_submit_on_submit_button() {
    let mut app = make_app();
    app.form_state = app.init_form("test");
    app.screen = Screen::Form;

    // Navigate to submit button (preset row at 0, fields at 1..=field_count, submit at field_count+1)
    let field_count = app.config.modules["test"].fields.len();
    app.form_state.as_mut().unwrap().active_field = field_count + 1;

    assert_eq!(handle_event(&mut app, key(KeyCode::Enter)), Action::Submit);
}

// ── Summary dispatch ──

#[test]
fn summary_enter_returns_to_dashboard() {
    let mut app = make_app();
    app.screen = Screen::Summary;
    app.summary_state = Some(SummaryState {
        message: "ok".to_string(),
        file_path: Some("test.md".to_string()),
        transport_mode: TransportMode::FileSystem,
        auto_created_notes: vec![],
    });

    let action = handle_event(&mut app, key(KeyCode::Enter));
    assert_eq!(action, Action::Navigate(Screen::Dashboard));
    assert_eq!(app.screen, Screen::Dashboard);
    assert!(app.summary_state.is_none());
}

#[test]
fn summary_a_navigates_to_form() {
    let mut app = make_app();
    app.screen = Screen::Summary;
    app.summary_state = Some(SummaryState {
        message: "ok".to_string(),
        file_path: Some("test.md".to_string()),
        transport_mode: TransportMode::FileSystem,
        auto_created_notes: vec![],
    });

    let action = handle_event(&mut app, key(KeyCode::Char('a')));
    assert_eq!(action, Action::Navigate(Screen::Form));
    assert_eq!(app.screen, Screen::Form);
    assert!(app.form_state.is_some());
    assert!(app.summary_state.is_none());
}

#[test]
fn summary_q_quits() {
    let mut app = make_app();
    app.screen = Screen::Summary;
    app.summary_state = Some(SummaryState {
        message: "ok".to_string(),
        file_path: None,
        transport_mode: TransportMode::FileSystem,
        auto_created_notes: vec![],
    });

    assert_eq!(
        handle_event(&mut app, key(KeyCode::Char('q'))),
        Action::Quit
    );
}

// ── Ctrl+J reaches the handlers as Enter ──
//
// These pass each key through `ctrl_j_as_enter`, as `run_loop` does, before
// `handle_event`.

const TEXT_AND_NOTES_TOML: &str = r####"
[vault]
base_path = "/tmp/vault"

[modules.test]
mode = "create"
path = "test.md"

[[modules.test.fields]]
name = "title"
field_type = "text"
prompt = "Title"

[[modules.test.fields]]
name = "notes"
field_type = "textarea"
prompt = "Notes"
"####;

/// An app on the form for `TEXT_AND_NOTES_TOML`, title (row 1) active.
fn make_form_app() -> App {
    let config = Config::from_toml(TEXT_AND_NOTES_TOML).expect("parse");
    let transport = Transport::Fs(FsWriter::new(std::path::PathBuf::from("/tmp/vault")));
    let mut app = App::new(
        config,
        transport,
        History::load_from(std::path::PathBuf::from("/tmp/test-dispatch-history.json")),
        Presets::empty(),
        FieldPresets::empty(),
    );
    app.form_state = app.init_form("test");
    app.screen = Screen::Form;
    app
}

/// Dispatch `code` with `modifiers` the way `run_loop` does.
fn press(app: &mut App, code: KeyCode, modifiers: KeyModifiers) -> Action {
    let event = pour::ctrl_j_as_enter(KeyEvent::new(code, modifiers));
    handle_event(app, event)
}

fn value(app: &App, field: &str) -> String {
    let fs = app.form_state.as_ref().unwrap();
    fs.field_values.get(field).cloned().unwrap_or_default()
}

#[test]
fn ctrl_j_in_a_text_field_advances_like_enter_and_types_nothing() {
    let mut app = make_form_app();
    assert_eq!(app.form_state.as_ref().unwrap().active_field, 1);
    press(&mut app, KeyCode::Char('a'), KeyModifiers::NONE);

    press(&mut app, KeyCode::Char('j'), KeyModifiers::CONTROL);

    assert_eq!(value(&app, "title"), "a");
    assert_eq!(app.form_state.as_ref().unwrap().active_field, 2);
}

#[test]
fn ctrl_shift_j_in_a_text_field_advances_too() {
    let mut app = make_form_app();
    press(
        &mut app,
        KeyCode::Char('J'),
        KeyModifiers::CONTROL | KeyModifiers::SHIFT,
    );
    assert_eq!(value(&app, "title"), "");
    assert_eq!(app.form_state.as_ref().unwrap().active_field, 2);
}

#[test]
fn plain_j_still_types_j_in_a_text_field() {
    let mut app = make_form_app();
    press(&mut app, KeyCode::Char('j'), KeyModifiers::NONE);
    press(&mut app, KeyCode::Char('J'), KeyModifiers::SHIFT);
    assert_eq!(value(&app, "title"), "jJ");
    assert_eq!(app.form_state.as_ref().unwrap().active_field, 1);
}

#[test]
fn ctrl_j_in_the_open_textarea_editor_inserts_a_newline() {
    let mut app = make_form_app();
    press(&mut app, KeyCode::Tab, KeyModifiers::NONE);
    assert_eq!(app.form_state.as_ref().unwrap().active_field, 2);

    // The first Ctrl+J opens the editor, as Enter does on a closed textarea.
    press(&mut app, KeyCode::Char('j'), KeyModifiers::CONTROL);
    assert!(app.form_state.as_ref().unwrap().textarea_open);

    press(&mut app, KeyCode::Char('a'), KeyModifiers::NONE);
    press(&mut app, KeyCode::Char('j'), KeyModifiers::CONTROL);
    press(&mut app, KeyCode::Char('j'), KeyModifiers::NONE);

    assert_eq!(value(&app, "notes"), "a\nj");
    assert!(app.form_state.as_ref().unwrap().textarea_open);
}

#[test]
fn ctrl_j_on_the_dashboard_opens_the_module_like_enter() {
    let mut app = make_app();
    let action = press(&mut app, KeyCode::Char('j'), KeyModifiers::CONTROL);
    assert_eq!(action, Action::Navigate(Screen::Form));
    assert_eq!(app.screen, Screen::Form);
}
