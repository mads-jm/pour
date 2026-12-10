//! Shelf order (option-archive spec §8.2): an archive-enabled field's
//! on-shelf options, oldest first by the dates `archive.order` names.
//!
//! [`fetch_field_options`] is the listing-then-order path that the TUI
//! dropdown and the options endpoint share. It lists through
//! [`fetch_options_with_tier`], then, for a field in shelf order whose
//! listing answered, reads each listed note's frontmatter and sorts. A field
//! in recent order sorts by `recent_options.json` instead
//! ([`super::recent_options`]).

use std::collections::HashMap;

use chrono::NaiveDate;

use super::cache::Cache;
use super::frontmatter_read::{date_value, parse_frontmatter};
use super::recent_options::{load_recent, recent_key, sort_recent};
use super::{OptionsTier, fetch_options_with_tier};
use crate::config::{Config, FieldConfig, FieldOrder};
use crate::transport::{Transport, TransportReadError};

/// How many on-shelf notes [`fetch_field_options`] reads dates from. The same
/// bound [`MAX_ARCHIVED_READS`](super::MAX_ARCHIVED_READS) and the priors
/// corpus use.
pub const MAX_SHELF_READS: usize = 500;

/// The date shelf order sorted an option by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShelfDate {
    pub date: NaiveDate,
    /// The date came from a later `archive.order` key than the first.
    pub fallback: bool,
}

/// A field's options, as [`fetch_field_options`] found them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldOptions {
    /// The option names, in the order the field shows them.
    pub options: Vec<String>,
    /// Which tier of the fallback answered.
    pub tier: OptionsTier,
    /// For a field in shelf order whose listing answered: each option's date,
    /// by name, `None` for an option with no usable date. Empty otherwise.
    pub dates: HashMap<String, Option<ShelfDate>>,
}

/// A `dynamic_select`'s options, through the 3-tier fallback
/// ([`fetch_options_with_tier`] on `source`), in the order the field shows
/// them ([`Config::field_order`]).
///
/// A field in `"listing"` order, and every option from the cache or empty
/// tiers, comes back in the order it came, with no read beyond the listing,
/// except that a field in `"recent"` order is sorted on every tier.
///
/// A field in `"recent"` order sorts by its entries in
/// `recent_options.json` under `module` ([`sort_recent`]): picked options
/// newest first, then the rest in listing order. That reads the local file,
/// never the vault, and fills no `dates`.
///
/// A field in `"shelf"` order whose listing answered gets its options read
/// and sorted: the first [`MAX_SHELF_READS`] notes, in listing order, are
/// read one at a time with one [`Transport::read_file`] each, over the
/// transport that listed them. Each option sorts by the first
/// `archive.order` key holding a `YYYY-MM-DD` date ([`date_value`]), oldest
/// first. Options with no such date, those past the cap and those whose read
/// failed go last. Ties, and the undated, keep listing order. When a read
/// finds the API unreachable, the notes after it aren't read. The
/// `state.json` cache keeps the names in listing order, as
/// [`fetch_options_with_tier`] wrote them.
pub async fn fetch_field_options(
    transport: &Transport,
    config: &Config,
    module: &str,
    field: &FieldConfig,
    source: &str,
    cache: &mut Cache,
) -> FieldOptions {
    let (mut options, tier) = fetch_options_with_tier(transport, source, cache).await;
    if config.field_order(field) == FieldOrder::Recent {
        let recent = load_recent();
        sort_recent(&mut options, recent.get(&recent_key(module, &field.name)));
        return FieldOptions {
            options,
            tier,
            dates: HashMap::new(),
        };
    }
    let archive = match config.field_archive(field) {
        Some(archive)
            if tier == OptionsTier::Transport && config.field_order(field) == FieldOrder::Shelf =>
        {
            archive
        }
        _ => {
            return FieldOptions {
                options,
                tier,
                dates: HashMap::new(),
            };
        }
    };

    let keys = archive.order();
    let folder = source.replace('\\', "/");
    let folder = folder.trim_end_matches('/');
    let mut reachable = true;
    let mut dated = Vec::with_capacity(options.len());
    for (i, name) in options.into_iter().enumerate() {
        let mut date = None;
        if reachable && i < MAX_SHELF_READS {
            let path = if folder.is_empty() {
                format!("{name}.md")
            } else {
                format!("{folder}/{name}.md")
            };
            match transport.read_file(&path).await {
                Ok(content) => date = shelf_date(&content, &keys),
                Err(TransportReadError::Unreachable(_)) => reachable = false,
                Err(_) => {}
            }
        }
        dated.push((name, date));
    }
    sort_shelf(&mut dated);

    let dates = dated.iter().cloned().collect();
    FieldOptions {
        options: dated.into_iter().map(|(name, _)| name).collect(),
        tier,
        dates,
    }
}

/// The date a note sorts by: the first of `keys` whose value is a
/// `YYYY-MM-DD` date.
pub fn shelf_date(note: &str, keys: &[&str]) -> Option<ShelfDate> {
    let frontmatter = parse_frontmatter(note);
    keys.iter().enumerate().find_map(|(i, key)| {
        date_value(&frontmatter, key).map(|date| ShelfDate {
            date,
            fallback: i > 0,
        })
    })
}

/// Options in shelf order: dated ones oldest first, then the undated, each
/// group keeping the order it had.
pub fn sort_shelf(options: &mut [(String, Option<ShelfDate>)]) {
    options.sort_by_key(|(_, date)| (date.is_none(), date.map(|d| d.date)));
}
