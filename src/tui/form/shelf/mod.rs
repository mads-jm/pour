//! Archive and restock from the dropdown (option-archive spec §6, §8.1).
//!
//! `Ctrl+D` on an archive-enabled select's open dropdown opens the date
//! prompt for the highlighted option. `Ctrl+E` there shows the field's
//! archived options under the on-shelf ones ([`archived`]). A typed name that
//! turns out to be archived, or `Enter` on an archived option, opens the D7
//! prompt, whose `r` opens the restock overlay. Each prompt takes every key
//! while it's open, and none of them touches the vault: a confirmed prompt,
//! like the first `Ctrl+E` for a field, returns a [`ShelfAction`], which the
//! event loop runs through [`crate::shelf`] or [`crate::data`] (`tui::shelf`).

pub mod archived;
pub(super) mod key;
pub(super) mod render;

pub(crate) use crate::tui::form::overlays::sub_form::{MIN_HEIGHT, MIN_WIDTH, terminal_fits};
pub(crate) use key::{PromptKey, edit_prompt};
pub use key::{VAULT_UNAVAILABLE, too_small};
pub(crate) use render::render as render_prompt;

use std::collections::HashMap;

use chrono::NaiveDate;

use crate::app::{FormState, SubFormState};
use crate::config::{
    ArchiveConfig, Config, FieldConfig, FieldType, TemplateConfig, TemplateFieldConfig,
    TemplateFieldType,
};

/// The restock overlay's key for its `added` row. No restock field can have
/// it: config load refuses a restock field name holding a `:`.
pub const ADDED_ROW: &str = ":added";

/// An archive or restock prompt, open over the form.
#[derive(Debug)]
pub enum ShelfPrompt {
    /// `Ctrl+D`: the removal date for archiving an option.
    ArchiveDate(DatePrompt),
    /// D7: a typed name is archived. Restock it, use it once, or cancel.
    Archived(ArchivedPrompt),
    /// `r` on the D7 prompt: the new row's `added` and restock values.
    Restock(RestockOverlay),
}

/// The one-line date prompt `Ctrl+D` opens.
#[derive(Debug)]
pub struct DatePrompt {
    pub field_name: String,
    /// The option being archived, as the dropdown lists it.
    pub name: String,
    /// The log's `removed` header, which labels the input.
    pub label: String,
    /// The removal date as typed. Starts as today, `YYYY-MM-DD`.
    pub buffer: String,
    /// Cursor position in `buffer`, as a char index.
    pub cursor: usize,
    /// Why archive refused the last date confirmed.
    pub error: Option<String>,
    /// The box's title. `Archive '<name>'` unless the opener sets another.
    pub title: String,
    /// What the `Enter` hint says it does. `archive` unless set.
    pub confirm: &'static str,
}

impl DatePrompt {
    /// The prompt for archiving `name`: labelled with the log's `removed`
    /// header, holding `today` with the cursor at its end.
    pub fn new(field_name: &str, name: &str, archive: &ArchiveConfig, today: NaiveDate) -> Self {
        let buffer = today.format("%Y-%m-%d").to_string();
        DatePrompt {
            field_name: field_name.to_string(),
            name: name.to_string(),
            label: archive.header_row().pop().unwrap_or_default(),
            cursor: buffer.chars().count(),
            buffer,
            error: None,
            title: format!("Archive '{name}'"),
            confirm: "archive",
        }
    }
}

/// The D7 prompt, for a typed name that matched an archived note.
#[derive(Debug)]
pub struct ArchivedPrompt {
    pub field_name: String,
    /// The archived note's name, as its folder lists it.
    pub name: String,
    /// Whether the terminal was big enough for the restock overlay when the
    /// prompt opened. `r` checks the terminal again as well.
    pub fits: bool,
    /// Why `r` couldn't open the overlay.
    pub error: Option<String>,
}

/// The restock overlay: one row for `added`, then one per restock field.
#[derive(Debug)]
pub struct RestockOverlay {
    pub field_name: String,
    /// The archived note's name, as its folder lists it.
    pub name: String,
    /// The rows as template fields: [`ADDED_ROW`] as a text field under the
    /// log's `added` header, then each restock field's own template field, in
    /// column order. The sub-form's code edits and draws them.
    pub rows: Vec<TemplateFieldConfig>,
    /// The rows' values, keyed by row name, with the active row, the cursor
    /// and the refusal to show.
    pub form: SubFormState,
}

impl RestockOverlay {
    /// The overlay for restocking `name`, with `added` holding `today` and
    /// each restock field holding its entry in `defaults`
    /// ([`crate::shelf::OptionNote::restock_defaults`]), or empty.
    pub fn new(
        field_name: &str,
        name: &str,
        template_name: &str,
        template: &TemplateConfig,
        archive: &ArchiveConfig,
        today: &str,
        defaults: &[(String, String)],
    ) -> Self {
        let text_row = |name: &str, prompt: &str| TemplateFieldConfig {
            name: name.to_string(),
            field_type: TemplateFieldType::Text,
            prompt: prompt.to_string(),
            options: None,
            default: None,
            allow_create: None,
            format: None,
        };
        let added_header = archive.header_row().into_iter().next().unwrap_or_default();
        let rows: Vec<TemplateFieldConfig> = std::iter::once(text_row(ADDED_ROW, &added_header))
            .chain(archive.restock().iter().map(|field| {
                template
                    .fields
                    .iter()
                    .find(|f| &f.name == field)
                    .cloned()
                    .unwrap_or_else(|| text_row(field, field))
            }))
            .collect();

        let mut form = SubFormState::new(
            template_name.to_string(),
            name.to_string(),
            field_name.to_string(),
            &TemplateConfig {
                path: String::new(),
                fields: rows.clone(),
                archive: None,
            },
        );
        for row in &rows {
            let value = if row.name == ADDED_ROW {
                today.to_string()
            } else {
                defaults
                    .iter()
                    .find(|(field, _)| *field == row.name)
                    .map(|(_, value)| value.clone())
                    .unwrap_or_default()
            };
            form.field_values.insert(row.name.clone(), value);
        }
        form.cursor_position = today.chars().count();

        RestockOverlay {
            field_name: field_name.to_string(),
            name: name.to_string(),
            rows,
            form,
        }
    }

    /// The typed `added` date and every restock field's value, a cleared one
    /// as `""`.
    pub fn values(&self) -> (String, HashMap<String, String>) {
        let mut values = self.form.field_values.clone();
        let added = values.remove(ADDED_ROW).unwrap_or_default();
        values.retain(|field, _| self.rows.iter().any(|r| &r.name == field));
        (added, values)
    }
}

/// What the event loop does for a confirmed prompt or a first `Ctrl+E`.
/// Each one reaches the vault through the app's transport.
#[derive(Debug, PartialEq, Eq)]
pub enum ShelfAction {
    /// The date prompt was confirmed: archive `name` on `removed`.
    Archive {
        field_name: String,
        name: String,
        removed: String,
    },
    /// `r` on the D7 prompt: find `name` and open the restock overlay.
    OpenRestock { field_name: String, name: String },
    /// The restock overlay was confirmed.
    Restock {
        field_name: String,
        name: String,
        added: String,
        values: HashMap<String, String>,
    },
    /// The first `Ctrl+E` for a field in this form: list its archived
    /// options with their dates, then show them.
    ListArchived { field_name: String },
}

/// The options the dropdown shows for `field`: all of them, or on an
/// `allow_create` select, those holding its search text, ignoring case.
pub fn listed(form_state: &FormState, field: &FieldConfig) -> Vec<String> {
    let options = form_state
        .field_options
        .get(&field.name)
        .cloned()
        .unwrap_or_default();
    let search = form_state
        .search_buffers
        .get(&field.name)
        .filter(|_| field.allow_create.unwrap_or(false))
        .map(|s| s.to_lowercase())
        .unwrap_or_default();
    if search.is_empty() {
        return options;
    }
    options
        .into_iter()
        .filter(|o| o.to_lowercase().contains(&search))
        .collect()
}

/// Whether `Ctrl+D`, `Ctrl+E` and their footer hints apply to `field`: a `dynamic_select`
/// whose template has an archive table.
pub fn archive_enabled(config: &Config, field: &FieldConfig) -> bool {
    field.field_type == FieldType::DynamicSelect && config.field_archive(field).is_some()
}
