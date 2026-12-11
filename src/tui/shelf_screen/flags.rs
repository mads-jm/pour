//! Flags (option-archive spec §8.3, §10): where a note disagrees with its
//! folder or with its own log, and the one fix each state offers.
//!
//! Pure: a flag is judged from what the screen read when the shelf opened or
//! after the last operation, so flags send no request. A note that wasn't
//! read, or whose read failed, has none. Every word comes from the template's
//! archive table and the shelf's folder.

use std::collections::HashSet;

use chrono::NaiveDate;

use super::Shelf;
use super::load::{Lists, Note, folder};
use crate::config::ArchiveConfig;
use crate::shelf::{Location, Log, iso_date};

/// The mark beside a flagged note in its list, and beside a log row that
/// ends before it starts.
pub const MARK: &str = "!";

/// One way a note disagrees with its folder or its log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Flag {
    /// The status key holds `found`, not `expected`, its folder's value. A
    /// note with no status key, or a blank one, isn't flagged.
    Status { found: String, expected: String },
    /// In the archive folder, and the log's last row has a blank `removed`.
    OpenInArchive,
    /// On the shelf, with a log that has no open row: the last row is closed,
    /// or the table has no rows.
    NoneOpen,
    /// The name is listed in both folders.
    BothFolders,
    /// `read_log` refused the log.
    UnreadableLog,
    /// The rows, counted from 0, with both dates and `removed` before
    /// `added`.
    EndsBeforeStarts(Vec<usize>),
    /// In the archive folder, the log's last row ends on `log`, and the
    /// `last_removed` key holds `found`: another date, or `None` when it is
    /// missing or not a date.
    LastRemoved {
        found: Option<NaiveDate>,
        log: NaiveDate,
    },
}

/// The one-key fix for a note's flags.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fix {
    /// Close the open last row of an archived note, with a date.
    CloseRow,
    /// Set the status key to this value, its folder's.
    SetStatus(String),
    /// Move an on-shelf note marked archived, with its last row closed, into
    /// the archive folder.
    FinishMove,
}

/// The names listed in both folders.
pub fn in_both(lists: &Lists) -> HashSet<&str> {
    let archived: HashSet<&str> = lists.archived.iter().map(|n| n.name.as_str()).collect();
    lists
        .on_shelf
        .iter()
        .map(|n| n.name.as_str())
        .filter(|name| archived.contains(name))
        .collect()
}

/// The flags of `note`, listed at `location`. `both` is whether its name is
/// listed in the other folder too.
pub fn flags(note: &Note, location: Location, both: bool, archive: &ArchiveConfig) -> Vec<Flag> {
    let Some(read) = note.content() else {
        return Vec::new();
    };
    let keys = archive.keys();
    let mut flags = Vec::new();
    let expected = match location {
        Location::Shelf => keys.shelf(),
        Location::Archive => keys.archived(),
    };
    if let Some(found) = read.status.as_ref().filter(|found| *found != expected) {
        flags.push(Flag::Status {
            found: found.clone(),
            expected: expected.to_string(),
        });
    }
    let log = read.log.as_ref().ok();
    let rows = log.and_then(|log| log.rows.as_deref());
    if let (Some(log), Some(_)) = (log, rows) {
        match location {
            Location::Archive if log.is_open() => flags.push(Flag::OpenInArchive),
            Location::Shelf if !log.is_open() => flags.push(Flag::NoneOpen),
            _ => {}
        }
    }
    if both {
        flags.push(Flag::BothFolders);
    }
    if read.log.is_err() {
        flags.push(Flag::UnreadableLog);
    }
    if let Some(rows) = rows {
        push_ends_before(&mut flags, rows);
    }
    let last = log
        .and_then(Log::last_row)
        .and_then(|row| row.last())
        .and_then(|cell| iso_date(cell));
    if let (Location::Archive, Some(last)) = (location, last)
        && read.removed != Some(last)
    {
        flags.push(Flag::LastRemoved {
            found: read.removed,
            log: last,
        });
    }
    flags
}

fn push_ends_before(flags: &mut Vec<Flag>, rows: &[Vec<String>]) {
    let backwards: Vec<usize> = rows
        .iter()
        .enumerate()
        .filter(|(_, row)| {
            let date = |cell: Option<&String>| cell.and_then(|c| iso_date(c));
            matches!(
                (date(row.first()), date(row.last())),
                (Some(added), Some(removed)) if removed < added
            )
        })
        .map(|(i, _)| i)
        .collect();
    if !backwards.is_empty() {
        flags.push(Flag::EndsBeforeStarts(backwards));
    }
}

/// The flags of the note at `index` in `lists`, as [`Lists::get`] counts.
pub fn flags_at(lists: &Lists, index: usize, archive: &ArchiveConfig) -> Vec<Flag> {
    let Some((note, location)) = lists.get(index) else {
        return Vec::new();
    };
    let other = match location {
        Location::Shelf => &lists.archived,
        Location::Archive => &lists.on_shelf,
    };
    let both = other.iter().any(|n| n.name == note.name);
    flags(note, location, both, archive)
}

/// The fix for a note with `flags`, listed at `location`, if one exists.
///
/// None for a note in both folders or with an unreadable log, since
/// `shelf::find` refuses both. Otherwise, in order: an archived note with an
/// open row has its row closed. An on-shelf note marked archived, with its
/// last row closed, finishes the move. Any other status flag sets the status
/// to the folder's value. `last_removed`, a row that ends before it starts,
/// and an on-shelf note with no open row have no fix of their own; the last
/// has `r` ([`restock_fixes`]).
pub fn fix(
    note: &Note,
    location: Location,
    flags: &[Flag],
    archive: &ArchiveConfig,
) -> Option<Fix> {
    if flags
        .iter()
        .any(|f| matches!(f, Flag::BothFolders | Flag::UnreadableLog))
    {
        return None;
    }
    if flags.contains(&Flag::OpenInArchive) {
        return Some(Fix::CloseRow);
    }
    let (found, expected) = flags.iter().find_map(|f| match f {
        Flag::Status { found, expected } => Some((found, expected)),
        _ => None,
    })?;
    let last_closed = note
        .content()
        .and_then(|read| read.log.as_ref().ok())
        .is_some_and(|log| log.last_row().is_some() && !log.is_open());
    if location == Location::Shelf && found == archive.keys().archived() && last_closed {
        Some(Fix::FinishMove)
    } else {
        Some(Fix::SetStatus(expected.clone()))
    }
}

/// Whether `r` is the fix: an on-shelf note with no open row and no other
/// flag a fix needs first. Restock there appends a row and closes nothing.
pub fn restock_fixes(flags: &[Flag]) -> bool {
    flags.contains(&Flag::NoneOpen)
        && !flags.iter().any(|f| {
            matches!(
                f,
                Flag::Status { .. } | Flag::BothFolders | Flag::UnreadableLog
            )
        })
}

/// What the footer and the pane call `fix`.
pub fn fix_name(fix: &Fix, archive: &ArchiveConfig) -> String {
    match fix {
        Fix::CloseRow => "close the last row".to_string(),
        Fix::SetStatus(value) => format!("set {} to {value}", archive.keys().status()),
        Fix::FinishMove => format!("move into {}/", archive.folder()),
    }
}

/// `flag` in words, on a note listed at `location` on `shelf`. A flag no
/// fix clears says what to change by hand.
pub fn words(flag: &Flag, location: Location, shelf: &Shelf, archive: &ArchiveConfig) -> String {
    let keys = archive.keys();
    let headers = archive.header_row();
    let added = headers.first().cloned().unwrap_or_default();
    let removed = headers.last().cloned().unwrap_or_default();
    let here = folder(shelf, archive, location);
    match flag {
        Flag::Status { found, expected } => format!(
            "{} is {found:?}, not {expected:?} as in {here}/",
            keys.status()
        ),
        Flag::OpenInArchive => format!("in {here}/, but the last row has no {removed}"),
        Flag::NoneOpen => format!("in {here}/, but no row of the log is open"),
        Flag::BothFolders => format!(
            "in both {}/ and {}/: keep one of the two notes by hand",
            folder(shelf, archive, Location::Shelf),
            folder(shelf, archive, Location::Archive)
        ),
        Flag::UnreadableLog => format!(
            "the log can't be read: fix the table under {:?} by hand",
            archive.heading()
        ),
        Flag::EndsBeforeStarts(rows) => {
            let numbers: Vec<String> = rows.iter().map(|i| (i + 1).to_string()).collect();
            let (which, ends) = match numbers.as_slice() {
                [one] => (format!("row {one}"), "ends before it starts"),
                _ => (
                    format!("rows {}", numbers.join(", ")),
                    "end before they start",
                ),
            };
            format!("{which} {ends}: fix {added} or {removed} by hand")
        }
        Flag::LastRemoved { found, log } => {
            let key = keys.last_removed();
            match found {
                Some(found) => {
                    format!("{key} is {found}, not {log} as in the last row: set it by hand")
                }
                None => format!("{key} isn't {log}, the last row's {removed}: set it by hand"),
            }
        }
    }
}
