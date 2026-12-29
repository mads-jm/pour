//! Archive (spec §6.1): close the open row, then move the note into the
//! archive folder.

use chrono::NaiveDate;

use super::{Location, OptionNote, Refusal, Refused, check_date, find};
use crate::config::TemplateConfig;
use crate::output::note_edit::{NoteEdits, TableEdit};
use crate::transport::{MoveError, RewriteError, Transport};

/// How an archive went wrong. Only `Refused` means nothing changed.
#[derive(Debug)]
pub enum ArchiveError {
    /// Nothing was written and nothing moved.
    Refused(Refused),
    /// Obsidian didn't confirm the rewrite, so Pour didn't move the note. It
    /// may be marked archived while it's still on the shelf.
    MaybeWritten { note: String, error: RewriteError },
    /// The rewrite landed and the move failed: the note is marked archived but
    /// still on the shelf, at `note`.
    NotMoved { note: String, error: MoveError },
}

impl std::fmt::Display for ArchiveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ArchiveError::Refused(refused) => write!(f, "{refused}"),
            ArchiveError::MaybeWritten { error, .. } => write!(
                f,
                "{error}. Pour didn't move it, so it may be marked archived while still on the shelf"
            ),
            ArchiveError::NotMoved { note, error } => write!(
                f,
                "{note} is marked archived but is still on the shelf: {error}"
            ),
        }
    }
}

impl std::error::Error for ArchiveError {}

/// Archive the option `name` listed in `dir`: put `removed` in its open row's
/// `removed` cell, set the status, count and `last_removed` keys, then move it
/// from `<dir>/<name>.md` to `<dir>/<folder>/<name>.md`.
///
/// A note with no log heading gets one, seeded with row 1 (see
/// [`OptionNote::earliest_removal`]). `removed` must be `YYYY-MM-DD`, not after
/// `today`, and not before the open row's `added`.
///
/// Before it writes anything, it checks that the move can happen
/// ([`Transport::check_move`]), so a wrong `base_path` in API mode stops it
/// before the rewrite rather than after.
pub async fn archive(
    transport: &Transport,
    template: &TemplateConfig,
    dir: &str,
    name: &str,
    removed: &str,
    today: NaiveDate,
) -> Result<(), ArchiveError> {
    let note = find(transport, template, dir, name)
        .await
        .map_err(ArchiveError::Refused)?;
    let refuse = |reason| {
        ArchiveError::Refused(Refused {
            note: note.path().to_string(),
            reason,
        })
    };

    if note.location == Location::Archive {
        return Err(refuse(Refusal::AlreadyArchived));
    }
    if note.log.rows.is_some() && !note.log.is_open() {
        return Err(refuse(Refusal::NoOpenRow {
            heading: note.archive.heading().to_string(),
            removed: note.removed_column(),
        }));
    }
    let date = check_date(removed, today, note.earliest_removal())
        .map_err(|why| refuse(Refusal::Date(why)))?
        .format("%Y-%m-%d")
        .to_string();
    let edits = edits(&note, &date);

    transport
        .check_move(&note.shelf_path, &note.archive_path)
        .await
        .map_err(|e| refuse(Refusal::Move(e)))?;
    match transport.rewrite_note(&note.shelf_path, &edits).await {
        Ok(()) => {}
        Err(error @ RewriteError::MaybeWritten(_)) => {
            return Err(ArchiveError::MaybeWritten {
                note: note.shelf_path.clone(),
                error,
            });
        }
        Err(e) => return Err(refuse(Refusal::Rewrite(e))),
    }
    transport
        .move_note(&note.shelf_path, &note.archive_path)
        .await
        .map_err(|error| ArchiveError::NotMoved {
            note: note.shelf_path.clone(),
            error,
        })
}

/// Close the open row with `date`, or seed a closed row 1, and set the keys.
pub(super) fn edits(note: &OptionNote, date: &str) -> NoteEdits {
    let keys = note.archive.keys();
    let (edit, rows) = match &note.log.rows {
        None => (TableEdit::Seed(vec![note.seed_row(date)]), 1),
        Some(rows) => (
            TableEdit::SetCell {
                column: note.removed_column(),
                value: date.to_string(),
            },
            rows.len(),
        ),
    };
    NoteEdits {
        frontmatter: note.summary(keys.archived(), rows, keys.last_removed(), date),
        table: Some(note.table(vec![edit])),
    }
}
