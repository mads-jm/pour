pub mod cache;
pub mod field_presets;
pub mod frontmatter_read;
pub mod history;
pub(crate) mod history_legacy;
pub(crate) mod history_summary;
pub mod json_store;
pub mod preset_tree;
pub mod presets;
pub mod recent_options;
pub mod shelf_order;
pub mod wikilink;

use crate::autocreate::{is_existing_option, sanitize_filename};
use crate::config::{ArchiveConfig, Config, FieldConfig};
use crate::transport::{Transport, TransportReadError, VaultEntry};
use cache::Cache;
pub use recent_options::{RecentPick, record_recent};
pub use shelf_order::{FieldOptions, MAX_SHELF_READS, ShelfDate, fetch_field_options};

/// Which tier of the 3-tier fallback answered a [`fetch_options_with_tier`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OptionsTier {
    /// The source folder listed successfully. The list may be empty.
    Transport,
    /// The listing failed and a non-empty cache entry answered.
    Cache,
    /// The listing failed and no cache entry had items.
    Empty,
}

impl OptionsTier {
    /// Wire name used by `GET /api/v1/options` (`tier` field).
    pub fn as_str(self) -> &'static str {
        match self {
            OptionsTier::Transport => "transport",
            OptionsTier::Cache => "cache",
            OptionsTier::Empty => "empty",
        }
    }
}

/// Fetch options for a dynamic select field using a 3-tier fallback:
///
/// 1. **Transport** — list the source folder via the API or filesystem.
/// 2. **Cache** — previously fetched items from `state.json`.
/// 3. **Empty** — an empty vec; the TUI will offer freetext input.
///
/// A successful listing is an answer even when it holds no notes: the cache
/// entry is overwritten with whatever it returned, empty included, and the
/// cache tier fires only when the listing errors (a missing folder, an
/// unreachable API). Otherwise a folder emptied by hand, or by archiving its
/// last note, would serve every option it used to hold.
///
/// Options are `.md` note stems; subfolders and other files are excluded.
/// Both backends produce that shape through `list_directory_entries`, so
/// cached values match regardless of which backend fetched them.
///
/// This is the one listing-plus-cache path for the TUI dropdown, the options
/// endpoint and server autocreate. The first two reach it through
/// [`fetch_field_options`], which puts a field in shelf or recent order
/// after it.
pub async fn fetch_options_with_tier(
    transport: &Transport,
    source_path: &str,
    cache: &mut Cache,
) -> (Vec<String>, OptionsTier) {
    // Tier 1: the transport layer (API or filesystem).
    if let Ok(entries) = transport.list_directory_entries(source_path).await {
        let options = note_stems(entries);
        cache.set(source_path, options.clone());
        return (options, OptionsTier::Transport);
    }

    // Tier 2: fall back to cached data.
    if let Some(items) = cache.get(source_path)
        && !items.is_empty()
    {
        return (items, OptionsTier::Cache);
    }

    // Tier 3: nothing available — caller should offer freetext.
    (Vec::new(), OptionsTier::Empty)
}

/// [`fetch_options_with_tier`] without the tier, for callers that only need
/// the options.
pub async fn fetch_options(
    transport: &Transport,
    source_path: &str,
    cache: &mut Cache,
) -> Vec<String> {
    fetch_options_with_tier(transport, source_path, cache)
        .await
        .0
}

/// The archived note a value names, for a value the on-shelf listing doesn't
/// hold (option-archive spec §6.4, §9).
///
/// Only a field whose `create_template` has an archive table is checked. Any
/// other field returns `Ok(None)` without a request. For one that is, this
/// lists `<source>/<folder>/` through the active transport and returns the
/// first note whose name matches `value` as the on-shelf check matches it:
/// [`is_existing_option`] on the raw value or its [`sanitize_filename`] stem,
/// so case and surrounding spaces don't matter. The name comes back as the
/// folder lists it.
///
/// A missing folder, or a 404 over the API, means nothing is archived. Any
/// other failure is an error: Pour can't rule out a duplicate, so callers
/// create nothing. The `state.json` cache is never read or written, since it
/// holds the on-shelf listing only.
///
/// The folder is the field's `source` plus `archive.folder`, never the
/// archive folder of wherever the template's `path` would put the note. A
/// template that routes into subfolders keeps one archive per subfolder, and
/// those aren't checked.
pub async fn find_archived(
    transport: &Transport,
    config: &Config,
    field: &FieldConfig,
    value: &str,
) -> anyhow::Result<Option<String>> {
    let Some(archive) = config.field_archive(field) else {
        return Ok(None);
    };
    let Some(folder) = archive_folder(field, archive) else {
        return Ok(None);
    };

    let Some(entries) = transport.list_directory_entries_if_present(&folder).await? else {
        return Ok(None);
    };
    let stem = sanitize_filename(value);
    Ok(note_stems(entries).into_iter().find(|name| {
        let listed = std::slice::from_ref(name);
        is_existing_option(value, listed)
            || stem
                .as_deref()
                .is_some_and(|s| is_existing_option(s, listed))
    }))
}

/// An archived option as `Ctrl+E` lists it under the dropdown's on-shelf
/// options (option-archive spec §8.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchivedOption {
    /// The note's name, as its folder lists it.
    pub name: String,
    /// The note's `last_removed` value, under the key `archive.keys` names
    /// for it, when that value is a `YYYY-MM-DD` date.
    pub removed: Option<String>,
}

/// How many archived notes [`list_archived`] reads dates from. The same
/// bound the priors corpus puts on its reads.
pub const MAX_ARCHIVED_READS: usize = 500;

/// Every note in `field`'s archive folder, with its `last_removed` date,
/// newest first ([`sort_archived`]).
///
/// The folder is the one [`find_archived`] reads, and a missing folder, or a
/// 404 over the API, is an empty list. Any other listing failure is an error.
/// Only a field whose `create_template` has an archive table has a folder;
/// any other field gets an empty list without a request.
///
/// After the listing, the first [`MAX_ARCHIVED_READS`] notes in listing order
/// are read one at a time, each with one [`Transport::read_file`], and their
/// frontmatter parsed by Pour's own reader on both transports. The date is
/// read by [`frontmatter_read::date_value`], so a trailing comment doesn't
/// stop it counting. A note past the cap, or one whose read fails, has no
/// date. When a read finds the API unreachable, the notes after it are not read either, so an Obsidian that
/// went away costs one timeout rather than one per note. The `state.json`
/// cache is never read or written.
pub async fn list_archived(
    transport: &Transport,
    config: &Config,
    field: &FieldConfig,
) -> anyhow::Result<Vec<ArchivedOption>> {
    let Some(archive) = config.field_archive(field) else {
        return Ok(Vec::new());
    };
    let Some(folder) = archive_folder(field, archive) else {
        return Ok(Vec::new());
    };
    let Some(entries) = transport.list_directory_entries_if_present(&folder).await? else {
        return Ok(Vec::new());
    };

    let key = archive.keys().last_removed();
    let mut reachable = true;
    let mut options = Vec::new();
    for (i, name) in note_stems(entries).into_iter().enumerate() {
        let mut removed = None;
        if reachable && i < MAX_ARCHIVED_READS {
            match transport.read_file(&format!("{folder}/{name}.md")).await {
                Ok(content) => {
                    let frontmatter = frontmatter_read::parse_frontmatter(&content);
                    removed = frontmatter_read::date_value(&frontmatter, key)
                        .map(|d| d.format("%Y-%m-%d").to_string());
                }
                Err(TransportReadError::Unreachable(_)) => reachable = false,
                Err(_) => {}
            }
        }
        options.push(ArchivedOption { name, removed });
    }
    sort_archived(&mut options);
    Ok(options)
}

/// Archived options in the order `Ctrl+E` shows them: by `removed`, newest
/// first, then those with no date, each group keeping the order it had.
pub fn sort_archived(options: &mut [ArchivedOption]) {
    options.sort_by(|a, b| b.removed.cmp(&a.removed));
}

/// `<source>/<archive.folder>`, the one archive folder a field's options
/// have. `None` for a field without a `source`.
fn archive_folder(field: &FieldConfig, archive: &ArchiveConfig) -> Option<String> {
    let source = field.source.as_deref().filter(|s| !s.is_empty())?;
    let source = source.replace('\\', "/");
    let source = source.trim_end_matches('/');
    Some(if source.is_empty() {
        archive.folder().to_string()
    } else {
        format!("{source}/{}", archive.folder())
    })
}

/// Keep the notes from a directory listing, as stems. Subfolders (such as
/// `archive/`) are not options.
pub(crate) fn note_stems(entries: Vec<VaultEntry>) -> Vec<String> {
    entries
        .into_iter()
        .filter(|e| !e.is_dir && !e.name.is_empty())
        .map(|e| e.name)
        .collect()
}
