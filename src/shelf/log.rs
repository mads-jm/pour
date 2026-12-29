//! Reading an option note's log, by the rules the rewrite edits it by.

use crate::config::ArchiveConfig;
use crate::output::frontmatter::read_frontmatter_uncommented;
use crate::output::note_edit::read_table;

/// A note's log table and the top-level keys archive and restock read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Log {
    /// The table's rows, oldest first, each cell as it was written: `added`,
    /// the restock fields in config order, then `removed`. `None` when the
    /// note has no log heading yet. `Some` and empty for a header with no rows.
    pub rows: Option<Vec<Vec<String>>>,
    /// The top-level `date` value, if the key is there, without a trailing
    /// comment.
    pub date: Option<String>,
    /// Each restock field's top-level value, in config order, without a
    /// trailing comment. `None` where the key is absent.
    pub restock: Vec<(String, Option<String>)>,
}

impl Log {
    /// The log's last row, if it has one.
    pub fn last_row(&self) -> Option<&[String]> {
        self.rows.as_ref()?.last().map(Vec::as_slice)
    }

    /// The last row, if its `removed` cell is blank. Only the last row can be
    /// open: a blank `removed` above it means the date is unknown.
    pub fn open_row(&self) -> Option<&[String]> {
        self.last_row()
            .filter(|row| row.last().is_some_and(|cell| cell.is_empty()))
    }

    /// Whether the last row is open.
    pub fn is_open(&self) -> bool {
        self.open_row().is_some()
    }

    /// Row 1 for a note with no log, as the lazy seed writes it: `added` from
    /// the `date` key, each restock cell from its top-level key, blank where
    /// a key is absent, then `removed`.
    pub fn seed_row(&self, removed: &str) -> Vec<String> {
        std::iter::once(self.date.clone().unwrap_or_default())
            .chain(
                self.restock
                    .iter()
                    .map(|(_, value)| value.clone().unwrap_or_default()),
            )
            .chain(std::iter::once(removed.to_string()))
            .collect()
    }
}

/// Read the log of the note `content` under `archive`'s heading and columns.
///
/// The table is found and checked by the same code
/// [`Transport::rewrite_note`](crate::transport::Transport::rewrite_note)'s
/// table edits use, so a log this accepts is never refused by the rewrite for
/// its shape, and one the rewrite refuses is refused here too, with the same
/// message.
pub fn read_log(content: &str, archive: &ArchiveConfig) -> Result<Log, String> {
    let rows =
        read_table(content, archive.heading(), &archive.header_row()).map_err(|e| e.to_string())?;
    // `read_table` has already refused a note with no frontmatter. A trailing
    // comment is dropped, since these values are copied into cells and
    // prompts, and `date` bounds a date.
    let frontmatter = read_frontmatter_uncommented(content).unwrap_or_default();
    Ok(Log {
        rows,
        date: frontmatter.get("date").cloned(),
        restock: archive
            .restock()
            .iter()
            .map(|field| (field.clone(), frontmatter.get(field).cloned()))
            .collect(),
    })
}

/// The status key's value in the note `content`, without a trailing comment.
/// `None` when the key is absent or blank, or the note has no frontmatter.
///
/// Pour writes this key but never reads it for state (spec D2). The shelf
/// screen reads it only to flag a note whose key disagrees with its folder,
/// and the status fix to check the key still does.
pub fn read_status(content: &str, archive: &ArchiveConfig) -> Option<String> {
    read_frontmatter_uncommented(content)?
        .remove(archive.keys().status())
        .filter(|value| !value.is_empty())
}
