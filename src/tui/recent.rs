//! What a TUI save records in `recent_options.json` (option-archive spec
//! §8.2): one [`RecentPick`] per visible `order = "recent"` field whose saved
//! value names an option, for [`crate::data::record_recent`] to write after
//! the save lands.

use std::collections::HashMap;

use crate::autocreate::{AutoCreatedNote, note_vault_path, sanitize_filename};
use crate::config::{Config, FieldConfig, FieldOrder, FieldType};
use crate::data::OptionsTier;
use crate::data::recent_options::{RecentPick, note_stem, recent_key};

/// The picks a save of `module_key` records.
///
/// - `field_values` holds the visible fields only, as the save wrote them.
/// - A value is recorded when it names an option in `field_options` the way
///   [`crate::autocreate::run`] decides a value exists: the value, or its
///   [`sanitize_filename`] stem, equals a listed option ignoring case and
///   surrounding spaces. It is recorded under the list's spelling.
/// - Failing that, a note in `auto_created` at the path autocreate gives the
///   value is recorded under its file stem.
/// - Anything else, such as a use once, records nothing.
///
/// A `static_select` entry is pruned against the field's config `options`. A
/// `dynamic_select` entry is pruned against `field_options` plus the created
/// note's stem, and only when the options came from a listing that answered
/// ([`OptionsTier::Transport`]).
pub fn picks(
    config: &Config,
    module_key: &str,
    field_values: &HashMap<String, String>,
    field_options: &HashMap<String, Vec<String>>,
    options_tiers: &HashMap<String, OptionsTier>,
    auto_created: &[AutoCreatedNote],
) -> Vec<RecentPick> {
    let Some(module) = config.modules.get(module_key) else {
        return Vec::new();
    };
    module
        .fields
        .iter()
        .filter(|field| config.field_order(field) == FieldOrder::Recent)
        .filter_map(|field| {
            let value = field_values
                .get(&field.name)
                .filter(|v| !v.trim().is_empty())?;
            let listed = field_options
                .get(&field.name)
                .map(Vec::as_slice)
                .unwrap_or_default();
            let created = created_stem(field, value, auto_created);
            let name = listed_spelling(value, listed).or_else(|| created.clone())?;
            let keep = match field.field_type {
                FieldType::StaticSelect => Some(field.options.clone().unwrap_or_default()),
                _ if options_tiers.get(&field.name) == Some(&OptionsTier::Transport) => {
                    Some(listed.iter().cloned().chain(created).collect())
                }
                _ => None,
            };
            Some(RecentPick {
                key: recent_key(module_key, &field.name),
                name,
                keep,
            })
        })
        .collect()
}

/// The option in `listed` that `value`, or its sanitized stem, names.
fn listed_spelling(value: &str, listed: &[String]) -> Option<String> {
    let stem = sanitize_filename(value);
    [Some(value), stem.as_deref()]
        .into_iter()
        .flatten()
        .find_map(|v| {
            let wanted = v.trim().to_lowercase();
            listed
                .iter()
                .find(|option| option.trim().to_lowercase() == wanted)
                .cloned()
        })
}

/// The file stem of the note `autocreate::run` created for `value` in this
/// submit, if it created one: the note at `{source}/{stem}.md`.
fn created_stem(
    field: &FieldConfig,
    value: &str,
    auto_created: &[AutoCreatedNote],
) -> Option<String> {
    let source = field.source.as_deref()?;
    let path = note_vault_path(source, &sanitize_filename(value)?);
    auto_created
        .iter()
        .find(|note| note.vault_path == path)
        .map(|note| note_stem(&note.vault_path).to_string())
}
