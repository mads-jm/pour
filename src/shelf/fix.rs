//! The shelf screen's fixes (spec §8.3, §6.1): one write that puts a flagged
//! note back in the state archive and restock leave.
//!
//! Each fix finds the note again with [`find`] before it writes, so a name in
//! both folders or a log Pour can't read is refused as archive and restock
//! refuse it. Each then checks that the state it fixes is still there. When
//! the note has changed since the screen read it, it writes nothing and says
//! what changed ([`Refusal::Changed`]). Each is at most one
//! [`Transport::rewrite_note`] or one [`Transport::move_note`].

use chrono::NaiveDate;

use super::{Location, Refusal, Refused, archive, check_date, find, read_status};
use crate::config::TemplateConfig;
use crate::output::frontmatter::FrontmatterValue;
use crate::output::note_edit::NoteEdits;
use crate::transport::{RewriteError, Transport};

/// How a fix went wrong. Only `Refused` means nothing changed.
#[derive(Debug)]
pub enum FixError {
    /// Nothing was written and nothing moved.
    Refused(Refused),
    /// Obsidian didn't confirm the rewrite, so the fix may or may not be in
    /// the note at `note`.
    MaybeWritten { note: String, error: RewriteError },
}

impl std::fmt::Display for FixError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FixError::Refused(refused) => write!(f, "{refused}"),
            FixError::MaybeWritten { error, .. } => {
                write!(f, "{error}. The fix may or may not have been written")
            }
        }
    }
}

impl std::error::Error for FixError {}

/// Close the open last row of the archived option `name` listed in `dir`, as
/// archive's rewrite does: put `removed` in its `removed` cell and set the
/// status key to the `archived` value, the count key and `last_removed`.
/// Nothing moves.
///
/// For a note moved into the archive folder by hand. `removed` must be
/// `YYYY-MM-DD`, not after `today`, and not before the open row's `added`.
/// Refused as [`Refusal::Changed`] when the note isn't in the archive folder
/// or its log has no open row.
pub async fn close_row(
    transport: &Transport,
    template: &TemplateConfig,
    dir: &str,
    name: &str,
    removed: &str,
    today: NaiveDate,
) -> Result<(), FixError> {
    let note = find(transport, template, dir, name)
        .await
        .map_err(FixError::Refused)?;
    let refuse = |reason| {
        FixError::Refused(Refused {
            note: note.path().to_string(),
            reason,
        })
    };
    if note.location != Location::Archive {
        return Err(refuse(changed("it is no longer in the archive folder")));
    }
    if note.log.rows.as_ref().is_none_or(Vec::is_empty) {
        return Err(refuse(changed("its log has no rows")));
    }
    if !note.log.is_open() {
        return Err(refuse(changed(&format!(
            "the last row's {:?} cell isn't blank",
            note.removed_column()
        ))));
    }
    let date = check_date(removed, today, note.earliest_removal())
        .map_err(|why| refuse(Refusal::Date(why)))?
        .format("%Y-%m-%d")
        .to_string();
    transport
        .rewrite_note(note.path(), &archive::edits(&note, &date))
        .await
        .map_err(|e| rewrite_failed(note.path(), e))
}

/// Set the status key of the option `name` listed in `dir` to its folder's
/// value: the `shelf` value on the shelf, the `archived` value in the archive
/// folder. Writes that key and nothing else, dropping any trailing comment
/// on it (§10).
///
/// `at` is the folder the caller saw the note in. Refused as
/// [`Refusal::Changed`] when the note is in the other folder now, or its
/// status key is missing or already holds the value.
pub async fn set_status(
    transport: &Transport,
    template: &TemplateConfig,
    dir: &str,
    name: &str,
    at: Location,
) -> Result<(), FixError> {
    let note = find(transport, template, dir, name)
        .await
        .map_err(FixError::Refused)?;
    let refuse = |reason| {
        FixError::Refused(Refused {
            note: note.path().to_string(),
            reason,
        })
    };
    let keys = note.archive.keys();
    if note.location != at {
        return Err(refuse(changed("it is in the other folder now")));
    }
    let value = match at {
        Location::Shelf => keys.shelf(),
        Location::Archive => keys.archived(),
    };
    match read_status(&note.content, note.archive) {
        None => {
            return Err(refuse(changed(&format!(
                "it has no {:?} key",
                keys.status()
            ))));
        }
        Some(found) if found == value => {
            return Err(refuse(changed(&format!(
                "its {:?} key already holds {value:?}",
                keys.status()
            ))));
        }
        Some(_) => {}
    }
    let edits = NoteEdits {
        frontmatter: vec![(
            keys.status().to_string(),
            FrontmatterValue::Text(value.to_string()),
        )],
        table: None,
    };
    transport
        .rewrite_note(note.path(), &edits)
        .await
        .map_err(|e| rewrite_failed(note.path(), e))
}

/// Move the option `name` listed in `dir` from the shelf into the archive
/// folder, writing nothing else: the step a failed archive leaves undone
/// ([`super::ArchiveError::NotMoved`]).
///
/// Refused as [`Refusal::Changed`] unless the note is on the shelf, its
/// status key holds the `archived` value, and its log's last row is closed.
/// The move makes the checks archive's move makes, and a refused move leaves
/// the note where it was.
pub async fn finish_move(
    transport: &Transport,
    template: &TemplateConfig,
    dir: &str,
    name: &str,
) -> Result<(), FixError> {
    let note = find(transport, template, dir, name)
        .await
        .map_err(FixError::Refused)?;
    let refuse = |reason| {
        FixError::Refused(Refused {
            note: note.path().to_string(),
            reason,
        })
    };
    let keys = note.archive.keys();
    if note.location != Location::Shelf {
        return Err(refuse(changed("it is in the archive folder already")));
    }
    if read_status(&note.content, note.archive).as_deref() != Some(keys.archived()) {
        return Err(refuse(changed(&format!(
            "its {:?} key no longer holds {:?}",
            keys.status(),
            keys.archived()
        ))));
    }
    if note.log.last_row().is_none() || note.log.is_open() {
        return Err(refuse(changed("its log's last row isn't closed")));
    }
    transport
        .move_note(&note.shelf_path, &note.archive_path)
        .await
        .map_err(|e| refuse(Refusal::Move(e)))
}

fn changed(what: &str) -> Refusal {
    Refusal::Changed(what.to_string())
}

/// A failed rewrite of `note`: a refusal when it wrote nothing, or
/// [`FixError::MaybeWritten`] when Obsidian didn't confirm it.
fn rewrite_failed(note: &str, error: RewriteError) -> FixError {
    match error {
        error @ RewriteError::MaybeWritten(_) => FixError::MaybeWritten {
            note: note.to_string(),
            error,
        },
        error => FixError::Refused(Refused {
            note: note.to_string(),
            reason: Refusal::Rewrite(error),
        }),
    }
}
