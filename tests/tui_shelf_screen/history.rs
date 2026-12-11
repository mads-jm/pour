//! The history pane's rows and `days`, and the rollups, as pure functions.

use pour::shelf::{Location, Log, read_log};
use pour::tui::shelf_screen::history::{
    Ends, NumberColumn, Total, bag_count, format_number, number_columns, option_rollup, rows,
    shelf_rollup,
};
use pour::tui::shelf_screen::load::load;

use crate::common::StateHome;
use crate::{
    AMBER, BLUE, CEDAR, Fixture, JUNIPER, KESTREL, TODAY, archive_path, beans, config, shelf_path,
};

fn log_of(path: &str) -> Log {
    let config = config();
    let archive = config.templates.as_ref().unwrap()["bean"]
        .archive
        .clone()
        .unwrap();
    let files = beans();
    let content = &files.iter().find(|(p, _)| p == path).unwrap().1;
    read_log(content, &archive).unwrap()
}

fn columns() -> Vec<NumberColumn> {
    let config = config();
    let template = &config.templates.as_ref().unwrap()["bean"];
    number_columns(template, template.archive.as_ref().unwrap())
}

fn total(header: &str, sum: f64) -> Total {
    Total {
        header: header.to_string(),
        sum,
    }
}

#[test]
fn number_columns_are_the_number_restock_fields_under_their_labels() {
    assert_eq!(
        columns(),
        [
            NumberColumn {
                index: 2,
                header: "g".to_string()
            },
            NumberColumn {
                index: 3,
                header: "$".to_string()
            },
        ]
    );
}

#[test]
fn days_count_each_closed_row_and_the_open_one_to_today() {
    let shown = rows(&log_of(&shelf_path(AMBER)), Location::Shelf, TODAY);
    let ends: Vec<_> = shown.iter().map(|r| (r.ends.clone(), r.days)).collect();
    assert_eq!(ends, [(Ends::Removed, Some(18)), (Ends::Open, Some(60))]);
    assert_eq!(shown[1].cells[1], "2026-10-01");
}

/// An open row dated after today (hand-edited, or a clock that moved) shows
/// 0 days, as its list row's age hint does. Closed rows aren't clamped.
#[test]
fn an_open_row_dated_after_today_shows_zero_days() {
    let three_days_before = chrono::NaiveDate::from_ymd_opt(2026, 10, 8).unwrap();
    let shown = rows(
        &log_of(&shelf_path(AMBER)),
        Location::Shelf,
        three_days_before,
    );
    let ends: Vec<_> = shown.iter().map(|r| (r.ends.clone(), r.days)).collect();
    assert_eq!(ends, [(Ends::Removed, Some(18)), (Ends::Open, Some(0))]);
}

#[test]
fn a_blank_removed_above_the_last_row_is_unknown_never_open() {
    let shown = rows(&log_of(&archive_path(KESTREL)), Location::Archive, TODAY);
    let ends: Vec<_> = shown.iter().map(|r| (r.ends.clone(), r.days)).collect();
    assert_eq!(
        ends,
        [
            (Ends::Unknown, None),
            (Ends::Removed, Some(19)),
            (Ends::Removed, Some(31)),
        ]
    );
}

#[test]
fn a_blank_removed_above_the_last_row_is_unknown_on_the_shelf_too() {
    // Kestrel's log, as if moved back to the shelf by hand: only the last
    // row could be the bag in use.
    let shown = rows(&log_of(&archive_path(KESTREL)), Location::Shelf, TODAY);
    assert_eq!(
        (shown[0].ends.clone(), shown[0].days),
        (Ends::Unknown, None)
    );
}

#[test]
fn an_open_last_row_is_unknown_on_an_archived_note() {
    let log = log_of(&shelf_path(AMBER));
    let shown = rows(&log, Location::Archive, TODAY);
    assert_eq!(
        (shown[1].ends.clone(), shown[1].days),
        (Ends::Unknown, None)
    );
}

#[test]
fn a_blank_added_gives_no_days() {
    let shown = rows(&log_of(&shelf_path(CEDAR)), Location::Shelf, TODAY);
    assert_eq!((shown[0].ends.clone(), shown[0].days), (Ends::Open, None));
}

#[test]
fn no_log_shows_the_seed_row_open_on_the_shelf_and_unknown_in_the_archive() {
    let blue = log_of(&shelf_path(BLUE));
    assert!(blue.rows.is_none());
    let shown = rows(&blue, Location::Shelf, TODAY);
    assert_eq!(
        shown[0].cells,
        ["2026-07-09", "07.01.2026", "250", "15", "", ""]
    );
    assert_eq!(
        (shown[0].ends.clone(), shown[0].days),
        (Ends::Open, Some(154))
    );

    let juniper = rows(&log_of(&archive_path(JUNIPER)), Location::Archive, TODAY);
    assert_eq!(juniper[0].cells, ["2025-11-20", "", "200", "", "", ""]);
    assert_eq!(juniper[0].ends, Ends::Unknown);
}

#[test]
fn bag_count_is_the_row_count_one_with_no_log_and_none_when_unreadable() {
    assert_eq!(bag_count(&Ok(log_of(&archive_path(KESTREL)))), Some(3));
    assert_eq!(bag_count(&Ok(log_of(&shelf_path(BLUE)))), Some(1));
    assert_eq!(bag_count(&Err("unreadable".to_string())), None);
}

#[test]
fn the_option_rollup_skips_blank_and_non_numeric_cells_and_unknown_rows() {
    // `g`: 250, blank, 300. `$`: 12, 14, `n/a`. The first row's end is
    // unknown, so only the two closed rows count toward the average.
    let shown = rows(&log_of(&archive_path(KESTREL)), Location::Archive, TODAY);
    let rollup = option_rollup(&shown, &columns());
    assert_eq!(rollup.bags, 3);
    assert_eq!(rollup.totals, [total("g", 550.0), total("$", 26.0)]);
    assert_eq!(rollup.average_days, Some(25));
}

#[test]
fn the_average_rounds_to_whole_days_and_is_left_out_with_no_closed_row() {
    let shown = rows(&log_of(&shelf_path(BLUE)), Location::Shelf, TODAY);
    assert_eq!(option_rollup(&shown, &columns()).average_days, None);

    let mut log = log_of(&archive_path(KESTREL));
    // 19 and 30 days: 24.5 rounds to 25.
    log.rows.as_mut().unwrap()[2][5] = "2026-05-31".to_string();
    let shown = rows(&log, Location::Archive, TODAY);
    assert_eq!(option_rollup(&shown, &columns()).average_days, Some(25));
}

#[tokio::test]
async fn the_shelf_rollup_counts_this_years_rows_across_both_lists() {
    let _home = StateHome::new().await;
    let f = Fixture::fs(&beans());
    let config = config();
    let template = &config.templates.as_ref().unwrap()["bean"];
    let shelf = &pour::tui::shelf_screen::shelves(&config)[0];
    let lists = load(&f.app.transport, template.archive.as_ref().unwrap(), shelf)
        .await
        .unwrap();
    let rollup = shelf_rollup(&lists, &columns(), TODAY);
    // Amber's two rows, Blue's seed row, Harbour's row and Kestrel's three.
    // Cedar's row has no `added`, and Juniper's seed row is from 2025.
    assert_eq!(rollup.year, 2026);
    assert_eq!(rollup.rows, 7);
    assert_eq!(rollup.totals, [total("g", 1730.0), total("$", 99.0)]);
    assert_eq!(rollup.on_shelf, 3);
}

#[test]
fn totals_print_with_at_most_two_decimals() {
    assert_eq!(format_number(680.0), "680");
    assert_eq!(format_number(40.5), "40.5");
    assert_eq!(format_number(0.1 + 0.2), "0.3");
    assert_eq!(format_number(-0.001), "0");
}
