//! The `[templates.<n>.archive]` table: what it holds, its defaults, and the
//! rules config load checks it against.
//!
//! The archive and restock operations in [`crate::shelf`] read it, and the
//! TUI dropdown runs them. This is the contract they build on: a table that
//! loads is one those operations can act on.

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::config::{Config, FieldConfig, FieldFormat, FieldType, TemplateConfig};
use crate::output::note_edit::{escape_cell, heading_level};

/// Frontmatter keys every template note already has, which the archive keys
/// must not take over.
const RESERVED_KEYS: &[&str] = &["date", "name"];

/// The log's first and last columns, before `labels`.
const ADDED: &str = "added";
const REMOVED: &str = "removed";

/// `[templates.<n>.archive]`: how notes created from a template are archived
/// and restocked.
///
/// Fields are private so callers go through the accessors, which fill in the
/// defaults. Unknown keys are ignored, so a newer config still loads.
#[derive(Debug, Clone, Deserialize)]
pub struct ArchiveConfig {
    folder: Option<String>,
    restock: Option<Vec<String>>,
    heading: Option<String>,
    #[serde(default)]
    labels: BTreeMap<String, String>,
    #[serde(default)]
    keys: ArchiveKeys,
    order: Option<Vec<String>>,
}

/// `[templates.<n>.archive.keys]`: the frontmatter keys archive writes, and the
/// two values it writes into `status`.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ArchiveKeys {
    status: Option<String>,
    shelf: Option<String>,
    archived: Option<String>,
    count: Option<String>,
    last_added: Option<String>,
    last_removed: Option<String>,
}

impl ArchiveConfig {
    /// The child folder archived notes move into. Required, so a config that
    /// loaded always has one.
    pub fn folder(&self) -> &str {
        self.folder.as_deref().unwrap_or_default()
    }

    /// Template fields copied into each log row, in column order. Required,
    /// and may be empty.
    pub fn restock(&self) -> &[String] {
        self.restock.as_deref().unwrap_or_default()
    }

    /// The heading the log table sits under. Default `## Log`.
    pub fn heading(&self) -> &str {
        self.heading.as_deref().unwrap_or("## Log")
    }

    /// Column header overrides, keyed by restock field name, `added` or
    /// `removed`.
    pub fn labels(&self) -> &BTreeMap<String, String> {
        &self.labels
    }

    /// The frontmatter keys and status values, with defaults filled in.
    pub fn keys(&self) -> &ArchiveKeys {
        &self.keys
    }

    /// The shelf order's date keys, first choice first. Default: the
    /// `last_added` key, then `date`.
    pub fn order(&self) -> Vec<&str> {
        match &self.order {
            Some(order) => order.iter().map(String::as_str).collect(),
            None => vec![self.keys.last_added(), "date"],
        }
    }

    /// The log's header row, as `rewrite_note` matches it: `added`, each
    /// restock field in config order, then `removed`, each under its label if
    /// it has one.
    pub fn header_row(&self) -> Vec<String> {
        self.columns()
            .into_iter()
            .map(|(_, h)| h.to_string())
            .collect()
    }

    /// Each column as (the name `labels` keys it by, its header).
    fn columns(&self) -> Vec<(&str, &str)> {
        std::iter::once(ADDED)
            .chain(self.restock().iter().map(String::as_str))
            .chain(std::iter::once(REMOVED))
            .map(|key| (key, self.labels.get(key).map_or(key, String::as_str)))
            .collect()
    }
}

impl ArchiveKeys {
    /// Key mirroring the folder. Default `status`.
    pub fn status(&self) -> &str {
        self.status.as_deref().unwrap_or("status")
    }

    /// Value written into the status key on restock. Default `shelf`.
    pub fn shelf(&self) -> &str {
        self.shelf.as_deref().unwrap_or("shelf")
    }

    /// Value written into the status key on archive. Default `archived`.
    pub fn archived(&self) -> &str {
        self.archived.as_deref().unwrap_or("archived")
    }

    /// Key holding the log's row count. Default `stocked`.
    pub fn count(&self) -> &str {
        self.count.as_deref().unwrap_or("stocked")
    }

    /// Key holding the latest `added` date. Default `last_added`.
    pub fn last_added(&self) -> &str {
        self.last_added.as_deref().unwrap_or("last_added")
    }

    /// Key holding the latest `removed` date. Default `last_removed`.
    pub fn last_removed(&self) -> &str {
        self.last_removed.as_deref().unwrap_or("last_removed")
    }

    /// The four frontmatter key names, as (config key, resolved value).
    fn key_names(&self) -> [(&'static str, &str); 4] {
        [
            ("status", self.status()),
            ("count", self.count()),
            ("last_added", self.last_added()),
            ("last_removed", self.last_removed()),
        ]
    }

    /// All six entries, as (config key, resolved value).
    fn entries(&self) -> [(&'static str, &str); 6] {
        let [status, count, last_added, last_removed] = self.key_names();
        [
            status,
            ("shelf", self.shelf()),
            ("archived", self.archived()),
            count,
            last_added,
            last_removed,
        ]
    }
}

impl Config {
    /// The archive table of the template `field`'s `create_template` names, or
    /// `None`. A field with one is archive-enabled; nothing on the field itself
    /// says so.
    pub fn field_archive(&self, field: &FieldConfig) -> Option<&ArchiveConfig> {
        self.field_archive_template(field)?.archive.as_ref()
    }

    fn field_archive_template(&self, field: &FieldConfig) -> Option<&TemplateConfig> {
        let template = self
            .templates
            .as_ref()?
            .get(field.create_template.as_deref()?)?;
        template.archive.is_some().then_some(template)
    }

    /// The order `field` lists its options in. `"recent"` where it says so,
    /// `"shelf"` on an archive-enabled field unless it says `"listing"` or
    /// `"recent"`, and `"listing"` on every other field.
    pub fn field_order(&self, field: &FieldConfig) -> FieldOrder {
        match field.order.as_deref() {
            Some("listing") => FieldOrder::Listing,
            Some("recent") => FieldOrder::Recent,
            // Load refuses `"shelf"` on a field without an archive table.
            _ if self.field_archive(field).is_some() => FieldOrder::Shelf,
            _ => FieldOrder::Listing,
        }
    }

    /// Why `field`'s `order` key can't load, or `None` when it can (or
    /// isn't there). `"listing"` and `"recent"` load on both select types,
    /// `"shelf"` only on a field whose `create_template` has an archive
    /// table, which a `static_select` never has.
    pub(crate) fn field_order_error(&self, module: &str, field: &FieldConfig) -> Option<String> {
        let order = field.order.as_deref()?;
        let at = format!("module '{module}', field '{}'", field.name);
        if !matches!(
            field.field_type,
            FieldType::DynamicSelect | FieldType::StaticSelect
        ) {
            return Some(format!(
                "{at}: 'order' is only valid on static_select and dynamic_select fields"
            ));
        }
        match order {
            "listing" | "recent" => None,
            "shelf" if self.field_archive(field).is_some() => None,
            "shelf" => Some(format!(
                "{at}: order = \"shelf\" needs a create_template whose template has an archive table"
            )),
            other => Some(format!(
                "{at}: order '{other}' is not \"shelf\", \"recent\" or \"listing\""
            )),
        }
    }

    /// One warning per `archive.order` entry Pour can't expect a date in:
    /// anything but `date`, the `last_added` and `last_removed` keys as
    /// `archive.keys` names them, and the template's `format = "date"`
    /// fields. Notes would never sort by such a key, unless it happened to
    /// hold a `YYYY-MM-DD` value. Templates are taken in name order.
    pub fn archive_order_warnings(&self) -> Vec<String> {
        let Some(templates) = &self.templates else {
            return Vec::new();
        };
        let mut names: Vec<&String> = templates.keys().collect();
        names.sort();

        let mut warnings = Vec::new();
        for name in names {
            let template = &templates[name];
            let Some(archive) = &template.archive else {
                continue;
            };
            let keys = archive.keys();
            for entry in archive.order.iter().flatten() {
                let is_date_field = template
                    .fields
                    .iter()
                    .any(|f| f.name == *entry && f.format == Some(FieldFormat::Date));
                let sortable = entry == "date"
                    || entry == keys.last_added()
                    || entry == keys.last_removed()
                    || is_date_field;
                if !sortable {
                    warnings.push(format!(
                        "template '{name}', archive.order: '{entry}' is not 'date', archive.keys.last_added, archive.keys.last_removed or a format = \"date\" field of this template; Pour only sorts by YYYY-MM-DD dates"
                    ));
                }
            }
        }
        warnings
    }

    /// One warning per archive-enabled field whose `source` isn't the folder
    /// of its template's `path`. Notes the template creates would never show
    /// up in that field's dropdown, and archive would look in the wrong place.
    ///
    /// Templated folders (`{{token}}` or a strftime `%`) are skipped, as
    /// [`Config::check_paths`] skips them.
    pub fn archive_source_warnings(&self) -> Vec<String> {
        let mut module_keys: Vec<&String> = self.modules.keys().collect();
        module_keys.sort();

        let mut warnings = Vec::new();
        for module_key in module_keys {
            for field in &self.modules[module_key].fields {
                let (Some(template), Some(source)) =
                    (self.field_archive_template(field), field.source.as_deref())
                else {
                    continue;
                };
                // The same skips `check_paths` makes: a template path can hold
                // strftime, a `source` can't.
                let folder = template_folder(&template.path);
                if folder.contains("{{") || folder.contains('%') || source.contains("{{") {
                    continue;
                }
                if normalize_folder(source) != normalize_folder(&folder) {
                    warnings.push(format!(
                        "module '{module_key}', field '{}': source '{source}' is not the folder of template '{}' ('{folder}'); notes the template creates won't be listed here, and archive will look in the wrong folder",
                        field.name,
                        field.create_template.as_deref().unwrap_or_default(),
                    ));
                }
            }
        }
        warnings
    }
}

/// Everything before the last `/` of a template `path`, with `\` read as `/`.
fn template_folder(path: &str) -> String {
    let path = path.replace('\\', "/");
    path.rsplit_once('/')
        .map_or(String::new(), |(folder, _)| folder.to_string())
}

/// A folder as Pour compares two of them: `\` read as `/`, trailing `/`
/// trimmed.
pub(crate) fn normalize_folder(path: &str) -> String {
    path.replace('\\', "/").trim_end_matches('/').to_string()
}

impl ArchiveConfig {
    /// Push one error per broken rule onto `errors`, each naming the template
    /// and the key.
    pub(crate) fn validate(&self, name: &str, template: &TemplateConfig, errors: &mut Vec<String>) {
        let at = |key: &str| format!("template '{name}', archive.{key}");
        let is_field = |n: &str| template.fields.iter().any(|f| f.name == n);

        match self.folder.as_deref() {
            None => errors.push(format!("{}: is required", at("folder"))),
            Some(folder) => {
                if let Some(problem) = folder_problem(folder) {
                    errors.push(format!("{}: '{folder}' {problem}", at("folder")));
                }
            }
        }

        match &self.restock {
            None => errors.push(format!(
                "{}: is required (use [] for a log with only 'added' and 'removed')",
                at("restock")
            )),
            Some(restock) => {
                for (i, entry) in restock.iter().enumerate() {
                    if !is_field(entry) {
                        errors.push(format!(
                            "{}: '{entry}' is not a field of this template",
                            at("restock")
                        ));
                    } else if restock[..i].contains(entry) {
                        errors.push(format!("{}: '{entry}' is listed twice", at("restock")));
                    } else if let Some(problem) = frontmatter_key_problem(entry) {
                        // Restock writes each one as a top-level key.
                        errors.push(format!("{}: '{entry}' {problem}", at("restock")));
                    }
                }
            }
        }

        let heading = self.heading();
        if heading.contains(['\n', '\r']) {
            errors.push(format!("{}: must be one line", at("heading")));
        } else if !heading.starts_with('#') || heading_level(heading).is_none() {
            errors.push(format!(
                "{}: '{heading}' is not a Markdown heading (1 to 6 '#', then a space, like \"## Log\")",
                at("heading")
            ));
        }

        for (key, label) in &self.labels {
            if key != ADDED && key != REMOVED && !self.restock().contains(key) {
                errors.push(format!(
                    "{}: '{key}' is not a restock field, 'added' or 'removed'",
                    at(&format!("labels.{key}"))
                ));
            }
            if escape_cell(label).is_empty() {
                errors.push(format!(
                    "{}: must not be empty",
                    at(&format!("labels.{key}"))
                ));
            }
        }

        // Compared as `rewrite_note` writes and reads them. Two columns from a
        // restock name listed twice are reported above, not here.
        let columns = self.columns();
        let headers: Vec<String> = columns.iter().map(|(_, h)| escape_cell(h)).collect();
        let is_restock = |i: usize| i > 0 && i < columns.len() - 1;
        for j in 0..columns.len() {
            let clash = (0..j).find(|&i| {
                let repeated_entry = is_restock(i) && is_restock(j) && columns[i].0 == columns[j].0;
                !headers[j].is_empty() && headers[i] == headers[j] && !repeated_entry
            });
            if let Some(i) = clash {
                errors.push(format!(
                    "{}: '{}' and '{}' both get the column header '{}' (header row: {}); give one a different label",
                    at("labels"),
                    columns[i].0,
                    columns[j].0,
                    headers[j],
                    headers.join(" | ")
                ));
            }
        }

        let keys = &self.keys;
        for (key, value) in keys.entries() {
            // `shelf` and `archived` are values, not key names.
            let problem = match key {
                "shelf" | "archived" => (value.trim() != value).then_some(PADDED),
                _ => frontmatter_key_problem(value),
            };
            if value.trim().is_empty() {
                errors.push(format!("{}: must not be empty", at(&format!("keys.{key}"))));
            } else if let Some(problem) = problem {
                errors.push(format!(
                    "{}: '{value}' {problem}",
                    at(&format!("keys.{key}"))
                ));
            }
        }
        let names = keys.key_names();
        for (j, &(key, value)) in names.iter().enumerate() {
            if value.trim().is_empty() {
                continue;
            }
            let label = at(&format!("keys.{key}"));
            if let Some((other, _)) = names[..j].iter().find(|(_, v)| *v == value) {
                errors.push(format!("{label}: '{value}' is also archive.keys.{other}"));
            }
            if RESERVED_KEYS.contains(&value) {
                errors.push(format!(
                    "{label}: '{value}' is reserved (auto-generated in frontmatter)"
                ));
            } else if is_field(value) {
                errors.push(format!("{label}: '{value}' is a field of this template"));
            }
        }
        if !keys.shelf().trim().is_empty() && keys.shelf() == keys.archived() {
            errors.push(format!(
                "{}: '{}' is also archive.keys.shelf, so status can't tell them apart",
                at("keys.archived"),
                keys.archived()
            ));
        }

        if let Some(order) = &self.order {
            if order.is_empty() {
                errors.push(format!(
                    "{}: must not be empty (leave it out for the default, [\"{}\", \"date\"])",
                    at("order"),
                    keys.last_added()
                ));
            }
            for (i, entry) in order.iter().enumerate() {
                if order[..i].contains(entry) {
                    errors.push(format!("{}: '{entry}' is listed twice", at("order")));
                }
            }
        }
    }
}

/// The order a select lists its options in (option-archive spec §8.2),
/// from [`Config::field_order`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldOrder {
    /// On-shelf options oldest first, by the dates `archive.order` names.
    Shelf,
    /// The order the source folder lists them in, or for a `static_select`
    /// the order of its `options` in config.
    Listing,
    /// The options this field last picked first, newest first, by
    /// `recent_options.json` ([`crate::data::recent_options`]).
    Recent,
}

const PADDED: &str = "must not start or end with whitespace";

/// Why `patch_frontmatter_line` couldn't write `key` and find its line again,
/// or `None` if it can. Checked for the four `keys` names and every `restock`
/// field, which are the keys archive and restock write.
///
/// - Padding: the patcher matches a line on its trimmed key, so `"status "`
///   would never match `status:` and each write would add a second line.
///   Refusing it also keeps the exact-string uniqueness checks sound.
/// - A `:`: the patcher splits a line at its first one, so `a:b: 1` reads as
///   the key `a`.
/// - A line break: the written line would be two lines.
/// - A leading `#` or `-`: YAML reads the line as a comment or a list item, and
///   the patcher skips lines that start with `-`.
fn frontmatter_key_problem(key: &str) -> Option<&'static str> {
    if key.trim().is_empty() {
        Some("must not be empty")
    } else if key.trim() != key {
        Some(PADDED)
    } else if key.contains([':', '\r', '\n']) {
        Some(
            "must not contain ':' or a line break, or Pour couldn't find the key again after writing it",
        )
    } else if key.starts_with(['#', '-']) {
        Some("must not start with '#' or '-', or Pour couldn't find the key again after writing it")
    } else {
        None
    }
}

/// Why `folder` can't name the one child folder archived notes go in, or
/// `None` if it can.
fn folder_problem(folder: &str) -> Option<&'static str> {
    if folder.is_empty() {
        Some("must not be empty")
    } else if folder.contains(['/', '\\']) {
        Some("must be one folder name, not a path")
    } else if folder.starts_with('.') {
        // `.` is the note's own folder, `..` its parent, and Obsidian doesn't
        // index a dot-folder, so links to notes in it would stop resolving.
        Some("must not start with '.'")
    } else if crate::autocreate::sanitize_filename(folder).as_deref() != Some(folder) {
        // The rule a `{{field}}` path value goes through: one config serves
        // every OS, so a name Windows can't hold fails everywhere.
        Some(
            "is not a folder name every OS accepts (device names like CON, with or without an extension like con.old, characters like ':', control characters such as a tab, surrounding spaces or '-', a trailing '.', and '--' are refused)",
        )
    } else {
        None
    }
}
