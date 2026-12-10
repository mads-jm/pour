//! The table editor's cursor (#64): whichever way the editor reaches a cell,
//! typing appends to that cell's text.
//!
//! `loop_.rs` turns a `FormAction::ApplyFieldPreset` into a call to
//! `App::apply_field_preset`. These tests make that call themselves.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use pour::app::App;
use pour::config::Config;
use pour::data::field_presets::{FieldPresetEntry, FieldPresets};
use pour::data::history::History;
use pour::data::presets::Presets;
use pour::transport::Transport;
use pour::transport::fs::FsWriter;
use pour::tui::form::{FormAction, handle_key};

// ---------------------------------------------------------------------------
// Fixtures
// ---------------------------------------------------------------------------

// Column 0 is `text`, so typing reaches it. A `static_select` there would
// ignore typed chars.
const TABLE_TOML: &str = r####"
[vault]
base_path = "/tmp/vault"

[modules.soup]
mode = "create"
path = "Soup/log.md"

[[modules.soup.fields]]
name = "note"
field_type = "text"
prompt = "Note"

[[modules.soup.fields]]
name = "seasoning"
field_type = "composite_array"
prompt = "Seasoning"

[[modules.soup.fields.sub_fields]]
name = "item"
field_type = "text"
prompt = "Item"

[[modules.soup.fields.sub_fields]]
name = "grams"
field_type = "number"
prompt = "Grams"
"####;

// Same module with a `static_select` in column 0. Typing ignores that
// column, and Backspace would cut a char off its option if the cursor sat
// past 0.
const SELECT_TOML: &str = r####"
[vault]
base_path = "/tmp/vault"

[modules.soup]
mode = "create"
path = "Soup/log.md"

[[modules.soup.fields]]
name = "note"
field_type = "text"
prompt = "Note"

[[modules.soup.fields]]
name = "seasoning"
field_type = "composite_array"
prompt = "Seasoning"

[[modules.soup.fields.sub_fields]]
name = "item"
field_type = "static_select"
prompt = "Item"
options = ["Salt", "Pepper"]

[[modules.soup.fields.sub_fields]]
name = "grams"
field_type = "number"
prompt = "Grams"
"####;

/// Form index of the `seasoning` row: preset row 0, `note` 1, `seasoning` 2.
const TABLE_ROW: usize = 2;

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

fn ctrl(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::CONTROL)
}

fn type_str(app: &mut App, text: &str) {
    for c in text.chars() {
        handle_key(app, key(KeyCode::Char(c)));
    }
}

fn make_app() -> App {
    make_app_from(TABLE_TOML)
}

fn make_app_from(toml: &str) -> App {
    let config = Config::from_toml(toml).expect("parse");
    let transport = Transport::Fs(FsWriter::new(std::path::PathBuf::from("/tmp/vault")));
    let mut app = App::new(
        config,
        transport,
        History::load_from(std::path::PathBuf::from(
            "/tmp/test-table-cursor-history.json",
        )),
        Presets::empty(),
        FieldPresets::empty(),
    );
    app.selected_module = app.module_keys.iter().position(|k| k == "soup").unwrap();
    app.form_state = app.init_form("soup");
    app.screen = pour::app::Screen::Form;
    app.form_state.as_mut().unwrap().active_field = TABLE_ROW;
    app
}

fn rows(pairs: &[(&str, &str)]) -> Vec<Vec<String>> {
    pairs
        .iter()
        .map(|(a, b)| vec![a.to_string(), b.to_string()])
        .collect()
}

fn seed_rows(app: &mut App, table: Vec<Vec<String>>) {
    app.form_state
        .as_mut()
        .unwrap()
        .composite_values
        .insert("seasoning".to_string(), table);
}

fn save_preset(app: &mut App, name: &str, table: Vec<Vec<String>>) {
    app.field_presets.set(
        "soup.seasoning",
        FieldPresetEntry {
            name: name.to_string(),
            description: None,
            rows: table,
        },
    );
}

/// Apply whatever preset `action` names, as the event loop does.
fn apply(app: &mut App, action: FormAction) {
    match action {
        FormAction::ApplyFieldPreset {
            field_name,
            preset_name,
        } => app.apply_field_preset(&field_name, &preset_name),
        other => panic!("expected ApplyFieldPreset, got {other:?}"),
    }
}

fn cell(app: &App, row: usize, col: usize) -> String {
    app.form_state.as_ref().unwrap().composite_values["seasoning"][row][col].clone()
}

fn cursor(app: &App) -> usize {
    app.form_state.as_ref().unwrap().cursor_position
}

// ---------------------------------------------------------------------------
// Enter on the table row
// ---------------------------------------------------------------------------

#[test]
fn enter_on_table_row_puts_cursor_at_end_of_first_cell() {
    let mut app = make_app();
    seed_rows(&mut app, rows(&[("salt", "5"), ("pepper", "1")]));
    app.form_state.as_mut().unwrap().cursor_position = 9;

    handle_key(&mut app, key(KeyCode::Enter));

    assert!(app.form_state.as_ref().unwrap().composite_open);
    assert_eq!(cursor(&app), 4, "char count of `salt`");
}

#[test]
fn enter_on_empty_table_puts_cursor_at_zero() {
    let mut app = make_app();
    app.form_state.as_mut().unwrap().cursor_position = 9;

    handle_key(&mut app, key(KeyCode::Enter));

    assert!(app.form_state.as_ref().unwrap().composite_open);
    assert_eq!(cursor(&app), 0);
}

#[test]
fn enter_on_table_with_empty_first_cell_puts_cursor_at_zero() {
    let mut app = make_app();
    seed_rows(&mut app, rows(&[("", "5")]));
    app.form_state.as_mut().unwrap().cursor_position = 9;

    handle_key(&mut app, key(KeyCode::Enter));

    assert_eq!(cursor(&app), 0);
}

#[test]
fn opening_resets_row_and_col_and_esc_leaves_rows_alone() {
    let mut app = make_app();
    let table = rows(&[("salt", "5"), ("pepper", "1")]);
    seed_rows(&mut app, table.clone());
    {
        let fs = app.form_state.as_mut().unwrap();
        fs.composite_row = 1;
        fs.composite_col = 1;
    }

    handle_key(&mut app, key(KeyCode::Enter));
    {
        let fs = app.form_state.as_ref().unwrap();
        assert_eq!((fs.composite_row, fs.composite_col), (0, 0));
    }

    handle_key(&mut app, key(KeyCode::Esc));
    let fs = app.form_state.as_ref().unwrap();
    assert!(!fs.composite_open);
    assert_eq!(fs.composite_values["seasoning"], table);
}

#[test]
fn multibyte_cell_cursor_counts_chars() {
    let mut app = make_app();
    seed_rows(&mut app, rows(&[("日本", "5")]));

    handle_key(&mut app, key(KeyCode::Enter));
    assert_eq!(cursor(&app), 2, "two chars, six bytes");

    type_str(&mut app, "x");
    assert_eq!(cell(&app, 0, 0), "日本x");
}

// ---------------------------------------------------------------------------
// The issue's repros
// ---------------------------------------------------------------------------

/// Repro 1: load a preset from the table row with `l`, open the editor, type.
#[test]
fn repro_1_preset_loaded_from_row_then_enter_appends() {
    let mut app = make_app();
    save_preset(&mut app, "Basic", rows(&[("salt", "5")]));

    handle_key(&mut app, key(KeyCode::Char('l')));
    let action = handle_key(&mut app, key(KeyCode::Enter));
    apply(&mut app, action);
    assert!(!app.form_state.as_ref().unwrap().composite_open);

    handle_key(&mut app, key(KeyCode::Enter));
    type_str(&mut app, "ed");

    assert_eq!(cell(&app, 0, 0), "salted");
}

/// Repro 2: form navigation away and back leaves the table's own (empty)
/// text length in the cursor; reopening must not type at that position.
#[test]
fn repro_2_reopen_after_navigation_appends() {
    let mut app = make_app();

    handle_key(&mut app, key(KeyCode::Enter)); // open editor
    handle_key(&mut app, key(KeyCode::Enter)); // add a row
    type_str(&mut app, "abc");
    handle_key(&mut app, key(KeyCode::Esc));
    handle_key(&mut app, key(KeyCode::Up));
    assert_ne!(app.form_state.as_ref().unwrap().active_field, TABLE_ROW);
    handle_key(&mut app, key(KeyCode::Down));
    assert_eq!(app.form_state.as_ref().unwrap().active_field, TABLE_ROW);

    handle_key(&mut app, key(KeyCode::Enter));
    type_str(&mut app, "X");
    assert_eq!(cell(&app, 0, 0), "abcX");

    handle_key(&mut app, key(KeyCode::Esc));
    handle_key(&mut app, key(KeyCode::Enter));
    type_str(&mut app, "Y");
    assert_eq!(cell(&app, 0, 0), "abcXY");
}

// ---------------------------------------------------------------------------
// Presets applied with the editor open
// ---------------------------------------------------------------------------

#[test]
fn ctrl_p_with_editor_open_then_typing_appends() {
    let mut app = make_app();
    save_preset(&mut app, "Basic", rows(&[("salt", "5"), ("pepper", "1")]));
    seed_rows(&mut app, rows(&[("cumin", "2")]));

    handle_key(&mut app, key(KeyCode::Enter));
    // Leave the cursor somewhere the applied cell doesn't end.
    app.form_state.as_mut().unwrap().cursor_position = 1;
    let action = handle_key(&mut app, ctrl(KeyCode::Char('p')));
    apply(&mut app, action);

    assert!(app.form_state.as_ref().unwrap().composite_open);
    assert_eq!(cursor(&app), 4);
    type_str(&mut app, "ed");
    assert_eq!(cell(&app, 0, 0), "salted");
}

#[test]
fn ctrl_l_picker_with_editor_open_then_typing_appends() {
    let mut app = make_app();
    save_preset(&mut app, "Basic", rows(&[("salt", "5")]));

    handle_key(&mut app, key(KeyCode::Enter));
    handle_key(&mut app, ctrl(KeyCode::Char('l')));
    let action = handle_key(&mut app, key(KeyCode::Enter));
    apply(&mut app, action);

    assert!(app.form_state.as_ref().unwrap().composite_open);
    assert_eq!(cursor(&app), 4);
    type_str(&mut app, "ed");
    assert_eq!(cell(&app, 0, 0), "salted");
}

#[test]
fn applied_preset_with_multibyte_first_cell_counts_chars() {
    let mut app = make_app();
    save_preset(&mut app, "Wide", rows(&[("日本", "5")]));

    handle_key(&mut app, key(KeyCode::Enter));
    let action = handle_key(&mut app, ctrl(KeyCode::Char('p')));
    apply(&mut app, action);

    assert_eq!(cursor(&app), 2);
}

// ---------------------------------------------------------------------------
// Delete inside the editor
// ---------------------------------------------------------------------------

#[test]
fn delete_row_puts_cursor_at_end_of_landing_cell() {
    let mut app = make_app();
    seed_rows(&mut app, rows(&[("first", "1"), ("salt", "2")]));

    handle_key(&mut app, key(KeyCode::Enter));
    handle_key(&mut app, key(KeyCode::Delete));
    assert_eq!(cursor(&app), 4);
    type_str(&mut app, "ed");

    let fs = app.form_state.as_ref().unwrap();
    assert_eq!(fs.composite_values["seasoning"], rows(&[("salted", "2")]));
}

#[test]
fn delete_last_row_keeps_column_and_clamps_row() {
    let mut app = make_app();
    seed_rows(&mut app, rows(&[("salt", "5"), ("pepper", "12")]));

    handle_key(&mut app, key(KeyCode::Enter));
    {
        let fs = app.form_state.as_mut().unwrap();
        fs.composite_row = 1;
        fs.composite_col = 1;
        fs.cursor_position = 0;
    }
    handle_key(&mut app, key(KeyCode::Delete));

    let fs = app.form_state.as_ref().unwrap();
    assert_eq!((fs.composite_row, fs.composite_col), (0, 1));
    assert_eq!(fs.cursor_position, 1, "char count of `5`");
}

#[test]
fn delete_only_row_leaves_cursor_at_zero() {
    let mut app = make_app();
    seed_rows(&mut app, rows(&[("salt", "5")]));

    handle_key(&mut app, key(KeyCode::Enter));
    handle_key(&mut app, key(KeyCode::Delete));

    let fs = app.form_state.as_ref().unwrap();
    assert!(fs.composite_values["seasoning"].is_empty());
    assert_eq!(fs.cursor_position, 0);
}

// ---------------------------------------------------------------------------
// A `static_select` column: the cursor stays at 0, so Backspace keeps the
// option whole
// ---------------------------------------------------------------------------

#[test]
fn select_column_enter_then_backspace_keeps_option() {
    let mut app = make_app_from(SELECT_TOML);
    seed_rows(&mut app, rows(&[("Salt", "5")]));
    app.form_state.as_mut().unwrap().cursor_position = 9;

    handle_key(&mut app, key(KeyCode::Enter));
    assert_eq!(cursor(&app), 0);
    handle_key(&mut app, key(KeyCode::Backspace));

    assert_eq!(cell(&app, 0, 0), "Salt");
}

#[test]
fn select_column_ctrl_p_with_editor_open_then_backspace_keeps_option() {
    let mut app = make_app_from(SELECT_TOML);
    save_preset(&mut app, "Basic", rows(&[("Pepper", "1")]));
    seed_rows(&mut app, rows(&[("Salt", "5")]));

    handle_key(&mut app, key(KeyCode::Enter));
    let action = handle_key(&mut app, ctrl(KeyCode::Char('p')));
    apply(&mut app, action);
    assert_eq!(cursor(&app), 0);
    handle_key(&mut app, key(KeyCode::Backspace));

    assert_eq!(cell(&app, 0, 0), "Pepper");
}

#[test]
fn select_column_delete_then_backspace_keeps_option() {
    let mut app = make_app_from(SELECT_TOML);
    seed_rows(&mut app, rows(&[("Salt", "1"), ("Pepper", "2")]));

    handle_key(&mut app, key(KeyCode::Enter));
    handle_key(&mut app, key(KeyCode::Delete));
    assert_eq!(cursor(&app), 0);
    handle_key(&mut app, key(KeyCode::Backspace));

    let fs = app.form_state.as_ref().unwrap();
    assert_eq!(fs.composite_values["seasoning"], rows(&[("Pepper", "2")]));
}

/// The 0 is per column: Delete landing on the number column next to the
/// select still measures the cell.
#[test]
fn delete_onto_number_column_beside_select_measures_cell() {
    let mut app = make_app_from(SELECT_TOML);
    seed_rows(&mut app, rows(&[("Salt", "15"), ("Pepper", "2")]));

    handle_key(&mut app, key(KeyCode::Enter));
    app.form_state.as_mut().unwrap().composite_col = 1;
    handle_key(&mut app, key(KeyCode::Delete));

    assert_eq!(cursor(&app), 1, "char count of `2`");
}
