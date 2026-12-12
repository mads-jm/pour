//! The screen as drawn: what it shows at 80 by 24, what a narrow terminal
//! drops, and drawing at every size without a panic.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

use pour::tui::shelf_screen::{NO_LOG, Origin};

use crate::common::StateHome;
use crate::obsidian::{Obsidian, Reply};
use crate::{AMBER, BLUE, Fixture, HARBOUR, JUNIPER, KESTREL, beans, char, key};

#[tokio::test]
async fn the_screen_at_80_by_24() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&beans());
    f.open_beans().await;
    f.select(AMBER);
    let text = f.text(80, 24);
    let has = |line: &str| assert!(text.iter().any(|l| l == line), "no {line:?} in {text:#?}");

    has("Shelf · bean · Beans 3 on shelf · 3 archived");
    // Each on-shelf note: bags, the last `added`, and the age: a plain
    // `d`, a fallback `d~`, and no date.
    has("ON SHELF bags added age");
    has("Blue Door 1 2026-07-09 154d~");
    has("▸ Amber Hill 2 2026-10-11 60d");
    has("Cedar Row 1 — —");
    // Each archived note: bags and `last_removed`, or `—`.
    has("ARCHIVED bags finished");
    has("Kestrel 3 2026-06-01");
    has("Harbour - El Faro 1 2026-04-01");
    has("Juniper 1 —");
    // The pane: the rollup, then the log with `days`.
    has("Amber Hill · 2 bags · 590 g · 40 $ · avg 18 days");
    has("added roast_date g $ shop finished days");
    has("2026-04-02 340 18 market 2026-04-20 18");
    has("2026-10-11 2026-10-01 250 22 web 60");
    // The shelf's rollup and the keys.
    has("2026: 7 bags · 1730 g · 99 $ · 3 on shelf");
    has("a archive r restock / filter q back");
}

#[tokio::test]
async fn columns_line_up_across_both_lists() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&beans());
    f.open_beans().await;
    let rows = f.render(80, 24);
    // In chars: the highlight's `▸` is one cell and three bytes.
    let column = |name: &str, cell: &str| {
        let row = rows.iter().find(|r| r.contains(name)).unwrap();
        row[..row.find(cell).unwrap()].chars().count()
    };
    assert_eq!(column(BLUE, "2026-07-09"), column(HARBOUR, "2026-04-01"));
    assert_eq!(column(BLUE, " 1 "), column(KESTREL, " 3 "));
}

#[tokio::test]
async fn a_note_with_no_log_shows_the_seed_row() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&beans());
    f.open_beans().await;
    let text = f.text(80, 24);
    assert_eq!(f.highlighted(), BLUE);
    assert!(
        text.iter()
            .any(|l| l == "Blue Door · 1 bags · 250 g · 15 $"),
        "{text:#?}"
    );
    assert!(text.iter().any(|l| l == NO_LOG), "{text:#?}");
    // Open on the shelf: blank `finished`, days to today.
    assert!(
        text.iter().any(|l| l == "2026-07-09 07.01.2026 250 15 154"),
        "{text:#?}"
    );

    // Unknown in the archive.
    f.select(JUNIPER);
    let text = f.text(80, 24);
    assert!(
        text.iter().any(|l| l == "2025-11-20 200 unknown —"),
        "{text:#?}"
    );
}

#[tokio::test]
async fn an_unknown_removed_shows_as_unknown_with_no_days() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&beans());
    f.open_beans().await;
    f.select(KESTREL);
    let text = f.text(80, 24);
    let has = |line: &str| assert!(text.iter().any(|l| l == line), "no {line:?} in {text:#?}");
    has("Kestrel · 3 bags · 550 g · 26 $ · avg 25 days");
    has("2026-01-05 250 12 web unknown —");
    has("2026-02-01 14 web 2026-02-20 19");
    has("2026-05-01 300 n/a web 2026-06-01 31");
    // `a` doesn't act on an archived note, so it isn't offered.
    has("r restock / filter q back");
}

#[tokio::test]
async fn a_narrow_terminal_drops_columns_before_a_name_is_cut() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&beans());
    f.open_beans().await;
    // At 40 columns the age goes, and the dates and counts stay, clear of
    // the cells the `▼` marking the rows below takes.
    let text = f.text(40, 12);
    assert!(
        text.iter().any(|l| l == "▸ Blue Door 1 2026-07-09"),
        "{text:#?}"
    );
    f.select(HARBOUR);
    let text = f.text(40, 12);
    assert!(
        text.iter()
            .any(|l| l == "▸ Harbour - El Faro 1 2026-04-01▼"),
        "{text:#?}"
    );
    // At 39 the date would meet the hint, so it goes.
    let text = f.text(39, 12);
    assert!(
        text.iter().any(|l| l == "▸ Harbour - El Faro 1 ▼"),
        "{text:#?}"
    );
    // At 30 the dates go too.
    let text = f.text(30, 12);
    assert!(
        text.iter().any(|l| l == "▸ Harbour - El Faro 1 ▼"),
        "{text:#?}"
    );
    // At 20 only the name is left, and it is cut before the hint.
    let text = f.text(20, 12);
    assert!(text.iter().any(|l| l == "▸ Harbour - El Fa▼"), "{text:#?}");
}

#[tokio::test]
async fn a_long_list_scrolls_to_keep_the_highlight_and_marks_hidden_rows() {
    let _home = StateHome::new().await;
    let mut files = beans();
    for i in 0..20 {
        files.push((
            crate::shelf_path(&format!("Extra {i:02}")),
            crate::note("date: 2026-12-01\n", None),
        ));
    }
    let mut f = Fixture::fs(&files);
    f.open_beans().await;
    let rows = f.render(80, 24);
    assert!(
        rows.iter().any(|r| r.trim_end().ends_with('▼')),
        "{rows:#?}"
    );
    f.select(JUNIPER);
    let rows = f.render(80, 24);
    assert!(rows.iter().any(|r| r.contains("▸ Juniper")), "{rows:#?}");
    assert!(
        rows.iter().any(|r| r.trim_end().ends_with('▲')),
        "{rows:#?}"
    );
}

#[tokio::test]
async fn key_hints_shorten_only_below_30_by_10() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&beans());
    f.open_beans().await;
    f.select(AMBER);
    let last = |f: &Fixture, w, h| f.text(w, h).last().unwrap().clone();
    // `/ filter` gives way before `q back` does (8c review, Minor 2).
    assert_eq!(last(&f, 30, 10), "a archive r restock q back");
    assert_eq!(last(&f, 38, 10), "a archive r restock q back");
    assert_eq!(last(&f, 39, 10), "a archive r restock / filter q back");
    assert_eq!(last(&f, 29, 10), "a r / q");
    assert_eq!(last(&f, 30, 9), "a r / q");
}

#[tokio::test]
async fn the_picker_lists_every_shelf() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&beans());
    f.start(&[], Origin::Cli).await;
    let text = f.text(80, 24);
    assert_eq!(text[0], "Shelves");
    assert_eq!(text[2..5], ["▸ bean · Beans", "bean · Gifts", "tea"]);
    assert_eq!(text.last().unwrap(), "↑↓ move Enter open q quit");
    f.start(&[], Origin::Dashboard).await;
    assert_eq!(f.text(80, 24).last().unwrap(), "↑↓ move Enter open q back");
}

/// Draw at every size from 1 by 1 to 120 by 40, failing on any panic.
pub fn sweep(f: &Fixture, what: &str) {
    for width in 1..=120 {
        for height in 1..=40 {
            let drawn = catch_unwind(AssertUnwindSafe(|| {
                let backend = ratatui::backend::TestBackend::new(width, height);
                let mut terminal = ratatui::Terminal::new(backend).unwrap();
                terminal
                    .draw(|frame| pour::tui::shelf_screen::render(&f.app, frame))
                    .unwrap();
            }));
            assert!(drawn.is_ok(), "{what}: a panic at {width}x{height}");
        }
    }
}

#[tokio::test]
async fn the_picker_and_the_shelf_draw_at_every_size() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&beans());
    f.start(&[], Origin::Cli).await;
    sweep(&f, "the picker");
    f.run(pour::tui::shelf_screen::ScreenAction::Open(0)).await;
    sweep(&f, "the shelf");
    f.select(KESTREL);
    sweep(&f, "an archived note");
}

#[tokio::test]
async fn the_prompts_draw_at_every_size() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&beans());
    f.open_beans().await;
    f.select(AMBER);
    f.act(char('a')).await;
    sweep(&f, "the date prompt");
    f.press(key(crossterm::event::KeyCode::Esc));
    f.act(char('r')).await;
    assert!(f.prompt().is_some());
    sweep(&f, "the restock overlay");
}

#[tokio::test]
async fn empty_and_failed_shelves_draw_at_every_size() {
    let _home = StateHome::new().await;
    let mut empty = Fixture::fs(&[]);
    empty.open_beans().await;
    sweep(&empty, "an empty shelf");

    let mut failed = Fixture::new(
        &beans(),
        Some(|root: &Path| {
            Obsidian::over(root, |r| {
                (r.path == "/vault/Beans/").then_some(Reply::Status(500))
            })
        }),
    );
    failed.open_beans().await;
    sweep(&failed, "a listing failure");
}
