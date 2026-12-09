pub mod cache;
pub mod field_presets;
pub mod frontmatter_read;
pub mod history;
pub(crate) mod history_legacy;
pub(crate) mod history_summary;
pub mod json_store;
pub mod preset_tree;
pub mod presets;
pub mod wikilink;

use crate::transport::{Transport, VaultEntry};
use cache::Cache;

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
/// endpoint and server autocreate.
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

/// Keep the notes from a directory listing, as stems. Subfolders (such as
/// `archive/`) are not options.
fn note_stems(entries: Vec<VaultEntry>) -> Vec<String> {
    entries
        .into_iter()
        .filter(|e| !e.is_dir && !e.name.is_empty())
        .map(|e| e.name)
        .collect()
}
