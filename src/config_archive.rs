//! The `[templates.<n>.archive]` table: what it holds, its defaults, and the
//! rules config load checks it against.
//!
//! The table does nothing yet. The archive and restock operations that read it
//! are step 5 of the option-archive spec. Until then this is the contract they
//! build on: a table that loads is one those operations can act on.

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::config::{Config, FieldConfig, TemplateConfig};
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

fn normalize_folder(path: &str) -> String {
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
            if value.trim().is_empty() {
                errors.push(format!("{}: must not be empty", at(&format!("keys.{key}"))));
            } else if value.trim() != value {
                // `patch_frontmatter_line` matches a line on its trimmed key,
                // so `"status "` would never match `status:` and each write
                // would add a second `status` key. Refusing padding also keeps
                // the exact-string checks below sound.
                errors.push(format!(
                    "{}: '{value}' must not start or end with whitespace",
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
            "is not a folder name every OS accepts (device names like CON, characters like ':', surrounding spaces or '-', and '--' are refused)",
        )
    } else {
        None
    }
}
