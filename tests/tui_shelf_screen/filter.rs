//! The filter line (§8.3, step 8c): `/` and the line's keys, what matches,
//! the highlight under a filter, the operations and `Esc` with a filter
//! kept, what the screen draws, and that none of it sends a request.

use std::path::Path;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use pour::app::Screen;
use pour::shelf::Location;
use pour::tui::shelf_screen::filter::{Filter, MAX_CHARS, NO_MATCH};
use pour::tui::shelf_screen::{Origin, ScreenAction, ShelfKey};

use crate::common::StateHome;
use crate::flags::{FERN, flagged, select_in};
use crate::obsidian::{Obsidian, Reply};
use crate::render::sweep;
use crate::{
    AMBER, BLUE, CEDAR, Fixture, HARBOUR, JUNIPER, KESTREL, TODAY_ISO, beans, char, key, note,
    shelf_path,
};

/// Type `text` into the open line, each key handled on the screen.
fn type_in(f: &mut Fixture, text: &str) {
    for c in text.chars() {
        assert_eq!(f.press(char(c)), ShelfKey::None, "{c:?}");
    }
}

/// `/`, then `text`.
fn filter(f: &mut Fixture, text: &str) {
    assert_eq!(f.press(char('/')), ShelfKey::None);
    type_in(f, text);
}

/// `/`, `text`, then `Enter` to keep it.
fn keep(f: &mut Fixture, text: &str) {
    filter(f, text);
    f.press(key(KeyCode::Enter));
}

fn line(f: &Fixture) -> &Filter {
    &f.open().filter
}

/// The highlighted note's name, or `None` when nothing is highlighted.
fn lit(f: &Fixture) -> Option<String> {
    let at = f.open().highlight()?;
    Some(f.lists().get(at).unwrap().0.name.clone())
}

/// Whether a list row at 80 by 24 names `name`. The pane names only the
/// highlighted note, so for any other note a row is the list's.
fn drawn(f: &Fixture, name: &str) -> bool {
    f.text(80, 24).iter().any(|l| l.contains(name))
}

fn ctrl(c: char, more: KeyModifiers) -> KeyEvent {
    KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL | more)
}

// ─── The line's keys ─────────────────────────────────────────────────────────

#[tokio::test]
async fn slash_opens_the_line_on_a_listed_shelf_with_no_prompt_only() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&beans());
    // The picker has no filter.
    f.start(&[], Origin::Cli).await;
    assert_eq!(f.press(char('/')), ShelfKey::None);
    assert!(f.app.shelf.as_ref().unwrap().open.is_none());
    assert_eq!(f.app.shelf.as_ref().unwrap().picked, 0);

    f.run(ScreenAction::Open(0)).await;
    assert_eq!(*line(&f), Filter::default());
    f.press(char('/'));
    assert_eq!(
        *line(&f),
        Filter {
            text: String::new(),
            typing: true
        }
    );

    // A prompt takes `/` as it takes every key.
    f.press(key(KeyCode::Esc));
    f.select(AMBER);
    f.act(char('a')).await;
    f.press(char('/'));
    assert!(f.prompt().is_some());
    assert!(!line(&f).typing);

    // A shelf whose listing failed has nothing to filter.
    let mut failed = Fixture::new(
        &beans(),
        Some(|root: &Path| {
            Obsidian::over(root, |r| {
                (r.path == "/vault/Beans/").then_some(Reply::Status(500))
            })
        }),
    );
    failed.open_beans().await;
    failed.press(char('/'));
    assert!(!line(&failed).typing);
    assert_eq!(failed.text(80, 24).last().unwrap(), "q back");
}

#[tokio::test]
async fn the_line_takes_every_printable_key() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&beans());
    f.open_beans().await;
    f.select(AMBER);
    // The shelf's own keys and `q` type, and none acts.
    filter(&mut f, "arfq/ A");
    assert_eq!(line(&f).text, "arfq/ A");
    assert!(f.prompt().is_none());
    assert_eq!(f.app.screen, Screen::Shelf);

    f.press(key(KeyCode::Backspace));
    assert_eq!(line(&f).text, "arfq/ ");
    for _ in 0..10 {
        f.press(key(KeyCode::Backspace));
    }
    assert_eq!(line(&f).text, "");
    assert!(line(&f).typing, "Backspace on an empty line does nothing");

    // Keys with no use in the line do nothing.
    for code in [KeyCode::Left, KeyCode::Right, KeyCode::Home, KeyCode::Tab] {
        f.press(key(code));
    }
    assert_eq!(
        *line(&f),
        Filter {
            text: String::new(),
            typing: true
        }
    );

    // A `Ctrl` letter types nothing. `Ctrl` with `Alt` is AltGr on Windows,
    // and types its character.
    assert_eq!(f.press(ctrl('a', KeyModifiers::NONE)), ShelfKey::None);
    assert_eq!(f.press(ctrl('q', KeyModifiers::NONE)), ShelfKey::None);
    assert_eq!(line(&f).text, "");
    f.press(ctrl('@', KeyModifiers::ALT));
    f.press(KeyEvent::new(KeyCode::Char('B'), KeyModifiers::SHIFT));
    assert_eq!(line(&f).text, "@B");
}

#[tokio::test]
async fn the_line_holds_at_most_100_characters() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&beans());
    f.open_beans().await;
    // Characters, not bytes: `é` is two.
    filter(&mut f, &"é".repeat(MAX_CHARS + 5));
    assert_eq!(line(&f).text, "é".repeat(MAX_CHARS));
    f.press(key(KeyCode::Backspace));
    f.press(char('x'));
    assert_eq!(line(&f).text.chars().count(), MAX_CHARS);
    assert!(line(&f).text.ends_with('x'));
}

#[tokio::test]
async fn enter_keeps_the_filter_and_esc_clears_it() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&beans());
    f.open_beans().await;
    keep(&mut f, "ar");
    assert_eq!(
        *line(&f),
        Filter {
            text: "ar".into(),
            typing: false
        }
    );
    // `/` opens the line holding the kept text, and typing goes on the end.
    filter(&mut f, "b");
    assert_eq!(line(&f).text, "arb");
    // `Esc` clears it and closes the line, and the shelf stays open.
    assert_eq!(f.press(key(KeyCode::Esc)), ShelfKey::None);
    assert_eq!(*line(&f), Filter::default());
    assert_eq!(f.app.screen, Screen::Shelf);
    assert!(f.app.shelf.as_ref().unwrap().open.is_some());

    // `Enter` on an empty line closes it with no filter.
    keep(&mut f, "");
    assert_eq!(*line(&f), Filter::default());
}

// ─── What matches ────────────────────────────────────────────────────────────

#[tokio::test]
async fn a_name_matches_when_it_holds_the_text_ignoring_case() {
    let _home = StateHome::new().await;
    let with = |text: &str| Filter {
        text: text.into(),
        typing: false,
    };
    assert!(with("HILL").matches(AMBER));
    assert!(with("r h").matches(AMBER));
    // Not trimmed.
    assert!(with(" hill").matches(AMBER));
    assert!(!with("hill ").matches(AMBER));
    assert!(with("").matches(AMBER));

    let mut f = Fixture::fs(&beans());
    f.open_beans().await;
    // Both lists narrow with each key.
    filter(&mut f, "aR");
    for name in [CEDAR, HARBOUR] {
        assert!(drawn(&f, name), "{name}");
    }
    for name in [AMBER, BLUE, KESTREL, JUNIPER] {
        assert!(!drawn(&f, name), "{name}");
    }
    type_in(&mut f, "b");
    assert!(drawn(&f, HARBOUR));
    assert!(!drawn(&f, CEDAR));
}

#[tokio::test]
async fn a_list_with_no_match_says_so() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&beans());
    f.open_beans().await;
    filter(&mut f, "harb");
    let text = f.text(80, 24);
    let at = |line: &str| text.iter().position(|l| l == line);
    assert_eq!(
        at(NO_MATCH),
        Some(at("ON SHELF bags added age").unwrap() + 1)
    );
    assert!(!text.iter().any(|l| l == "nothing on the shelf"));

    type_in(&mut f, "zz");
    let text = f.text(80, 24);
    assert_eq!(
        text.iter().filter(|l| *l == NO_MATCH).count(),
        2,
        "{text:#?}"
    );
    assert!(!text.iter().any(|l| l == "nothing archived"));

    // An empty list is still empty under a filter.
    let mut empty = Fixture::fs(&[]);
    empty.open_beans().await;
    filter(&mut empty, "x");
    let text = empty.text(80, 24);
    assert!(
        text.iter().any(|l| l == "nothing on the shelf"),
        "{text:#?}"
    );
    assert!(text.iter().any(|l| l == "nothing archived"), "{text:#?}");
}

#[tokio::test]
async fn columns_hold_still_under_a_filter() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&beans());
    f.open_beans().await;
    // In chars: the highlight's `▸` is one cell and three bytes.
    let column = |f: &Fixture, name: &str, cell: &str| {
        let rows = f.render(80, 24);
        let row = rows.iter().find(|r| r.contains(name)).unwrap().clone();
        row[..row.find(cell).unwrap()].chars().count()
    };
    let date = column(&f, BLUE, "2026-07-09");
    let count = column(&f, BLUE, " 1 ");
    let name = column(&f, BLUE, BLUE);
    // `blue` keeps the shortest name and drops the longest.
    keep(&mut f, "blue");
    assert!(!drawn(&f, HARBOUR));
    assert_eq!(column(&f, BLUE, "2026-07-09"), date);
    assert_eq!(column(&f, BLUE, " 1 "), count);
    assert_eq!(column(&f, BLUE, BLUE), name);

    // The `!` column and the columns a narrow terminal drops follow every
    // note too: with only an unflagged short name left, the age stays
    // dropped and the name stays clear of the mark's column.
    let mut f = Fixture::fs(&[beans(), flagged()].concat());
    f.open_beans().await;
    let before = f.render(40, 24);
    keep(&mut f, "blue");
    let after = f.render(40, 24);
    let row = |rows: &[String]| rows.iter().find(|r| r.contains(BLUE)).unwrap().clone();
    assert_eq!(row(&after), row(&before));
}

/// Opening the line, or typing until nothing matches, leaves the lists the
/// same height, so the columns a short, narrow terminal drops stay dropped
/// and the rest stay. Landing fix for the 8c review's Minor 1: the line took
/// a list row, which could flip the scroll hint's reserve and drop `age`.
#[tokio::test]
async fn opening_the_line_or_matching_nothing_never_moves_a_column() {
    let _home = StateHome::new().await;
    let heading = |rows: &[String]| {
        rows.iter()
            .find(|r| r.contains("ON SHELF"))
            .cloned()
            .unwrap_or_default()
    };
    for notes in [beans(), [beans(), flagged()].concat()] {
        for h in 10..=24 {
            for w in 30..=60 {
                let mut f = Fixture::fs(&notes);
                f.open_beans().await;
                let closed = heading(&f.render(w, h));
                f.press(key(KeyCode::Char('/')));
                assert_eq!(heading(&f.render(w, h)), closed, "{w}x{h}, line open");
                type_in(&mut f, "zz");
                assert_eq!(heading(&f.render(w, h)), closed, "{w}x{h}, no match");
            }
        }
    }
}

// ─── The highlight ───────────────────────────────────────────────────────────

#[tokio::test]
async fn the_highlight_follows_the_filter() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&beans());
    f.open_beans().await;
    f.select(AMBER);
    // Kept while it matches.
    filter(&mut f, "am");
    assert_eq!(lit(&f).as_deref(), Some(AMBER));
    f.press(key(KeyCode::Backspace));
    f.press(key(KeyCode::Backspace));
    // Otherwise the first match, on-shelf list first.
    type_in(&mut f, "j");
    assert_eq!(lit(&f).as_deref(), Some(JUNIPER));
    f.press(key(KeyCode::Backspace));
    assert_eq!(lit(&f).as_deref(), Some(JUNIPER), "it still matches");
    type_in(&mut f, "ar");
    assert_eq!(lit(&f).as_deref(), Some(CEDAR));
}

#[tokio::test]
async fn with_no_match_nothing_is_highlighted_and_a_r_f_do_nothing() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&beans());
    f.open_beans().await;
    f.select(AMBER);
    keep(&mut f, "zz");
    assert_eq!(lit(&f), None);
    // The pane is empty: no note's rollup line.
    let text = f.text(80, 24);
    let rollups = text.iter().filter(|l| l.contains(" bags · ")).count();
    assert_eq!(rollups, 1, "the shelf's only: {text:#?}");
    for c in ['a', 'r', 'f'] {
        assert_eq!(f.press(char(c)), ShelfKey::None, "{c}");
    }
    assert!(f.prompt().is_none());
    // Their hints hide. `/` and `q` stay.
    assert_eq!(text.last().unwrap(), "/ filter q back");
    for code in [KeyCode::Up, KeyCode::Down] {
        f.press(key(code));
        assert_eq!(lit(&f), None);
    }
}

#[tokio::test]
async fn up_and_down_move_through_matching_rows_across_both_lists() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&beans());
    f.open_beans().await;
    // `ar` matches Cedar Row on the shelf and Harbour - El Faro in the
    // archive, past Kestrel.
    filter(&mut f, "ar");
    assert_eq!(lit(&f).as_deref(), Some(CEDAR));
    // In the line.
    f.press(key(KeyCode::Down));
    assert_eq!(lit(&f).as_deref(), Some(HARBOUR));
    f.press(key(KeyCode::Down));
    assert_eq!(lit(&f).as_deref(), Some(HARBOUR));
    f.press(key(KeyCode::Enter));
    assert_eq!(lit(&f).as_deref(), Some(HARBOUR), "Enter keeps the row");
    // Under the kept filter.
    f.press(key(KeyCode::Up));
    assert_eq!(lit(&f).as_deref(), Some(CEDAR));
    f.press(key(KeyCode::Up));
    assert_eq!(lit(&f).as_deref(), Some(CEDAR));
    f.press(key(KeyCode::Down));
    assert_eq!(lit(&f).as_deref(), Some(HARBOUR));
}

#[tokio::test]
async fn a_long_list_scrolls_through_matching_rows() {
    let _home = StateHome::new().await;
    let mut files = beans();
    for i in 0..30 {
        files.push((
            shelf_path(&format!("Extra {i:02}")),
            note("date: 2026-12-01\n", None),
        ));
    }
    let mut f = Fixture::fs(&files);
    f.open_beans().await;
    let ends = |rows: &[String], c: char| rows.iter().any(|r| r.trim_end().ends_with(c));
    assert!(ends(&f.render(80, 24), '▼'));
    // The hints count matching rows: the ten that match fit at 80 by 24.
    keep(&mut f, "extra 1");
    let rows = f.render(80, 24);
    assert!(!ends(&rows, '▼') && !ends(&rows, '▲'), "{rows:#?}");
    // They don't at 80 by 16.
    let rows = f.render(80, 16);
    assert!(ends(&rows, '▼'), "{rows:#?}");
    assert!(!ends(&rows, '▲'), "{rows:#?}");
    assert_eq!(lit(&f).as_deref(), Some("Extra 10"));
    for _ in 0..9 {
        f.press(key(KeyCode::Down));
    }
    assert_eq!(lit(&f).as_deref(), Some("Extra 19"));
    let rows = f.render(80, 16);
    assert!(rows.iter().any(|r| r.contains("▸ Extra 19")), "{rows:#?}");
    assert!(ends(&rows, '▲'), "{rows:#?}");
    // Only matching rows, so none of the others is drawn.
    assert!(
        !rows
            .iter()
            .any(|r| r.contains("Extra 0") || r.contains("Extra 2"))
    );
}

#[tokio::test]
async fn clearing_keeps_the_highlight_or_takes_the_first_row() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&beans());
    f.open_beans().await;
    f.select(KESTREL);
    keep(&mut f, "e");
    assert_eq!(lit(&f).as_deref(), Some(KESTREL));
    f.press(key(KeyCode::Esc));
    assert_eq!(*line(&f), Filter::default());
    assert_eq!(lit(&f).as_deref(), Some(KESTREL));

    // With nothing highlighted, the first row.
    keep(&mut f, "zz");
    f.press(key(KeyCode::Esc));
    assert_eq!(lit(&f).as_deref(), Some(BLUE));
    // The same from inside the line.
    filter(&mut f, "zz");
    f.press(key(KeyCode::Esc));
    assert_eq!(lit(&f).as_deref(), Some(BLUE));
}

// ─── Keys and operations under a kept filter ────────────────────────────────

#[tokio::test]
async fn archive_under_a_filter_keeps_it_and_highlights_the_note() {
    let _home = StateHome::new().await;
    for mut f in Fixture::both(&beans()) {
        f.open_beans().await;
        keep(&mut f, "amber");
        f.archive(AMBER).await;
        assert_eq!(f.status(), None);
        assert!(f.lists().archived.iter().any(|n| n.name == AMBER));
        assert_eq!(line(&f).text, "amber");
        assert_eq!(lit(&f).as_deref(), Some(AMBER));
        let text = f.text(80, 24);
        let row = format!("▸ Amber Hill 2 {TODAY_ISO}");
        assert!(text.contains(&row), "{text:#?}");
        assert!(!drawn(&f, BLUE));
    }
}

#[tokio::test]
async fn restock_from_the_archive_under_a_filter_keeps_it_and_highlights_the_note() {
    let _home = StateHome::new().await;
    for mut f in Fixture::both(&beans()) {
        f.open_beans().await;
        keep(&mut f, "HARB");
        f.restock(HARBOUR).await;
        assert_eq!(f.status(), None);
        assert!(f.lists().on_shelf.iter().any(|n| n.name == HARBOUR));
        assert_eq!(line(&f).text, "HARB");
        assert_eq!(lit(&f).as_deref(), Some(HARBOUR));
        let text = f.text(80, 24);
        let row = format!("▸ Harbour - El Faro 2 {TODAY_ISO} 0d");
        assert!(text.contains(&row), "{text:#?}");
    }
}

/// `pour shelf tea` opens one shelf with no picker. These notes give it
/// something in both lists.
fn teas() -> Vec<(String, String)> {
    let mut files = beans();
    files.push((
        "Teas/Genmai Brook.md".into(),
        "---\ndate: 2026-10-01\n---\n".into(),
    ));
    files.push((
        "Teas/old/Hojicha Point.md".into(),
        "---\ndate: 2026-02-01\n---\n".into(),
    ));
    files
}

#[tokio::test]
async fn esc_with_a_kept_filter_clears_it_and_a_second_esc_goes_back() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&teas());
    f.start(&["tea"], Origin::Cli).await;
    let whole = f.names();
    keep(&mut f, "sen");
    assert_eq!(lit(&f).as_deref(), Some("Sencha"));
    assert!(!drawn(&f, "Hojicha Point"));

    assert_eq!(f.press(key(KeyCode::Esc)), ShelfKey::None);
    assert_eq!(f.app.screen, Screen::Shelf);
    assert_eq!(*line(&f), Filter::default());
    assert_eq!(f.names(), whole);
    for name in ["Sencha", "Genmai Brook", "Hojicha Point"] {
        assert!(drawn(&f, name), "{name}");
    }
    assert_eq!(lit(&f).as_deref(), Some("Sencha"));
    assert_eq!(f.press(key(KeyCode::Esc)), ShelfKey::Quit);
}

#[tokio::test]
async fn q_with_a_kept_filter_goes_back_at_once() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&teas());
    f.start(&["tea"], Origin::Cli).await;
    keep(&mut f, "sen");
    assert_eq!(f.press(char('q')), ShelfKey::Quit);

    f.start(&["tea"], Origin::Dashboard).await;
    keep(&mut f, "sen");
    assert_eq!(f.press(char('q')), ShelfKey::Dashboard);
    assert!(f.app.shelf.is_none(), "the filter went with the screen");
}

#[tokio::test]
async fn leaving_the_shelf_drops_the_filter() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&beans());
    f.open_beans().await;
    keep(&mut f, "ar");
    assert_eq!(f.press(char('q')), ShelfKey::None);
    assert!(
        f.app.shelf.as_ref().unwrap().open.is_none(),
        "on the picker"
    );
    f.act(key(KeyCode::Enter)).await;
    assert_eq!(*line(&f), Filter::default());

    // Two `Esc` with a kept filter: the first clears it, the second goes
    // back to the picker.
    keep(&mut f, "ar");
    assert_eq!(f.press(key(KeyCode::Esc)), ShelfKey::None);
    assert!(f.app.shelf.as_ref().unwrap().open.is_some());
    assert_eq!(f.press(key(KeyCode::Esc)), ShelfKey::None);
    assert!(
        f.app.shelf.as_ref().unwrap().open.is_none(),
        "on the picker"
    );
}

// ─── Counts and requests ─────────────────────────────────────────────────────

#[tokio::test]
async fn the_header_and_the_rollup_ignore_the_filter() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&beans());
    f.open_beans().await;
    keep(&mut f, "harb");
    let text = f.text(80, 24);
    let has = |line: &str| assert!(text.iter().any(|l| l == line), "no {line:?} in {text:#?}");
    has("Shelf · bean · Beans 3 on shelf · 3 archived");
    has("2026: 7 bags · 1730 g · 99 $ · 3 on shelf");
}

#[tokio::test]
async fn a_filter_session_sends_no_request() {
    let _home = StateHome::new().await;
    let mut f = Fixture::api(&beans());
    f.open_beans().await;
    let before = f.requests();
    filter(&mut f, "ar");
    f.render(80, 24);
    for code in [
        KeyCode::Down,
        KeyCode::Up,
        KeyCode::Backspace,
        KeyCode::Enter,
    ] {
        f.press(key(code));
        f.render(80, 24);
    }
    keep(&mut f, "zz");
    f.render(80, 24);
    f.press(key(KeyCode::Down));
    f.press(key(KeyCode::Esc));
    filter(&mut f, "e");
    f.press(key(KeyCode::Esc));
    f.render(80, 24);
    assert_eq!(f.requests(), before);
}

// ─── Drawing ─────────────────────────────────────────────────────────────────

#[tokio::test]
async fn the_open_line_shows_the_text_above_its_keys() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&beans());
    f.open_beans().await;
    f.select(CEDAR);
    filter(&mut f, "ar");
    let text = f.text(80, 24);
    assert_eq!(text[22], "/ ar");
    assert_eq!(text[23], "↑↓ move Enter keep Esc clear");

    // The cursor sits after the text.
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 24)).unwrap();
    terminal
        .draw(|frame| pour::tui::shelf_screen::render(&f.app, frame))
        .unwrap();
    let cursor = terminal.get_cursor_position().unwrap();
    assert_eq!((cursor.x, cursor.y), (5, 22));

    // A kept filter stays on screen, over the shelf's keys.
    f.press(key(KeyCode::Enter));
    let text = f.text(80, 24);
    assert_eq!(text[22], "/ ar");
    assert_eq!(text[23], "a archive r restock / filter q back");
}

#[tokio::test]
async fn a_status_warning_leaves_the_line_in_view() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&beans());
    f.open_beans().await;
    f.app.set_status_warning("something went wrong");
    filter(&mut f, "ar");
    // The warning covers the last row only (`tui::render`). The line is the
    // row above it.
    let text = f.text(80, 24);
    assert_eq!(text[22], "/ ar");
    assert!(f.status().is_some());
}

#[tokio::test]
async fn a_filter_at_the_cap_pushes_no_key_off_the_footer() {
    let _home = StateHome::new().await;
    let long = "Lo".repeat(MAX_CHARS / 2);
    let mut files = beans();
    files.push((shelf_path(&long), note("date: 2026-12-01\n", None)));
    let mut f = Fixture::fs(&files);
    f.open_beans().await;
    filter(&mut f, &long);
    assert_eq!(line(&f).text, long);
    let text = f.text(80, 24);
    assert_eq!(text[23], "↑↓ move Enter keep Esc clear");
    // The end of the text, after `…`, so the cursor stays in view.
    let rows = f.render(80, 24);
    assert!(rows[22].starts_with(" / …"), "{:?}", rows[22]);
    assert!(rows[22].trim_end().ends_with("LoLo"), "{:?}", rows[22]);

    f.press(key(KeyCode::Enter));
    assert_eq!(lit(&f).as_deref(), Some(long.as_str()));
    let text = f.text(80, 24);
    assert_eq!(text[23], "a archive r restock / filter q back");
}

#[tokio::test]
async fn the_line_draws_at_every_size() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&beans());
    f.open_beans().await;
    filter(&mut f, &"x".repeat(MAX_CHARS));
    sweep(&f, "the line open at the cap");
    f.press(key(KeyCode::Enter));
    assert_eq!(lit(&f), None);
    sweep(&f, "a kept filter matching nothing");

    let mut f = Fixture::fs(&flagged());
    f.open_beans().await;
    keep(&mut f, "fern");
    select_in(&mut f, FERN, Location::Archive);
    f.act(char('f')).await;
    assert!(f.prompt().is_some());
    sweep(&f, "a kept filter under the close-row prompt");
}
