//! Restock (spec §6.2): add a row to the log and, from the archive, move the
//! note back to the shelf first.

use std::collections::HashMap;
use std::time::Duration;

use chrono::NaiveDate;

use super::{Location, OptionNote, Refusal, Refused, check_date, find};
use crate::autocreate::{format_hint, invalid_template_fields};
use crate::config::TemplateConfig;
use crate::output::frontmatter::FrontmatterValue;
use crate::output::note_edit::{NoteEdits, TableEdit, apply_edits};
use crate::transport::{RewriteError, Transport, TransportMode};

/// The waits before each retry of the rewrite right after restock's move,
/// over the API, while Obsidian answers its GET with a 404. Obsidian learns of
/// the rename from its file watcher, and until it has, it doesn't serve the
/// note at its new path. Five attempts in all, with 400 ms of waiting between
/// them.
pub(crate) const AFTER_MOVE_WAITS: [Duration; 4] = [
    Duration::from_millis(40),
    Duration::from_millis(80),
    Duration::from_millis(120),
    Duration::from_millis(160),
];

/// How a restock went wrong. Only `Refused` means nothing changed.
#[derive(Debug)]
pub enum RestockError {
    /// Nothing was written and nothing moved.
    Refused(Refused),
    /// The note came back from the archive, then the rewrite failed and wrote
    /// nothing. It is on the shelf, at `note`, with no new row.
    NoRow { note: String, error: RewriteError },
    /// Obsidian didn't confirm the rewrite, so the new row may or may not be
    /// in the log. `moved` says whether the note came back from the archive
    /// first, which it did if so.
    MaybeWritten {
        note: String,
        moved: bool,
        error: RewriteError,
    },
}

impl std::fmt::Display for RestockError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RestockError::Refused(refused) => write!(f, "{refused}"),
            RestockError::NoRow { note, error } => write!(
                f,
                "{note} is back on the shelf, without a new row in its log: {error}"
            ),
            RestockError::MaybeWritten { error, moved, .. } => {
                write!(f, "{error}. The new row may or may not be in the log")?;
                if *moved {
                    write!(f, ", and the note is back on the shelf")?;
                }
                Ok(())
            }
        }
    }
}

impl std::error::Error for RestockError {}

/// Restock the option `name` listed in `dir`: add a row for `added` and
/// `values`, and set each restock field's top-level key, the status, the count
/// and `last_added`.
///
/// `values` maps restock field names to their new values, and must hold every
/// restock field: a missing one is refused as [`Refusal::MissingValue`]. An
/// empty value writes its key with no value and leaves its cell blank. Other
/// entries are ignored.
///
/// - With no log heading, row 1 is seeded from the note's current keys, its
///   `removed` blank, before the new row.
/// - From the archive, the note moves back to the shelf first, and no row is
///   closed. An open last row, from a move by hand, keeps its blank
///   `removed`, and so does a seeded row 1. Over the API, a 404 on the
///   rewrite's GET right after the move is retried while Obsidian catches up
///   with the rename: up to five attempts, with 400 ms of waiting in all.
/// - On the shelf, the open row, or the seeded row 1, is closed with `added`
///   as its `removed`, and `last_removed` is set to `added`. With no open row,
///   nothing is closed.
///
/// `added` must be `YYYY-MM-DD`, not after `today`, and not before
/// [`OptionNote::earliest_added`].
pub async fn restock(
    transport: &Transport,
    template: &TemplateConfig,
    dir: &str,
    name: &str,
    added: &str,
    values: &HashMap<String, String>,
    today: NaiveDate,
) -> Result<(), RestockError> {
    let note = find(transport, template, dir, name)
        .await
        .map_err(RestockError::Refused)?;
    let refuse = |reason| {
        RestockError::Refused(Refused {
            note: note.path().to_string(),
            reason,
        })
    };

    let date = check_date(added, today, note.earliest_added())
        .map_err(|why| refuse(Refusal::Date(why)))?
        .format("%Y-%m-%d")
        .to_string();
    let values = new_values(&note, values).map_err(refuse)?;
    let checked: HashMap<String, String> = values.iter().cloned().collect();
    if let Some((field, format)) = invalid_template_fields(template, &checked).first() {
        return Err(refuse(Refusal::InvalidValue {
            field: field.name.clone(),
            prompt: field.prompt.clone(),
            hint: format_hint(*format),
        }));
    }
    let edits = edits(&note, &date, &values);

    if note.location == Location::Shelf {
        return match transport.rewrite_note(&note.shelf_path, &edits).await {
            Ok(()) => Ok(()),
            Err(error @ RewriteError::MaybeWritten(_)) => Err(RestockError::MaybeWritten {
                note: note.shelf_path.clone(),
                moved: false,
                error,
            }),
            Err(e) => Err(refuse(Refusal::Rewrite(e))),
        };
    }

    // The move comes first, so an edit the rewrite would refuse is tried here,
    // where refusing still leaves the note where it was.
    if let Err(e) = apply_edits(&note.content, &edits) {
        return Err(refuse(Refusal::Unreadable(e.to_string())));
    }
    transport
        .move_note(&note.archive_path, &note.shelf_path)
        .await
        .map_err(|e| refuse(Refusal::Move(e)))?;
    let note = note.shelf_path;
    match rewrite_after_move(transport, &note, &edits).await {
        Ok(()) => Ok(()),
        Err(error @ RewriteError::MaybeWritten(_)) => Err(RestockError::MaybeWritten {
            note,
            moved: true,
            error,
        }),
        Err(error) => Err(RestockError::NoRow { note, error }),
    }
}

/// [`Transport::rewrite_note`] on a note the move just put at `path`. Over the
/// API, a [`RewriteError::NotFound`], which only the rewrite's GET gives, is
/// retried after each of [`AFTER_MOVE_WAITS`]. The last attempt's result is
/// returned. Nothing else is retried: no other error, and nothing over the
/// filesystem, where the rename is already visible.
async fn rewrite_after_move(
    transport: &Transport,
    path: &str,
    edits: &NoteEdits,
) -> Result<(), RewriteError> {
    let mut result = transport.rewrite_note(path, edits).await;
    if transport.mode() != TransportMode::Api {
        return result;
    }
    for wait in AFTER_MOVE_WAITS {
        if !matches!(result, Err(RewriteError::NotFound(_))) {
            break;
        }
        tokio::time::sleep(wait).await;
        result = transport.rewrite_note(path, edits).await;
    }
    result
}

/// Each restock field's new value, in column order, or the first field with
/// no entry in `values`. A formatted field's value is trimmed, as create trims
/// it.
fn new_values(
    note: &OptionNote,
    values: &HashMap<String, String>,
) -> Result<Vec<(String, String)>, Refusal> {
    note.archive
        .restock()
        .iter()
        .map(|field| {
            let value = values.get(field).ok_or_else(|| Refusal::MissingValue {
                field: field.clone(),
            })?;
            let value = match note.format(field) {
                Some(_) => value.trim(),
                None => value,
            };
            Ok((field.clone(), value.to_string()))
        })
        .collect()
}

/// Seed row 1 if there's no log, close the row restock closes, append the new
/// row, and set the keys.
fn edits(note: &OptionNote, date: &str, values: &[(String, String)]) -> NoteEdits {
    let keys = note.archive.keys();
    let row: Vec<String> = std::iter::once(date.to_string())
        .chain(values.iter().map(|(_, value)| value.clone()))
        .chain(std::iter::once(String::new()))
        .collect();

    let mut table = Vec::new();
    let rows = match &note.log.rows {
        None => {
            table.push(TableEdit::Seed(vec![note.seed_row("")]));
            1
        }
        Some(rows) => rows.len(),
    };
    if note.closes() {
        table.push(TableEdit::SetCell {
            column: note.removed_column(),
            value: date.to_string(),
        });
    }
    table.push(TableEdit::AppendRow(row));

    // Typed as create types template fields: a `number` that reads as one is
    // written bare and normalized. The new row above keeps the value as typed.
    let mut frontmatter: Vec<(String, FrontmatterValue)> = values
        .iter()
        .map(|(field, value)| (field.clone(), note.frontmatter_value(field, value)))
        .collect();
    frontmatter.extend(note.summary(keys.shelf(), rows + 1, keys.last_added(), date));
    // A bag was closed, so the latest `removed` date is this one.
    if note.closes() {
        frontmatter.push((
            keys.last_removed().to_string(),
            FrontmatterValue::Text(date.to_string()),
        ));
    }
    NoteEdits {
        frontmatter,
        table: Some(note.table(table)),
    }
}
