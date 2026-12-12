//! What the shelf screen reads when a shelf opens, and after each operation.
//!
//! Opening lists `<source>/` and `<source>/<archive.folder>/` over the active
//! transport, then reads each listed note with one [`Transport::read_file`],
//! one at a time: over the API, 2 + min(N, 500) + min(M, 500) requests for N
//! on-shelf and M archived notes. The reads are awaited before the screen
//! draws (ADR-003). The `state.json` cache is never read.

use std::collections::HashMap;

use chrono::NaiveDate;

use super::Shelf;
use crate::config::ArchiveConfig;
use crate::data::frontmatter_read::{date_value, parse_frontmatter};
use crate::data::shelf_order::{ShelfDate, shelf_date, sort_shelf};
use crate::data::{ArchivedOption, MAX_ARCHIVED_READS, MAX_SHELF_READS, note_stems, sort_archived};
use crate::shelf::{AFTER_MOVE_WAITS, Location, Log, read_log, read_status};
use crate::transport::{Transport, TransportMode, TransportReadError};

/// Why a listed note wasn't read: it is past [`MAX_SHELF_READS`].
pub const PAST_CAP: &str = "Pour reads at most 500 notes in a folder";
/// Why a listed note wasn't read: an earlier read, in either folder, found the
/// API unreachable.
pub const AFTER_UNREACHABLE: &str = "the vault stopped answering before this note was read";

/// A shelf's two lists, each in the order the screen shows it.
#[derive(Debug, Clone, Default)]
pub struct Lists {
    /// In shelf order (§8.2), as `data::shelf_order` sorts the dropdown.
    pub on_shelf: Vec<Note>,
    /// Newest `last_removed` first, as `Ctrl+E` sorts them.
    pub archived: Vec<Note>,
}

impl Lists {
    /// The note at `index` counting through the on-shelf list, then the
    /// archived one, with the folder it's in.
    pub fn get(&self, index: usize) -> Option<(&Note, Location)> {
        match self.on_shelf.get(index) {
            Some(note) => Some((note, Location::Shelf)),
            None => self
                .archived
                .get(index - self.on_shelf.len())
                .map(|note| (note, Location::Archive)),
        }
    }

    pub fn len(&self) -> usize {
        self.on_shelf.len() + self.archived.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Put `note` in the list for `location`, in its place in that list's
    /// order, after taking any note of the same name out of both lists.
    /// Returns its index as [`Lists::get`] counts.
    pub fn place(&mut self, note: Note, location: Location) -> usize {
        let name = note.name.clone();
        self.on_shelf.retain(|n| n.name != name);
        self.archived.retain(|n| n.name != name);
        match location {
            Location::Shelf => {
                self.on_shelf.push(note);
                sort_on_shelf(&mut self.on_shelf);
                self.on_shelf
                    .iter()
                    .position(|n| n.name == name)
                    .unwrap_or_default()
            }
            Location::Archive => {
                self.archived.push(note);
                sort_by_removed(&mut self.archived);
                self.on_shelf.len()
                    + self
                        .archived
                        .iter()
                        .position(|n| n.name == name)
                        .unwrap_or_default()
            }
        }
    }
}

/// A listed note and what reading it found.
#[derive(Debug, Clone)]
pub struct Note {
    /// As its folder lists it.
    pub name: String,
    pub read: NoteRead,
}

#[derive(Debug, Clone)]
pub enum NoteRead {
    /// Not read, for this reason ([`PAST_CAP`], [`AFTER_UNREACHABLE`]).
    NotRead(&'static str),
    /// The read failed with this message.
    Failed(String),
    Read(Box<ReadNote>),
}

/// What the screen takes from a note it read.
#[derive(Debug, Clone)]
pub struct ReadNote {
    /// The vault path read, which names the note in messages.
    pub path: String,
    /// Its log, or `read_log`'s message when the table can't be read.
    pub log: Result<Log, String>,
    /// The date shelf order sorts it by, from `archive.order`.
    pub shelf_date: Option<ShelfDate>,
    /// Its `last_removed` key, when that's a `YYYY-MM-DD` date.
    pub removed: Option<NaiveDate>,
    /// Its status key, as [`read_status`] reads it.
    pub status: Option<String>,
}

impl Note {
    /// What was read, if the note was.
    pub fn content(&self) -> Option<&ReadNote> {
        match &self.read {
            NoteRead::Read(read) => Some(read),
            _ => None,
        }
    }
}

/// The folder a shelf's notes are in at `location`, as a vault path.
pub fn folder(shelf: &Shelf, archive: &ArchiveConfig, location: Location) -> String {
    match location {
        Location::Shelf => shelf.source.clone(),
        Location::Archive => format!("{}/{}", shelf.source, archive.folder()),
    }
}

/// List and read both of `shelf`'s folders.
///
/// A missing folder, or a 404 over the API, is an empty list. Any other
/// listing failure is the error, and nothing is read. The first 500 notes in
/// each folder are read, in listing order. A note past that isn't read, and
/// nor is any note in either folder after a read that found the API
/// unreachable, so an Obsidian that went away costs one timeout.
pub async fn load(
    transport: &Transport,
    archive: &ArchiveConfig,
    shelf: &Shelf,
) -> Result<Lists, String> {
    let mut names = Vec::new();
    for location in [Location::Shelf, Location::Archive] {
        let folder = folder(shelf, archive, location);
        let listed = transport
            .list_directory_entries_if_present(&folder)
            .await
            .map_err(|e| format!("couldn't list {folder}/: {e:#}"))?;
        names.push(listed.map(note_stems).unwrap_or_default());
    }
    let archived = names.pop().unwrap_or_default();
    let on_shelf = names.pop().unwrap_or_default();

    let mut reachable = true;
    let on_shelf = read_all(
        transport,
        archive,
        shelf,
        on_shelf,
        Location::Shelf,
        &mut reachable,
    )
    .await;
    let archived = read_all(
        transport,
        archive,
        shelf,
        archived,
        Location::Archive,
        &mut reachable,
    )
    .await;
    let mut lists = Lists { on_shelf, archived };
    sort_on_shelf(&mut lists.on_shelf);
    sort_by_removed(&mut lists.archived);
    Ok(lists)
}

async fn read_all(
    transport: &Transport,
    archive: &ArchiveConfig,
    shelf: &Shelf,
    names: Vec<String>,
    location: Location,
    reachable: &mut bool,
) -> Vec<Note> {
    let cap = match location {
        Location::Shelf => MAX_SHELF_READS,
        Location::Archive => MAX_ARCHIVED_READS,
    };
    let folder = folder(shelf, archive, location);
    let mut notes = Vec::with_capacity(names.len());
    for (i, name) in names.into_iter().enumerate() {
        let read = if i >= cap {
            NoteRead::NotRead(PAST_CAP)
        } else if !*reachable {
            NoteRead::NotRead(AFTER_UNREACHABLE)
        } else {
            let path = format!("{folder}/{name}.md");
            let result = transport.read_file(&path).await;
            if matches!(result, Err(TransportReadError::Unreachable(_))) {
                *reachable = false;
            }
            note_read(archive, path, result)
        };
        notes.push(Note { name, read });
    }
    notes
}

/// Read `name` again after an operation left it at `location`.
///
/// Over the API, a 404 is tried again after each of restock's waits for
/// Obsidian to catch up with a move, as restock's own rewrite is: an
/// archive moves the note just before this read.
pub async fn reread(
    transport: &Transport,
    archive: &ArchiveConfig,
    shelf: &Shelf,
    name: &str,
    location: Location,
) -> Note {
    let path = format!("{}/{name}.md", folder(shelf, archive, location));
    let mut result = transport.read_file(&path).await;
    if transport.mode() == TransportMode::Api {
        for wait in AFTER_MOVE_WAITS {
            if !matches!(result, Err(TransportReadError::NotFound)) {
                break;
            }
            tokio::time::sleep(wait).await;
            result = transport.read_file(&path).await;
        }
    }
    Note {
        name: name.to_string(),
        read: note_read(archive, path, result),
    }
}

fn note_read(
    archive: &ArchiveConfig,
    path: String,
    result: Result<String, TransportReadError>,
) -> NoteRead {
    match result {
        Err(e) => NoteRead::Failed(e.to_string()),
        Ok(content) => {
            let frontmatter = parse_frontmatter(&content);
            NoteRead::Read(Box::new(ReadNote {
                log: read_log(&content, archive).map_err(|e| format!("{path}: {e}")),
                shelf_date: shelf_date(&content, &archive.order()),
                removed: date_value(&frontmatter, archive.keys().last_removed()),
                status: read_status(&content, archive),
                path,
            }))
        }
    }
}

/// In shelf order, by [`sort_shelf`]: oldest date first, the undated after
/// them in the order they had.
fn sort_on_shelf(notes: &mut [Note]) {
    let mut keyed: Vec<(String, Option<ShelfDate>)> = notes
        .iter()
        .map(|n| (n.name.clone(), n.content().and_then(|r| r.shelf_date)))
        .collect();
    sort_shelf(&mut keyed);
    follow(notes, keyed.into_iter().map(|(name, _)| name));
}

/// As `Ctrl+E` sorts archived options, by [`sort_archived`]: newest
/// `last_removed` first, the undated after them in the order they had.
fn sort_by_removed(notes: &mut [Note]) {
    let mut keyed: Vec<ArchivedOption> = notes
        .iter()
        .map(|n| ArchivedOption {
            name: n.name.clone(),
            removed: n
                .content()
                .and_then(|r| r.removed)
                .map(|d| d.format("%Y-%m-%d").to_string()),
        })
        .collect();
    sort_archived(&mut keyed);
    follow(notes, keyed.into_iter().map(|o| o.name));
}

/// Sort `notes` into the order of `names`. Names in one folder are unique.
fn follow(notes: &mut [Note], names: impl Iterator<Item = String>) {
    let rank: HashMap<String, usize> = names.enumerate().map(|(i, n)| (n, i)).collect();
    notes.sort_by_key(|n| rank.get(&n.name).copied().unwrap_or(usize::MAX));
}
