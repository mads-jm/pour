//! Recent order (option-archive spec §8.2): `recent_options.json`, which
//! records when each `order = "recent"` field last picked each option, and
//! the sort that puts those options first.
//!
//! The file is one JSON object keyed `"<module>.<field>"`, each value an
//! object from option name to an RFC 3339 timestamp:
//!
//! ```json
//! { "brew.bean": { "Amber Hill": "2026-12-10T08:30:00Z" } }
//! ```
//!
//! It goes through [`JsonStore`], so a write is atomic, and a missing or
//! unparseable file reads as empty. The next write after an unparseable
//! read replaces the file with what that save recorded.

use std::collections::BTreeMap;
use std::path::PathBuf;

use chrono::{DateTime, SecondsFormat, Utc};

use super::json_store::JsonStore;

/// One field's entries: option name to the RFC 3339 time it was last picked.
pub type RecentEntries = BTreeMap<String, String>;

/// The whole file: `"<module>.<field>"` to that field's entries.
pub type RecentOptions = BTreeMap<String, RecentEntries>;

/// The key a field's entries sit under.
pub fn recent_key(module: &str, field: &str) -> String {
    format!("{module}.{field}")
}

/// The file as it is now, empty when it is missing or doesn't parse.
pub fn load_recent() -> RecentOptions {
    store().load()
}

fn store() -> JsonStore<RecentOptions> {
    JsonStore::new(recent_path())
}

fn recent_path() -> PathBuf {
    crate::paths::recent_options_path()
}

/// Put the options `entries` has a usable timestamp for first, newest first,
/// compared as instants. The rest follow in the order they came. Ties keep
/// that order too. Names match exactly.
pub fn sort_recent(options: &mut [String], entries: Option<&RecentEntries>) {
    let Some(entries) = entries else {
        return;
    };
    options.sort_by_key(|name| {
        let picked = entries.get(name).and_then(|t| parse_time(t));
        (picked.is_none(), std::cmp::Reverse(picked))
    });
}

fn parse_time(text: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(text)
        .ok()
        .map(|t| t.with_timezone(&Utc))
}

/// One option a save picked for one field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecentPick {
    /// [`recent_key`] of the field.
    pub key: String,
    /// The option's name, as the field's list spells it.
    pub name: String,
    /// When set, the field's entries for names not in this list are dropped
    /// before `name` is recorded. `None` leaves the other entries alone.
    pub keep: Option<Vec<String>>,
}

/// Record `picks` at `now`: read the file, change only the entries of the
/// fields picked, and write it back. With no picks, nothing is read or
/// written.
///
/// A stored timestamp later than `now` stays, so a capture that syncs late
/// never pushes down a pick made since. The name just recorded always stays,
/// whatever `keep` holds. Entries for other fields, and keys for modules or
/// fields no longer in config, are written back as they were read.
pub fn record_recent(picks: &[RecentPick], now: DateTime<Utc>) -> std::io::Result<()> {
    if picks.is_empty() {
        return Ok(());
    }
    let store = store();
    let mut recent = store.load();
    apply_picks(&mut recent, picks, now);
    store.save(&recent)
}

/// The in-memory half of [`record_recent`].
pub fn apply_picks(recent: &mut RecentOptions, picks: &[RecentPick], now: DateTime<Utc>) {
    for pick in picks {
        let entries = recent.entry(pick.key.clone()).or_default();
        if let Some(keep) = &pick.keep {
            entries.retain(|name, _| *name == pick.name || keep.contains(name));
        }
        let stored_later = entries
            .get(&pick.name)
            .and_then(|t| parse_time(t))
            .is_some_and(|stored| stored > now);
        if !stored_later {
            entries.insert(
                pick.name.clone(),
                now.to_rfc3339_opts(SecondsFormat::Secs, true),
            );
        }
    }
}

/// The name a created note lists under: its `vault_path`'s file name
/// without `.md`.
pub fn note_stem(vault_path: &str) -> &str {
    let file = vault_path.rsplit('/').next().unwrap_or(vault_path);
    file.strip_suffix(".md").unwrap_or(file)
}
