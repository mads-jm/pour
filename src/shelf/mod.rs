//! Archiving and restocking option notes (option-archive spec §6).
//!
//! An archive-enabled template's notes sit in a folder, the shelf, or in that
//! folder's archive child folder. Each note keeps a log table with one row per
//! stay on the shelf. [`archive`] closes the open row and moves the note into
//! the archive folder. [`restock`] adds a row and, from the archive, moves the
//! note back. Each is at most one [`Transport::rewrite_note`] and one
//! [`Transport::move_note`]. The shelf screen's fixes ([`close_row`],
//! [`set_status`], [`finish_move`]) are at most one of either.
//!
//! The TUI dropdown's archive and restock prompts call them (`tui::shelf`).
//! Archive, restock and [`close_row`] take today's date as an argument. None
//! of them uses TUI or server types, so the server can share them later. Every heading, column and key comes from
//! the template's [`ArchiveConfig`].
//!
//! [`seed_new_note`] is the one piece autocreate calls: it gives a note created
//! through an archive-enabled template its log from the start (§6.4).

mod archive;
mod fix;
mod log;
mod restock;

pub use archive::{ArchiveError, archive};
pub use fix::{FixError, close_row, finish_move, set_status};
pub use log::{Log, read_log, read_status};
pub(crate) use restock::AFTER_MOVE_WAITS;
pub use restock::{RestockError, restock};

use chrono::NaiveDate;

use crate::autocreate::{is_iso_date, template_frontmatter_value};
use crate::config::{ArchiveConfig, FieldFormat, TemplateConfig};
use crate::output::frontmatter::FrontmatterValue;
use crate::output::note_edit::{NoteEdits, TableEdit, TableEdits, apply_edits};
use crate::transport::{MoveError, RewriteError, Transport, TransportReadError};

/// Which folder an option's note is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Location {
    /// `<dir>/<name>.md`
    Shelf,
    /// `<dir>/<folder>/<name>.md`
    Archive,
}

/// An option's note, found and read.
///
/// Both operations start by finding the note, and the TUI's restock overlay
/// is drawn from the same value, so a prompt can't offer a date the operation refuses.
#[derive(Debug, Clone)]
pub struct OptionNote<'a> {
    pub location: Location,
    /// `<dir>/<name>.md`, where the note is when it's on the shelf.
    pub shelf_path: String,
    /// `<dir>/<folder>/<name>.md`, where it is when it's archived.
    pub archive_path: String,
    pub log: Log,
    template: &'a TemplateConfig,
    archive: &'a ArchiveConfig,
    content: String,
}

impl OptionNote<'_> {
    /// The note's path in the folder it's in now.
    pub fn path(&self) -> &str {
        match self.location {
            Location::Shelf => &self.shelf_path,
            Location::Archive => &self.archive_path,
        }
    }

    /// The earliest removal date [`archive`] accepts: the open row's `added`,
    /// or with no log yet, the `date` key that will become row 1's `added`.
    /// `None` when that value is blank or isn't a `YYYY-MM-DD` date, and on a
    /// log with no open row, which archive refuses whatever the date.
    pub fn earliest_removal(&self) -> Option<NaiveDate> {
        self.open_added().and_then(iso_date)
    }

    /// The earliest `added` date [`restock`] accepts. When restock closes a
    /// row, that row's `added`, so the row can't end before it began. With no
    /// log on the shelf, that's the `date` key, which becomes row 1's `added`.
    /// When restock closes nothing, the last row's `removed`. `None` when that
    /// value is blank or isn't a `YYYY-MM-DD` date, or there are no rows.
    pub fn earliest_added(&self) -> Option<NaiveDate> {
        if self.closes() {
            self.open_added().and_then(iso_date)
        } else {
            self.log.last_row().and_then(removed).and_then(iso_date)
        }
    }

    /// What restock's prompt starts each restock field at, in column order:
    /// the note's current top-level value, or empty if it has none. A
    /// `format = "date"` field always starts empty, since a new one has a new
    /// date.
    pub fn restock_defaults(&self) -> Vec<(String, String)> {
        self.log
            .restock
            .iter()
            .map(|(field, value)| {
                let value = match self.format(field) {
                    Some(FieldFormat::Date) => String::new(),
                    None => value.clone().unwrap_or_default(),
                };
                (field.clone(), value)
            })
            .collect()
    }

    /// The open row's `added`, or with no log yet, the `date` key that will
    /// become row 1's. `None` on a log with no open row.
    fn open_added(&self) -> Option<&str> {
        match &self.log.rows {
            None => self.log.date.as_deref(),
            Some(_) => self.log.open_row().and_then(added),
        }
    }

    /// Whether restock closes a row. On the shelf it closes the open row, and
    /// with no log, the row 1 it seeds, since that bag is the one on the shelf
    /// now. An archived note's open row, and the row 1 seeded for it, are left
    /// open, because Pour doesn't know when that bag ran out.
    fn closes(&self) -> bool {
        self.location == Location::Shelf && (self.log.rows.is_none() || self.log.is_open())
    }

    fn format(&self, field: &str) -> Option<FieldFormat> {
        self.template
            .fields
            .iter()
            .find(|f| f.name == field)
            .and_then(|f| f.format)
    }

    /// `value` as restock writes `field`'s top-level key: typed by the
    /// template field's type, as autocreate writes it.
    fn frontmatter_value(&self, field: &str, value: &str) -> FrontmatterValue {
        match self.template.fields.iter().find(|f| f.name == field) {
            Some(template_field) => template_frontmatter_value(template_field, value),
            None => FrontmatterValue::Text(value.to_string()),
        }
    }

    /// The log's heading and columns, with `edits` to make to it.
    fn table(&self, edits: Vec<TableEdit>) -> TableEdits {
        log_table(self.archive, edits)
    }

    /// The header of the `removed` column, which is always the last.
    fn removed_column(&self) -> String {
        self.archive.header_row().pop().unwrap_or_default()
    }

    /// Row 1 for a note with no log. See [`Log::seed_row`].
    fn seed_row(&self, removed: &str) -> Vec<String> {
        self.log.seed_row(removed)
    }

    /// The status, count and date keys both operations set. See [`summary`].
    fn summary(
        &self,
        status: &str,
        rows: usize,
        date_key: &str,
        date: &str,
    ) -> Vec<(String, FrontmatterValue)> {
        summary(self.archive, status, rows, date_key, date)
    }
}

/// The log's heading and columns, with `edits` to make to it.
fn log_table(archive: &ArchiveConfig, edits: Vec<TableEdit>) -> TableEdits {
    TableEdits {
        heading: archive.heading().to_string(),
        columns: archive.header_row(),
        edits,
    }
}

/// The status, count and date keys that archive, restock and a new note's
/// seed set. `rows` is the number of rows the log will have after the edit,
/// which is what the count key holds, whatever it said before.
fn summary(
    archive: &ArchiveConfig,
    status: &str,
    rows: usize,
    date_key: &str,
    date: &str,
) -> Vec<(String, FrontmatterValue)> {
    let keys = archive.keys();
    vec![
        (
            keys.status().to_string(),
            FrontmatterValue::Text(status.to_string()),
        ),
        (
            keys.count().to_string(),
            FrontmatterValue::Number(rows as f64),
        ),
        (
            date_key.to_string(),
            FrontmatterValue::Text(date.to_string()),
        ),
    ]
}

/// A new option note's log (spec §6.4, D10): `content`, as autocreate built
/// it, with the status key set to the `shelf` value, the count key to 1 and
/// `last_added` to `added`, and the log heading, header row and one open row
/// below the frontmatter.
///
/// `restock` holds row 1's restock cells in column order, each the field's
/// value as the user typed it or its `default`, or empty. The frontmatter
/// holds the typed form of the same value, so a cell can read `18.0` where
/// the key reads `18`. Row 1's `added` is `added`
/// and its `removed` is blank. The keys and the table go through
/// [`apply_edits`], the code `rewrite_note` uses, so the note reads back as
/// one whose log archive and restock wrote.
pub fn seed_new_note(
    content: &str,
    archive: &ArchiveConfig,
    added: &str,
    restock: Vec<String>,
) -> anyhow::Result<String> {
    let keys = archive.keys();
    let row = std::iter::once(added.to_string())
        .chain(restock)
        .chain(std::iter::once(String::new()))
        .collect();
    let edits = NoteEdits {
        frontmatter: summary(archive, keys.shelf(), 1, keys.last_added(), added),
        table: Some(log_table(archive, vec![TableEdit::Seed(vec![row])])),
    };
    apply_edits(content, &edits)
}

fn added(row: &[String]) -> Option<&str> {
    row.first().map(String::as_str)
}

fn removed(row: &[String]) -> Option<&str> {
    row.last().map(String::as_str)
}

/// Find the option `name` listed in `dir`, on the shelf or in its archive
/// folder, and read its log.
///
/// Refuses, reading nothing, when `template` has no archive table, `name`
/// can't be a file name, or `dir` is itself an archive folder. Refuses after
/// reading when the name is in both folders or neither, or when the note or
/// its log isn't one Pour can edit.
pub async fn find<'a>(
    transport: &Transport,
    template: &'a TemplateConfig,
    dir: &str,
    name: &str,
) -> Result<OptionNote<'a>, Refused> {
    let dir = dir.replace('\\', "/");
    let dir = dir.trim_end_matches('/');
    let file = format!("{name}.md");
    let shelf_path = join(dir, &file);
    let refused = |note: &str, reason| Refused {
        note: note.to_string(),
        reason,
    };

    let Some(archive) = template.archive.as_ref() else {
        return Err(refused(&shelf_path, Refusal::NotArchiveEnabled));
    };
    // A `/` would reach another folder, and over the API a `..` another
    // endpoint.
    if name.trim().is_empty() || name == "." || name == ".." || name.contains(['/', '\\']) {
        return Err(refused(&shelf_path, Refusal::BadName(name.to_string())));
    }
    if dir.rsplit('/').next() == Some(archive.folder()) {
        return Err(refused(
            &shelf_path,
            Refusal::InsideArchive {
                folder: archive.folder().to_string(),
            },
        ));
    }
    let archive_path = join(&join(dir, archive.folder()), &file);

    use TransportReadError::NotFound;
    let on_shelf = transport.read_file(&shelf_path).await;
    let archived = transport.read_file(&archive_path).await;
    let (location, content) = match (on_shelf, archived) {
        (Ok(_), Ok(_)) => {
            return Err(refused(
                &shelf_path,
                Refusal::InBothFolders {
                    archived: archive_path,
                },
            ));
        }
        (Ok(content), Err(NotFound)) => (Location::Shelf, content),
        (Err(NotFound), Ok(content)) => (Location::Archive, content),
        (Err(NotFound), Err(NotFound)) => return Err(refused(&shelf_path, Refusal::NotFound)),
        (Ok(_) | Err(NotFound), Err(e)) => return Err(refused(&archive_path, Refusal::Read(e))),
        (Err(e), _) => return Err(refused(&shelf_path, Refusal::Read(e))),
    };

    let mut note = OptionNote {
        location,
        shelf_path,
        archive_path,
        log: Log::default(),
        template,
        archive,
        content,
    };
    note.log = read_log(&note.content, archive)
        .map_err(|e| refused(note.path(), Refusal::Unreadable(e)))?;
    Ok(note)
}

fn join(dir: &str, file: &str) -> String {
    if dir.is_empty() {
        file.to_string()
    } else {
        format!("{dir}/{file}")
    }
}

/// `value` as a date, if it is a real one written `YYYY-MM-DD`.
pub(crate) fn iso_date(value: &str) -> Option<NaiveDate> {
    if !is_iso_date(value) {
        return None;
    }
    NaiveDate::parse_from_str(value.trim(), "%Y-%m-%d").ok()
}

/// The date an operation was given, if it's one it accepts.
fn check_date(
    value: &str,
    today: NaiveDate,
    earliest: Option<NaiveDate>,
) -> Result<NaiveDate, DateRefusal> {
    let date = iso_date(value).ok_or_else(|| DateRefusal::NotIso(value.to_string()))?;
    if date > today {
        return Err(DateRefusal::InFuture { date, today });
    }
    match earliest {
        Some(earliest) if date < earliest => Err(DateRefusal::TooEarly { date, earliest }),
        _ => Ok(date),
    }
}

/// An archive or restock that changed nothing: no write, no move.
#[derive(Debug)]
pub struct Refused {
    /// The note's vault path.
    pub note: String,
    pub reason: Refusal,
}

/// Why an archive or restock changed nothing.
#[derive(Debug)]
pub enum Refusal {
    /// The template has no `[templates.<n>.archive]` table.
    NotArchiveEnabled,
    /// The option's name can't be a file name in the folder: empty, `.`, `..`,
    /// or holding a `/` or `\`.
    BadName(String),
    /// The folder the option is listed in has the archive folder's name, and
    /// Pour never archives inside an archive.
    InsideArchive { folder: String },
    /// The name is on the shelf and in the archive folder. The path is the
    /// archived copy's.
    InBothFolders { archived: String },
    /// There is no note by this name on the shelf or in the archive folder.
    NotFound,
    /// Archive only: the note is already in the archive folder.
    AlreadyArchived,
    /// Reading the note failed.
    Read(TransportReadError),
    /// The note or its log isn't one Pour can edit: no frontmatter, a table
    /// whose shape it doesn't recognise, the heading twice.
    Unreadable(String),
    /// Archive only: the log has no open row to close. `removed` is that
    /// column's header.
    NoOpenRow { heading: String, removed: String },
    /// The removal or `added` date was refused.
    Date(DateRefusal),
    /// A shelf screen fix only: the note no longer has the state the fix is
    /// for, because it changed after the screen read it. Says what changed.
    Changed(String),
    /// Restock only: the values passed in have no entry for this restock
    /// field. An empty entry is how to blank its key.
    MissingValue { field: String },
    /// Restock only: a value breaks its field's `format`.
    InvalidValue {
        field: String,
        prompt: String,
        hint: &'static str,
    },
    /// The move, or archive's check before its rewrite, was refused.
    Move(MoveError),
    /// The rewrite failed and wrote nothing.
    Rewrite(RewriteError),
}

/// Why a date was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DateRefusal {
    /// Not a real date written `YYYY-MM-DD`.
    NotIso(String),
    /// After today.
    InFuture { date: NaiveDate, today: NaiveDate },
    /// Before the earliest date the note's log allows. See
    /// [`OptionNote::earliest_removal`] and [`OptionNote::earliest_added`].
    TooEarly {
        date: NaiveDate,
        earliest: NaiveDate,
    },
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: nothing changed: {}", self.note, self.reason)
    }
}

impl std::error::Error for Refused {}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refusal::NotArchiveEnabled => write!(f, "its template has no archive table"),
            Refusal::BadName(name) => write!(f, "{name:?} can't be a note's file name"),
            Refusal::InsideArchive { folder } => write!(
                f,
                "it is listed in a folder named '{folder}', the archive folder's own name, and Pour never archives inside an archive"
            ),
            Refusal::InBothFolders { archived } => write!(
                f,
                "the name is in both folders, here and at {archived}. Keep one of the two notes. Run pour shelf to see both"
            ),
            Refusal::NotFound => write!(
                f,
                "there is no note by that name here or in the archive folder"
            ),
            Refusal::AlreadyArchived => write!(f, "it is already in the archive folder"),
            Refusal::Read(e) => write!(f, "couldn't read it: {e}"),
            Refusal::Unreadable(msg) => write!(f, "{msg}"),
            Refusal::NoOpenRow { heading, removed } => write!(
                f,
                "the log under {heading:?} has no open row to close. Clear the last row's {removed:?} cell, or add a row"
            ),
            Refusal::Date(why) => write!(f, "{why}"),
            Refusal::Changed(what) => write!(
                f,
                "the note was edited after the shelf was read, and {what}, so there is nothing to fix"
            ),
            Refusal::MissingValue { field } => write!(
                f,
                "no value was given for restock field '{field}'. Pass an empty one to blank it"
            ),
            Refusal::InvalidValue { prompt, hint, .. } => write!(f, "{prompt}: {hint}"),
            Refusal::Move(e) => write!(f, "{e}"),
            Refusal::Rewrite(e) => write!(f, "{e}"),
        }
    }
}

impl std::fmt::Display for DateRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DateRefusal::NotIso(value) => {
                write!(f, "{value:?} is not a date written YYYY-MM-DD")
            }
            DateRefusal::InFuture { date, today } => {
                write!(f, "{date} is after today, {today}")
            }
            DateRefusal::TooEarly { date, earliest } => write!(
                f,
                "{date} is before {earliest}, the earliest date the note's log allows"
            ),
        }
    }
}
