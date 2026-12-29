//! The `▲`/`▼` overflow hints never cover row text (#63), on each of the
//! eight lists that draw them.
//!
//! Every list here overflows, and its rows hold [`LONG`], which runs past
//! the right edge. A list in a bordered box gets its hints on the border, so
//! its rows keep every column. A borderless list's hint row gives up its last
//! two columns: the hint, then a blank. Either way the row shows the text's
//! characters in order up to where it stops, and nothing of it after the
//! hint. Before the fix, the hint sat on the row's third-last character and
//! the text carried on past it.

mod common;

use common::StateHome;
use pour::app::{App, BrowserState, ConfigureLevel, Screen};
use pour::config::Config;
use pour::data::field_presets::FieldPresets;
use pour::data::history::History;
use pour::data::presets::Presets;
use pour::transport::fs::FsWriter;
use pour::transport::{Transport, VaultEntry};
use ratatui::Frame;

/// Wider than any row here, and no two of its characters alike in a row, so
/// a hidden or repeated character shows.
const LONG: &str = "LONG_abcdefghijklmnopqrstuvwxyz_0123456789_ABCDEFGHIJKLMNOPQRSTUVWXYZ_9876543210_zyxwvutsrqponm";

/// These tests only draw, so the vault and history paths are never written.
/// They sit in a temp dir that's gone by the time the app is used, so no
/// stray file can load into a fixture.
fn app(toml: &str) -> App {
    let dir = tempfile::tempdir().expect("temp dir");
    App::new(
        Config::from_toml(toml).expect("fixture config should load"),
        Transport::Fs(FsWriter::new(dir.path().join("vault"))),
        History::load_from(dir.path().join("history.json")),
        Presets::empty(),
        FieldPresets::empty(),
    )
}

/// A module `m` with `fields` text fields named `<LONG><i>`, whose prompts
/// and values are [`LONG`] too, then, if `columns` isn't 0, a composite
/// field `grid` with that many columns named the same way.
fn module_toml(fields: usize, columns: usize) -> String {
    let mut toml = String::from(
        "[vault]\nbase_path = \"/tmp/vault\"\n\n[modules.m]\nmode = \"create\"\npath = \"M/m.md\"\n",
    );
    for i in 0..fields {
        toml.push_str(&format!(
            "\n[[modules.m.fields]]\nname = \"{LONG}{i:02}\"\nfield_type = \"text\"\nprompt = \"{LONG}\"\ndefault = \"{LONG}\"\n"
        ));
    }
    if columns > 0 {
        toml.push_str("\n[[modules.m.fields]]\nname = \"grid\"\nfield_type = \"composite_array\"\nprompt = \"Grid\"\n");
    }
    for i in 0..columns {
        toml.push_str(&format!(
            "\n[[modules.m.fields.sub_fields]]\nname = \"{LONG}{i:02}\"\nfield_type = \"text\"\nprompt = \"Column\"\n"
        ));
    }
    toml
}

fn screen(width: u16, height: u16, draw: impl FnOnce(&mut Frame)) -> Vec<Vec<char>> {
    let mut terminal =
        ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, height)).unwrap();
    terminal.draw(draw).unwrap();
    let buffer = terminal.backend().buffer();
    (0..height)
        .map(|y| {
            (0..width)
                .flat_map(|x| buffer[(x, y)].symbol().chars())
                .collect()
        })
        .collect()
}

fn text(rows: &[Vec<char>]) -> String {
    rows.iter()
        .map(|r| r.iter().collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

/// The part of `row` from where [`LONG`] starts, checked to be [`LONG`]'s
/// characters in order, at least 20 of them.
fn long_run(row: &str, screen: &str) -> String {
    let start = row
        .find("LONG_")
        .unwrap_or_else(|| panic!("no text on the row {row:?}:\n{screen}"));
    let run = &row[start..];
    assert!(
        LONG.starts_with(run) && run.len() >= 20,
        "the row's text has a hole or a stray cell: {row:?}:\n{screen}"
    );
    run.to_string()
}

/// A borderless list overflowing below: the `▼` row ends with [`LONG`]'s
/// characters up to the hint, the hint, and one blank cell at the screen's
/// right edge.
fn assert_borderless(rows: &[Vec<char>]) {
    let all = text(rows);
    let row = rows
        .iter()
        .find(|r| r.contains(&'▼'))
        .unwrap_or_else(|| panic!("no ▼:\n{all}"));
    let at = row.iter().position(|&c| c == '▼').unwrap();
    assert_eq!(at, row.len() - 2, "the hint's column:\n{all}");
    assert_eq!(row[at + 1], ' ', "text after the hint:\n{all}");
    let before: String = row[..at].iter().collect();
    long_run(&before, &all);
}

/// A list in the box whose top border holds `title`, overflowing below (and
/// above, if `up`): no row inside holds a hint, the hints sit on the borders
/// beside the corners, and each row holding [`LONG`] shows it up to the
/// right border.
fn assert_bordered(rows: &[Vec<char>], title: &str, up: bool) {
    let all = text(rows);
    let top = rows
        .iter()
        .position(|r| r.iter().collect::<String>().contains(title))
        .unwrap_or_else(|| panic!("no box titled {title:?}:\n{all}"));
    let left = rows[top].iter().position(|&c| c == '┌').unwrap();
    let right = rows[top].iter().rposition(|&c| c == '┐').unwrap();
    let bottom = (top + 1..rows.len())
        .find(|&y| rows[y][left] == '└')
        .unwrap_or_else(|| panic!("no bottom border:\n{all}"));
    assert_eq!(
        rows[bottom][right - 1],
        '▼',
        "▼ on the bottom border:\n{all}"
    );
    assert_eq!(
        rows[top][right - 1] == '▲',
        up,
        "▲ on the top border:\n{all}"
    );
    let mut long_rows = 0;
    for row in &rows[top + 1..bottom] {
        let inside: String = row[left + 1..right].iter().collect();
        assert!(
            !inside.contains(['▲', '▼']),
            "a hint inside the box:\n{all}"
        );
        if inside.contains("LONG_") {
            let run = long_run(&inside, &all);
            assert!(inside.ends_with(&run), "{inside:?}");
            long_rows += 1;
        }
    }
    assert!(long_rows > 0, "no row holds the text:\n{all}");
}

// ─── The five borderless lists ───────────────────────────────────────────────

#[test]
fn the_form_field_list() {
    let mut app = app(&module_toml(12, 0));
    app.form_state = app.init_form("m");
    app.screen = Screen::Form;
    let rows = screen(60, 10, |f| pour::tui::form::render(&app, f));
    assert_borderless(&rows);
}

/// The form's input being edited on the `▼` row scrolls inside two fewer
/// cells, so the hint covers neither the value's last characters nor the
/// cursor. Before, the value ran to the edge and `▼` hid the character just
/// typed.
#[test]
fn an_input_edited_on_the_hint_row_keeps_its_end_and_cursor_clear() {
    let mut toml = String::from(
        "[vault]\nbase_path = \"/tmp/vault\"\n\n[modules.m]\nmode = \"create\"\npath = \"M/m.md\"\n",
    );
    for i in 0..12 {
        toml.push_str(&format!(
            "\n[[modules.m.fields]]\nname = \"f{i:02}\"\nfield_type = \"text\"\nprompt = \"F\"\n"
        ));
    }
    let mut app = app(&toml);
    app.screen = Screen::Form;
    let mut checked = false;
    for active in 1..=12 {
        let mut form = app.init_form("m").expect("module m");
        form.active_field = active;
        form.field_values
            .insert(format!("f{:02}", active - 1), LONG.to_string());
        form.cursor_position = LONG.chars().count();
        app.form_state = Some(form);
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(60, 10)).unwrap();
        terminal.draw(|f| pour::tui::form::render(&app, f)).unwrap();
        let cursor = terminal.get_cursor_position().unwrap();
        let buffer = terminal.backend().buffer();
        let rows: Vec<Vec<char>> = (0..10)
            .map(|y| {
                (0..60)
                    .flat_map(|x| buffer[(x, y)].symbol().chars())
                    .collect()
            })
            .collect();
        let all = text(&rows);
        let Some(y) = rows.iter().position(|r| r.contains(&'▼')) else {
            continue;
        };
        let row = &rows[y];
        if !row.iter().collect::<String>().trim_start().starts_with('▸') {
            continue;
        }
        checked = true;
        let at = row.iter().position(|&c| c == '▼').unwrap();
        let before: String = row[..at].iter().collect();
        assert!(
            before.trim_end().ends_with("qponm"),
            "the value's end is hidden on the hint row:\n{all}"
        );
        assert_eq!(usize::from(cursor.y), y, "the cursor's row:\n{all}");
        assert!(
            usize::from(cursor.x) < at,
            "the cursor sits on the hint at x={}:\n{all}",
            cursor.x
        );
    }
    assert!(checked, "no render put the edited input on the ▼ row");
}

#[test]
fn the_dashboard_module_list() {
    let mut toml = String::from("[vault]\nbase_path = \"/tmp/vault\"\n");
    for i in 0..12 {
        toml.push_str(&format!(
            "\n[modules.m{i:02}]\nmode = \"create\"\npath = \"M/m{i}.md\"\ndisplay_name = \"{LONG}\"\n\n[[modules.m{i:02}.fields]]\nname = \"x\"\nfield_type = \"text\"\nprompt = \"X\"\n"
        ));
    }
    let app = app(&toml);
    let rows = screen(60, 12, |f| pour::tui::dashboard::render(&app, f));
    assert_borderless(&rows);
}

#[test]
fn the_vault_settings_list() {
    let _home = StateHome::new_blocking();
    let mut app = app(&module_toml(1, 0));
    let mut state = app.init_vault_configure();
    for setting in &mut state.settings {
        setting.value = LONG.to_string();
    }
    app.configure_state = Some(state);
    // Four settings, and room for three.
    let rows = screen(60, 8, |f| pour::tui::configure::render(&app, f));
    assert_borderless(&rows);
}

#[test]
fn the_configure_field_list() {
    let mut app = app(&module_toml(12, 0));
    app.configure_state = app.init_configure("m");
    app.configure_state.as_mut().unwrap().level = ConfigureLevel::FieldList;
    let rows = screen(60, 10, |f| pour::tui::configure::render(&app, f));
    assert_borderless(&rows);
}

#[test]
fn the_configure_sub_field_list() {
    let mut app = app(&module_toml(0, 12));
    app.configure_state = app.init_configure("m");
    app.configure_state.as_mut().unwrap().level = ConfigureLevel::SubFieldList(0);
    let rows = screen(60, 10, |f| pour::tui::configure::render(&app, f));
    assert_borderless(&rows);
}

// ─── The three bordered lists ────────────────────────────────────────────────

#[test]
fn the_select_dropdown() {
    // #63's repro, with an option wider than the box and more options than
    // the box holds, scrolled so options hide on both sides.
    let toml = format!(
        "[vault]\nbase_path = \"/tmp/vault\"\n\n[modules.m]\nmode = \"create\"\npath = \"M/m.md\"\n\n[[modules.m.fields]]\nname = \"pick\"\nfield_type = \"static_select\"\nprompt = \"Pick\"\noptions = [{}]\n",
        (0..25)
            .map(|i| format!("\"{LONG}{i:02}\""))
            .collect::<Vec<_>>()
            .join(", ")
    );
    let mut app = app(&toml);
    app.form_state = app.init_form("m");
    app.screen = Screen::Form;
    let form = app.form_state.as_mut().unwrap();
    form.active_field = 1;
    form.active_config_idx = Some(0);
    form.field_values
        .insert("pick".to_string(), format!("{LONG}20"));
    form.dropdown_open = true;
    let rows = screen(80, 24, |f| pour::tui::form::render(&app, f));
    assert_bordered(&rows, " Options ", true);
}

#[test]
fn the_path_placeholders_overlay() {
    let mut app = app(&module_toml(12, 0));
    app.configure_state = app.init_configure("m");
    app.configure_state.as_mut().unwrap().help_overlay_open = true;
    let rows = screen(80, 14, |f| pour::tui::configure::render(&app, f));
    assert_bordered(&rows, " Path Placeholders ", false);
}

#[test]
fn the_vault_browser() {
    let mut app = app(&module_toml(1, 0));
    app.configure_state = app.init_configure("m");
    let state = app.configure_state.as_mut().unwrap();
    state.browser_open = true;
    state.browser_state = Some(BrowserState {
        current_path: String::new(),
        entries: (0..20)
            .map(|i| VaultEntry {
                name: format!("{LONG}{i:02}"),
                is_dir: true,
            })
            .collect(),
        selected: 8,
        error: None,
    });
    let rows = screen(60, 12, |f| pour::tui::configure::render(&app, f));
    assert_bordered(&rows, " browse: ", true);
}

/// A browser path long enough to reach the corner keeps its end behind `…`
/// while `▲` shows, so the hint covers none of it. Before, `▲` replaced the
/// title's last visible character.
#[test]
fn a_long_browser_path_keeps_its_end_clear_of_the_up_hint() {
    let mut app = app(&module_toml(1, 0));
    app.configure_state = app.init_configure("m");
    let state = app.configure_state.as_mut().unwrap();
    state.browser_open = true;
    let path = format!("Deep/{LONG}/end9");
    state.browser_state = Some(BrowserState {
        current_path: path,
        entries: (0..20)
            .map(|i| VaultEntry {
                name: format!("d{i:02}"),
                is_dir: true,
            })
            .collect(),
        selected: 15,
        error: None,
    });
    let rows = screen(60, 12, |f| pour::tui::configure::render(&app, f));
    let all = text(&rows);
    let top = rows
        .iter()
        .find(|r| r.iter().collect::<String>().contains(" browse: "))
        .unwrap_or_else(|| panic!("no browser box:\n{all}"));
    let row: String = top.iter().collect();
    let right = top.iter().rposition(|&c| c == '┐').unwrap();
    assert_eq!(top[right - 1], '▲', "▲ on the top border:\n{all}");
    assert!(
        row.contains("…") && row.contains("/end9 "),
        "the path's end is hidden:\n{all}"
    );
}

/// A wide character that would run into the hint's cell is blanked, so the
/// terminal draws the hint rather than skipping its cell as the second half
/// of the character.
#[test]
fn a_wide_character_never_straddles_a_borderless_hint() {
    let mut toml = String::from("[vault]\nbase_path = \"/tmp/vault\"\n");
    for i in 0..12 {
        // `[m000] ` is 7 cells after the 2-cell marker, so the name's
        // 2-cell characters start on odd columns, and one spans columns 57
        // and 58 of 60.
        toml.push_str(&format!(
            "\n[modules.m{i:03}]\nmode = \"create\"\npath = \"M/m{i}.md\"\ndisplay_name = \"{}\"\n\n[[modules.m{i:03}.fields]]\nname = \"x\"\nfield_type = \"text\"\nprompt = \"X\"\n",
            "漢".repeat(40)
        ));
    }
    let app = app(&toml);
    let rows = screen(60, 12, |f| pour::tui::dashboard::render(&app, f));
    let row = rows
        .iter()
        .find(|r| r.contains(&'▼'))
        .unwrap_or_else(|| panic!("no ▼:\n{}", text(&rows)));
    let tail: String = row[53..].iter().collect();
    assert_eq!(tail, "漢 漢  ▼ ", "{}", text(&rows));
}
