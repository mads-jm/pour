//! The shelf screen (option-archive spec §8.3): `pour shelf [<template>]`, or
//! `a` on a dashboard module with a field on a shelf.
//!
//! A shelf is an archive-enabled template and a folder a `dynamic_select`
//! field lists its notes from ([`shelves`]). With more than one shelf, a
//! picker lists them and sends no vault request. Opening a shelf lists its
//! folder and its archive folder and reads each listed note ([`load`]), then
//! shows the on-shelf and archived options, the highlighted one's log with
//! `days` and its rollups ([`history`]), and the shelf's rollups for the
//! year. `a` and `r` there open the dropdown's own date prompt and restock
//! overlay (`tui::form::shelf`), and the operations run through
//! [`crate::shelf`] ([`handle_action`]). A note that disagrees with its
//! folder or its log is flagged ([`flags`]), and `f` runs the one fix its
//! flags offer, through [`crate::shelf`] too. `/` opens a line that narrows
//! both lists to the notes whose name holds the typed text ([`filter`]).
//!
//! The screen reads the vault and never the `state.json` cache. After an
//! archive or restock it updates the cache entry as the dropdown does.

mod action;
pub mod filter;
pub mod flags;
pub mod history;
mod key;
pub mod load;
mod pane;
mod render;

pub use action::{enter, handle_action};
pub use key::{ShelfKey, handle_key};
pub use pane::{DAYS, NO_LOG, UNKNOWN};
pub use render::{ARCHIVED, ON_SHELF, render};

use chrono::NaiveDate;

use crate::config::{Config, FieldConfig, FieldType};
use crate::config_archive::normalize_folder;
use crate::shelf::Location;
use crate::tui::form::shelf::ShelfPrompt;
use load::Lists;

/// One archive-enabled template and one folder its notes are listed from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shelf {
    /// The template's name under `[templates]`.
    pub template: String,
    /// The folder, `\` read as `/` and trailing `/` trimmed, as the
    /// operations take it as `dir`.
    pub source: String,
    /// Each way a field spells this folder in `source`, sorted. Each is a
    /// `state.json` cache key the dropdown uses.
    pub spellings: Vec<String>,
    /// Whether the template has more than one shelf, so the label names the
    /// folder too.
    pub shared: bool,
}

impl Shelf {
    /// How the picker and the screen's header name the shelf: the template,
    /// and the folder after it when the template has several shelves.
    pub fn label(&self) -> String {
        if self.shared {
            format!("{} · {}", self.template, self.source)
        } else {
            self.template.clone()
        }
    }
}

/// Every shelf in `config`, sorted by template name, then folder.
///
/// One per distinct pair of a template with an archive table and the
/// `source` of a `dynamic_select` field whose `create_template` names it.
/// Sources are compared as `archive_source_warnings` compares them. A field
/// with no `source` gives none. Nor does one that normalizes to the vault
/// root. Validation refuses `/`, so only a lone `\` gets there, and the
/// screen leaves it out rather than list the whole vault. A template no field
/// names is not a shelf.
pub fn shelves(config: &Config) -> Vec<Shelf> {
    let mut found: Vec<Shelf> = Vec::new();
    for module in config.modules.values() {
        for field in &module.fields {
            let Some((template, source, folder)) = field_shelf(config, field) else {
                continue;
            };
            match found
                .iter_mut()
                .find(|s| s.template == *template && s.source == folder)
            {
                Some(shelf) if !shelf.spellings.contains(source) => {
                    shelf.spellings.push(source.clone())
                }
                Some(_) => {}
                None => found.push(Shelf {
                    template: template.clone(),
                    source: folder,
                    spellings: vec![source.clone()],
                    shared: false,
                }),
            }
        }
    }
    found.sort_by(|a, b| (&a.template, &a.source).cmp(&(&b.template, &b.source)));
    for i in 0..found.len() {
        let template = &found[i].template;
        let count = found.iter().filter(|s| &s.template == template).count();
        found[i].shared = count > 1;
        found[i].spellings.sort();
    }
    found
}

/// The shelves the fields of module `module` are on, in [`shelves`] order,
/// each as [`shelves`] gives it, so labels and spellings count every module.
/// Empty for a module `config` doesn't have. The dashboard's `a` starts with
/// these.
pub fn module_shelves(config: &Config, module: &str) -> Vec<Shelf> {
    let Some(module) = config.modules.get(module) else {
        return Vec::new();
    };
    let mine: Vec<(&String, String)> = module
        .fields
        .iter()
        .filter_map(|field| field_shelf(config, field))
        .map(|(template, _, folder)| (template, folder))
        .collect();
    shelves(config)
        .into_iter()
        .filter(|s| {
            mine.iter()
                .any(|(t, f)| **t == s.template && *f == s.source)
        })
        .collect()
}

/// The shelf `field` gives, as its template, its `source` as written, and
/// that source normalized: `None` unless it is a `dynamic_select` whose
/// `create_template` has an archive table and whose `source` isn't the vault
/// root.
fn field_shelf<'a>(
    config: &Config,
    field: &'a FieldConfig,
) -> Option<(&'a String, &'a String, String)> {
    let (Some(template), Some(source)) = (&field.create_template, &field.source) else {
        return None;
    };
    if field.field_type != FieldType::DynamicSelect || config.field_archive(field).is_none() {
        return None;
    }
    let folder = normalize_folder(source);
    (!folder.is_empty()).then_some((template, source, folder))
}

/// The shelves `pour shelf` starts with, from the arguments after `shelf`:
/// every shelf with none, or the named template's. One shelf opens directly,
/// and several show the picker.
///
/// An error, for the caller to print and exit 1 with, when the argument is a
/// flag (`pour shelf` takes none), there's more than one argument, there's
/// no shelf in `config`, or the argument isn't a template with a shelf.
pub fn entry(config: &Config, args: &[String]) -> Result<Vec<Shelf>, String> {
    if let Some(flag) = args.first().filter(|a| a.starts_with('-')) {
        return Err(format!(
            "unknown flag '{flag}'\nrun 'pour --help' for usage"
        ));
    }
    if let Some(extra) = args.get(1) {
        return Err(format!(
            "unexpected argument '{extra}'\nrun 'pour --help' for usage"
        ));
    }
    let all = shelves(config);
    let roots = at_root(config);
    if all.is_empty() {
        if !roots.is_empty() {
            return Err(format!("no shelf to show: {}", explain(&roots)));
        }
        return Err("no shelf to show: no template with an archive table is named by a dynamic_select field's create_template".to_string());
    }
    let Some(name) = args.first() else {
        return Ok(all);
    };
    let mine: Vec<Shelf> = all
        .iter()
        .filter(|s| &s.template == name)
        .cloned()
        .collect();
    if mine.is_empty() {
        let mut templates: Vec<&str> = all.iter().map(|s| s.template.as_str()).collect();
        templates.dedup();
        let theirs: Vec<RootField> = roots.into_iter().filter(|r| &r.template == name).collect();
        let why = if theirs.is_empty() {
            "is not a template with a shelf".to_string()
        } else {
            format!("has no shelf: {}", explain(&theirs))
        };
        return Err(format!(
            "'{name}' {why}\ntemplates with a shelf: {}",
            templates.join(", ")
        ));
    }
    Ok(mine)
}

/// A `dynamic_select` field that would give a shelf, except that its
/// `source` normalizes to the vault root.
struct RootField {
    module: String,
    field: String,
    source: String,
    template: String,
}

/// The fields [`shelves`] leaves out because their `source` is the vault
/// root, sorted by module, then field.
fn at_root(config: &Config) -> Vec<RootField> {
    let mut found: Vec<RootField> = config
        .modules
        .iter()
        .flat_map(|(module, m)| m.fields.iter().map(move |field| (module, field)))
        .filter(|(_, field)| {
            field.field_type == FieldType::DynamicSelect && config.field_archive(field).is_some()
        })
        .filter_map(|(module, field)| {
            let template = field.create_template.as_ref()?;
            let source = field.source.as_ref()?;
            normalize_folder(source).is_empty().then(|| RootField {
                module: module.clone(),
                field: field.name.clone(),
                source: source.clone(),
                template: template.clone(),
            })
        })
        .collect();
    found.sort_by(|a, b| (&a.module, &a.field).cmp(&(&b.module, &b.field)));
    found
}

/// Why each of `roots` gives no shelf, one line each.
fn explain(roots: &[RootField]) -> String {
    roots
        .iter()
        .map(|r| {
            format!(
                "field '{}' in module '{}' has source = '{}', the vault root, which Pour doesn't show as a shelf. Set its source to the folder its notes are in",
                r.field, r.module, r.source
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Where the shelf screen was started from, which is where `q` goes back to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// `a` on the dashboard: `q` returns there.
    Dashboard,
    /// `pour shelf`: `q` exits.
    Cli,
}

/// The shelf screen's state: the picker, and the shelf open on it, if one is.
#[derive(Debug)]
pub struct ShelfState {
    pub origin: Origin,
    /// The shelves the picker lists. With one, there is no picker, and `q` on
    /// the screen goes straight back to [`Origin`].
    pub shelves: Vec<Shelf>,
    /// The picker's highlight, an index into `shelves`.
    pub picked: usize,
    /// The open shelf. `None` shows the picker.
    pub open: Option<OpenShelf>,
}

/// A shelf open on the screen, as read when it opened and updated by each
/// operation since.
#[derive(Debug)]
pub struct OpenShelf {
    pub shelf: Shelf,
    /// The date ages and `days` count to, and the year the footer counts.
    pub today: NaiveDate,
    /// The two lists, or why a folder couldn't be listed.
    pub view: Result<Lists, String>,
    /// The highlight: an index into the on-shelf list, then the archived
    /// one. A note the filter hides isn't highlighted
    /// ([`OpenShelf::highlight`]).
    pub selected: usize,
    /// The filter line's text, and whether it is open.
    pub filter: filter::Filter,
    /// The date prompt or restock overlay, open over the screen.
    pub prompt: Option<ShelfPrompt>,
}

/// What the event loop does for the shelf screen: anything that reads or
/// writes the vault.
#[derive(Debug, PartialEq, Eq)]
pub enum ScreenAction {
    /// `a` on the dashboard: start with the highlighted module's shelves
    /// ([`module_shelves`]).
    Enter,
    /// `Enter` on the picker: open the shelf at this index.
    Open(usize),
    /// The date prompt was confirmed: archive `name` on `removed`.
    Archive { name: String, removed: String },
    /// `r`: find `name` and open the restock overlay. `fits` is whether the
    /// terminal was at least the overlay's floor when `r` was pressed; when it
    /// wasn't, the overlay doesn't open and the status line says why, as in
    /// the form.
    OpenRestock { name: String, fits: bool },
    /// The restock overlay was confirmed.
    Restock {
        name: String,
        added: String,
        values: std::collections::HashMap<String, String>,
    },
    /// The date prompt `f` opened on an archived note with an open row was
    /// confirmed: close that row on `removed`.
    CloseRow { name: String, removed: String },
    /// `f`: set `name`'s status key to the value of `location`, the folder
    /// the screen lists it in.
    SetStatus { name: String, location: Location },
    /// `f`: move `name`, marked archived on the shelf, into the archive
    /// folder.
    FinishMove { name: String },
}
