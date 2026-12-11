//! The history pane's rows and `days`, and the rollups (option-archive spec
//! §8.3). Pure: every date counts to a `today` passed in.

use chrono::{Datelike, NaiveDate};

use super::load::{Lists, Note};
use crate::config::{ArchiveConfig, TemplateConfig, TemplateFieldType};
use crate::shelf::{Location, Log, iso_date};

/// How a log row ends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ends {
    /// Its `removed` cell holds a value, shown as written.
    Removed,
    /// The last row of an on-shelf note, with a blank `removed`: the stay on
    /// the shelf that hasn't ended.
    Open,
    /// A blank `removed` above the last row, or on an archived note's last
    /// row: Pour doesn't know when that stay ended (§6.2).
    Unknown,
}

/// One row of the history pane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryRow {
    /// The cells as `read_table` returns them, `\|` already unescaped:
    /// `added`, each restock field, `removed`.
    pub cells: Vec<String>,
    pub ends: Ends,
    /// `removed − added`, or for an open row `today − added`. An open row's
    /// count never goes below 0, as in the list's age hint. A closed row whose
    /// `removed` is before its `added` keeps its negative count, which the
    /// screen flags. `None` when a date it needs is blank or isn't
    /// `YYYY-MM-DD`, and on an unknown row.
    pub days: Option<i64>,
}

/// The rows the pane shows for `log`, oldest first: the table's rows, or
/// with no log yet the row 1 the lazy seed would write, `removed` blank.
pub fn rows(log: &Log, location: Location, today: NaiveDate) -> Vec<HistoryRow> {
    let cells = log.rows.clone().unwrap_or_else(|| vec![log.seed_row("")]);
    let last = cells.len().saturating_sub(1);
    cells
        .into_iter()
        .enumerate()
        .map(|(i, cells)| {
            let added = cells.first().and_then(|c| iso_date(c));
            let removed = cells.last().map(String::as_str).unwrap_or_default();
            let (ends, days) = if !removed.is_empty() {
                let days = added
                    .zip(iso_date(removed))
                    .map(|(a, r)| (r - a).num_days());
                (Ends::Removed, days)
            } else if i == last && location == Location::Shelf {
                (Ends::Open, added.map(|a| (today - a).num_days().max(0)))
            } else {
                (Ends::Unknown, None)
            };
            HistoryRow { cells, ends, days }
        })
        .collect()
}

/// The number of rows in the note's log. A note with no log heading counts
/// the one row the lazy seed would write. `None` when the log can't be read.
pub fn row_count(log: &Result<Log, String>) -> Option<usize> {
    let log = log.as_ref().ok()?;
    Some(log.rows.as_ref().map_or(1, Vec::len))
}

/// A restock column whose template field is a `number`: its index in a row,
/// and its header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NumberColumn {
    pub index: usize,
    pub header: String,
}

/// The `number` restock columns of `template`'s log, in column order.
pub fn number_columns(template: &TemplateConfig, archive: &ArchiveConfig) -> Vec<NumberColumn> {
    let headers = archive.header_row();
    archive
        .restock()
        .iter()
        .enumerate()
        .filter(|(_, field)| {
            template
                .fields
                .iter()
                .any(|f| &f.name == *field && f.field_type == TemplateFieldType::Number)
        })
        .map(|(i, _)| NumberColumn {
            index: i + 1,
            header: headers.get(i + 1).cloned().unwrap_or_default(),
        })
        .collect()
}

/// One column's total, with the column's header.
#[derive(Debug, Clone, PartialEq)]
pub struct Total {
    pub header: String,
    pub sum: f64,
}

/// Each column's sum over `rows`, of the cells that parse as a finite
/// number. Blank and non-numeric cells are skipped.
fn totals<'a>(
    columns: &[NumberColumn],
    rows: impl Iterator<Item = &'a HistoryRow> + Clone,
) -> Vec<Total> {
    columns
        .iter()
        .map(|column| Total {
            header: column.header.clone(),
            sum: rows
                .clone()
                .filter_map(|row| row.cells.get(column.index))
                .filter_map(|cell| cell.trim().parse::<f64>().ok())
                .filter(|n| n.is_finite())
                .sum(),
        })
        .collect()
}

/// The pane's first line, for one option.
#[derive(Debug, Clone, PartialEq)]
pub struct OptionRollup {
    /// The pane's rows, which is what the count key holds.
    pub rows: usize,
    pub totals: Vec<Total>,
    /// The mean `days` of the rows that end with a `removed` date and have
    /// both dates, rounded to whole days. A row that ends before it starts
    /// is left out, since its count is wrong. `None` when no row is left.
    pub average_days: Option<i64>,
}

pub fn option_rollup(rows: &[HistoryRow], columns: &[NumberColumn]) -> OptionRollup {
    let closed: Vec<i64> = rows
        .iter()
        .filter(|r| r.ends == Ends::Removed)
        .filter_map(|r| r.days)
        .filter(|days| *days >= 0)
        .collect();
    let average_days = (!closed.is_empty())
        .then(|| (closed.iter().sum::<i64>() as f64 / closed.len() as f64).round() as i64);
    OptionRollup {
        rows: rows.len(),
        totals: totals(columns, rows.iter()),
        average_days,
    }
}

/// The footer's line, for the whole shelf.
#[derive(Debug, Clone, PartialEq)]
pub struct ShelfRollup {
    /// `today`'s year.
    pub year: i32,
    /// Rows across both lists whose `added` falls in `year`.
    pub rows: usize,
    /// Each `number` column's total over those rows.
    pub totals: Vec<Total>,
    pub on_shelf: usize,
}

/// The rollup for one shelf. A note with no log counts the seed row the pane
/// shows for it. A note that wasn't read, or whose log can't be read, counts
/// nothing.
pub fn shelf_rollup(lists: &Lists, columns: &[NumberColumn], today: NaiveDate) -> ShelfRollup {
    let notes = lists
        .on_shelf
        .iter()
        .map(|n| (n, Location::Shelf))
        .chain(lists.archived.iter().map(|n| (n, Location::Archive)));
    let this_year: Vec<HistoryRow> = notes
        .filter_map(|(note, location)| Some((log(note)?, location)))
        .flat_map(|(log, location)| rows(log, location, today))
        .filter(|row| {
            row.cells
                .first()
                .and_then(|c| iso_date(c))
                .is_some_and(|d| d.year() == today.year())
        })
        .collect();
    ShelfRollup {
        year: today.year(),
        rows: this_year.len(),
        totals: totals(columns, this_year.iter()),
        on_shelf: lists.on_shelf.len(),
    }
}

fn log(note: &Note) -> Option<&Log> {
    note.content()?.log.as_ref().ok()
}

/// A total as the rollups print it: at most two decimals, trailing zeros
/// dropped, so `680` and `40.5`.
pub fn format_number(n: f64) -> String {
    let text = format!("{n:.2}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" {
        "0".to_string()
    } else {
        text.to_string()
    }
}
