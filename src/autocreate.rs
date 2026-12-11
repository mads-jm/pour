/// Auto-creation of bare notes for novel `dynamic_select` values.
///
/// When `allow_create = true` on a `dynamic_select` field and the submitted
/// value is not present in the existing options list (case-insensitive), Pour
/// creates a minimal note at `{source}/{sanitized_value}.md` before writing
/// the main module output.
use crate::config::{
    Config, FieldConfig, FieldFormat, FieldType, ModuleConfig, TemplateConfig, TemplateFieldConfig,
    TemplateFieldType,
};
use crate::data::cache::Cache;
use crate::output::frontmatter::{FrontmatterValue, format_value};
use crate::output::template::{escape_nonspecifier_percent, try_format};
use crate::transport::{NoteExists, Transport, TransportReadError};
use chrono::{DateTime, Local};
use std::collections::HashMap;

/// A record of a note that was auto-created during form submission.
#[derive(Debug, Clone)]
pub struct AutoCreatedNote {
    /// Vault-relative path of the created note (e.g. `beans/Ethiopia Guji.md`).
    pub vault_path: String,
    /// The display value the user typed (unsanitized).
    pub value: String,
}

/// Windows reserved device names that cannot be used as filenames.
const WINDOWS_RESERVED: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Whether Windows reads the filename `name` as a device: the text before its
/// first `.` is a reserved device name, ignoring case. `CON`, `con.txt` and
/// `Nul.tar.gz` are devices; `Console.txt`, `COM10` and `Icon.png` are not.
pub fn is_device_name(name: &str) -> bool {
    let base = name.split('.').next().unwrap_or_default();
    WINDOWS_RESERVED
        .iter()
        .any(|reserved| reserved.eq_ignore_ascii_case(base))
}

/// Sanitize a user-typed value into a safe filename stem.
///
/// - Trims surrounding whitespace.
/// - Replaces `: ? * < > | " \ /` and every character below U+0020 (a tab,
///   a pasted newline) with `-`.
/// - Collapses consecutive `-` into one and trims leading `-`.
/// - Trims any run of trailing `.`, space and `-`, in whatever order they
///   come, so `Foo -.` becomes `Foo`.
/// - Rejects a Windows device name, with or without an extension
///   ([`is_device_name`]): `CON`, `con.txt` and `Com1.md` give `None`.
/// - Returns `None` if the result is empty or a device name.
pub fn sanitize_filename(value: &str) -> Option<String> {
    const INVALID: &[char] = &[':', '?', '*', '<', '>', '|', '"', '\\', '/'];

    let sanitized: String = value
        .trim()
        .chars()
        .map(|c| {
            if INVALID.contains(&c) || c < ' ' {
                '-'
            } else {
                c
            }
        })
        .collect();

    // Collapse consecutive dashes
    let collapsed = collapse_dashes(&sanitized);
    let trimmed = collapsed
        .trim_start_matches('-')
        .trim_end_matches(['.', ' ', '-']);

    if trimmed.is_empty() || is_device_name(trimmed) {
        return None;
    }

    Some(trimmed.to_string())
}

fn collapse_dashes(s: &str) -> String {
    let mut result = String::with_capacity(s.len());
    let mut prev_dash = false;
    for c in s.chars() {
        if c == '-' {
            if !prev_dash {
                result.push(c);
            }
            prev_dash = true;
        } else {
            result.push(c);
            prev_dash = false;
        }
    }
    result
}

/// Check whether `value` already exists in `options` using a
/// case-insensitive comparison.
pub fn is_existing_option(value: &str, options: &[String]) -> bool {
    let lower = value.trim().to_lowercase();
    options.iter().any(|o| o.trim().to_lowercase() == lower)
}

/// Build the minimal frontmatter content for an auto-created note.
///
/// Format:
/// ```markdown
/// ---
/// date: YYYY-MM-DD
/// ---
/// ```
pub fn build_note_content(date: &str) -> String {
    format!("---\ndate: {date}\n---\n")
}

/// Derive the vault-relative path for an auto-created note.
///
/// `source` is the directory path (e.g. `beans`), `filename_stem` is the
/// sanitized value. Returns `{source}/{filename_stem}.md`.
pub fn note_vault_path(source: &str, filename_stem: &str) -> String {
    let source = source.trim_end_matches('/');
    format!("{source}/{filename_stem}.md")
}

/// What the TUI says when a typed value turns out to name an archived option
/// and is linked as a use once (option-archive spec §6.3): no note was
/// created, and no bag was added.
pub fn use_once_message(name: &str) -> String {
    format!("'{name}' is archived; linked without restocking")
}

/// What the TUI says when the archive folder couldn't be read for `value`, so
/// Pour created nothing rather than risk a second note by that name.
pub fn archive_check_failed_message(value: &str, error: &anyhow::Error) -> String {
    format!("couldn't check whether '{value}' is archived, so no note was created: {error:#}")
}

/// Run auto-creation for all eligible fields in the module.
///
/// For each `dynamic_select` field with `allow_create = true`:
/// 1. Retrieve the submitted value and the existing options.
/// 2. Skip if the value is empty or already exists (case-insensitive).
/// 3. Sanitize the value into a safe filename stem, and skip if the stem
///    already exists.
/// 4. Skip if the value names an archived note ([`crate::data::find_archived`]),
///    or if the archive folder couldn't be read. Either way a line goes on
///    `notices`.
/// 5. Create the note via [`create_new_note`], which refuses a path that
///    already holds one (best-effort: log and continue on failure).
/// 6. Append the new value to the cache for the field's source.
///
/// Diagnostic messages (skips, failures) are appended to `deferred_stderr` rather
/// than printed directly, because this function runs while the TUI raw mode is active.
/// The caller is responsible for draining and printing those messages after restoring
/// the terminal. `notices` collects what the user should see on the summary
/// screen.
///
/// Returns a list of notes that were successfully created.
#[allow(clippy::too_many_arguments)]
pub async fn run(
    config: &Config,
    module: &ModuleConfig,
    field_values: &HashMap<String, String>,
    field_options: &HashMap<String, Vec<String>>,
    transport: &Transport,
    cache: &mut Cache,
    today: &str,
    deferred_stderr: &mut Vec<String>,
    notices: &mut Vec<String>,
) -> Vec<AutoCreatedNote> {
    let mut created = Vec::new();

    for field in &module.fields {
        if !is_eligible(field) {
            continue;
        }

        let source = match field.source.as_deref() {
            Some(s) if !s.is_empty() => s,
            _ => continue,
        };

        let value = match field_values.get(&field.name) {
            Some(v) if !v.trim().is_empty() => v.as_str(),
            _ => continue,
        };

        let existing = field_options
            .get(&field.name)
            .map(|v| v.as_slice())
            .unwrap_or(&[]);

        // Check both the raw value and its sanitized form against existing options.
        // This prevents re-creation when a user types "foo:bar" and "foo-bar" already
        // exists from a previous auto-create. The raw value goes first, so an
        // option listed as-is (a `CON.txt.md` written on Linux) matches before
        // its name is refused as a stem.
        if is_existing_option(value, existing) {
            continue;
        }
        let stem = match sanitize_filename(value) {
            Some(s) => s,
            None => {
                deferred_stderr.push(format!(
                    "pour: auto-create skipped — empty or reserved filename after sanitization (field '{}', value '{}')",
                    field.name, value
                ));
                continue;
            }
        };

        if is_existing_option(&stem, existing) {
            continue;
        }

        // A use once: the capture links the archived note, and nothing is
        // created. A failed read creates nothing too.
        match crate::data::find_archived(transport, config, field, value).await {
            Ok(None) => {}
            Ok(Some(name)) => {
                notices.push(use_once_message(&name));
                continue;
            }
            Err(e) => {
                notices.push(archive_check_failed_message(value, &e));
                continue;
            }
        }

        let vault_path = note_vault_path(source, &stem);
        let content = build_note_content(today);

        match create_new_note(transport, &vault_path, &content).await {
            Ok(()) => {
                // Update cache: append new stem to the source's cached list.
                let mut cached = cache.get(source).unwrap_or_default();
                if !is_existing_option(&stem, &cached) {
                    cached.push(stem.clone());
                    cache.set(source, cached);
                }

                created.push(AutoCreatedNote {
                    vault_path,
                    value: value.to_string(),
                });
            }
            Err(e) => {
                deferred_stderr.push(format!("pour: auto-create failed for '{vault_path}': {e}"));
            }
        }
    }

    created
}

/// Build YAML frontmatter content for a template-driven auto-created note.
///
/// Produces frontmatter with:
/// 1. `date` — always first
/// 2. `name` — the raw user-typed value, always second
/// 3. Each template field in declaration order — using the submitted value,
///    falling back to the field's default. Fields with neither are omitted.
///    A `number` field that reads as a finite number is written bare and
///    normalized ([`FrontmatterValue::number_or_text`]).
pub fn build_templated_note_content(
    template: &TemplateConfig,
    name: &str,
    field_values: &HashMap<String, String>,
    today: &str,
) -> String {
    let mut lines = Vec::new();
    lines.push("---".to_string());
    lines.push(format!("date: {}", format_value(today)));
    lines.push(format!("name: {}", format_value(name)));

    for field in &template.fields {
        if let Some(val) = template_value(field, field_values) {
            let yaml = template_frontmatter_value(field, val).to_yaml();
            lines.push(format!("{}: {yaml}", field.name));
        }
    }

    lines.push("---".to_string());
    let mut result = lines.join("\n");
    result.push('\n');
    result
}

/// `value` as a templated note's frontmatter holds it for `field`, as
/// autocreate and restock both write it. A `number` field's value is a
/// [`FrontmatterValue::number_or_text`], so one that reads as a number lands
/// bare and normalized. Every other type is text.
pub(crate) fn template_frontmatter_value(
    field: &TemplateFieldConfig,
    value: &str,
) -> FrontmatterValue {
    match field.field_type {
        TemplateFieldType::Number => FrontmatterValue::number_or_text(value),
        TemplateFieldType::Text | TemplateFieldType::StaticSelect => {
            FrontmatterValue::Text(value.to_string())
        }
    }
}

/// The value a templated note's frontmatter gets for `field`: the submitted
/// value, or its `default` when that's empty. `None` when neither has one,
/// and the key is left out.
///
/// A formatted value is written trimmed, so a `format = "date"` field lands as
/// exactly the ten-character date `format_accepts` checked.
fn template_value<'a>(
    field: &'a TemplateFieldConfig,
    field_values: &'a HashMap<String, String>,
) -> Option<&'a str> {
    field_values
        .get(&field.name)
        .map(|v| match field.format {
            Some(_) => v.trim(),
            None => v.as_str(),
        })
        .filter(|v| !v.is_empty())
        .or(field.default.as_deref())
}

/// The whole of a note created through `template`, as the TUI sub-form and
/// server autocreate both write it.
///
/// Without an archive table, that's [`build_templated_note_content`]. With
/// one, the note also gets its log from the start (option-archive spec §6.4):
/// see [`crate::shelf::seed_new_note`]. Row 1's `added` is `today`, the date
/// the `date` key gets, and each restock cell holds the field's value as
/// typed, or its `default`, or is blank. A cell is text for people, so a
/// typed `18.0` stays `18.0` there while the frontmatter key reads `18`.
pub fn new_note_content(
    template: &TemplateConfig,
    name: &str,
    field_values: &HashMap<String, String>,
    today: &str,
) -> anyhow::Result<String> {
    let content = build_templated_note_content(template, name, field_values, today);
    let Some(archive) = template.archive.as_ref() else {
        return Ok(content);
    };
    let cells = archive
        .restock()
        .iter()
        .map(|name| {
            template
                .fields
                .iter()
                .find(|f| &f.name == name)
                .and_then(|f| template_value(f, field_values))
                .unwrap_or_default()
                .to_string()
        })
        .collect();
    crate::shelf::seed_new_note(&content, archive, today, cells)
}

/// Whether `value` is a real calendar date written exactly `YYYY-MM-DD`.
///
/// Zero-padded month and day are required (`2026-9-11` fails), and the date
/// must exist (`2026-02-30` fails). Surrounding whitespace is ignored.
pub fn is_iso_date(value: &str) -> bool {
    let v = value.trim();
    let bytes = v.as_bytes();
    // chrono's `%m`/`%d` accept a single digit and `%Y` accepts a sign or
    // more than four digits, so the shape is pinned before parsing.
    let shape_ok = bytes.len() == 10
        && bytes.iter().enumerate().all(|(i, b)| match i {
            4 | 7 => *b == b'-',
            _ => b.is_ascii_digit(),
        });
    shape_ok && chrono::NaiveDate::parse_from_str(v, "%Y-%m-%d").is_ok()
}

/// Whether `value` satisfies `format`.
///
/// An empty or whitespace-only value always passes: template fields have no
/// `required` key, and an empty cell reads as unknown (option-archive spec
/// §4.2).
pub fn format_accepts(format: FieldFormat, value: &str) -> bool {
    if value.trim().is_empty() {
        return true;
    }
    match format {
        FieldFormat::Date => is_iso_date(value),
    }
}

/// What to type instead, written after the field's prompt when a value breaks
/// `format`: "Roast date: enter a date as YYYY-MM-DD, e.g. 2026-09-11". The
/// TUI sub-form and the server's `invalid_date` entry both use it, so the two
/// clients say the same thing.
pub fn format_hint(format: FieldFormat) -> &'static str {
    match format {
        FieldFormat::Date => "enter a date as YYYY-MM-DD, e.g. 2026-09-11",
    }
}

/// Template fields whose submitted value breaks their `format`, paired with
/// the format they broke, in declaration order. A field absent from `values`
/// passes; its default was checked at config load.
pub fn invalid_template_fields<'a>(
    template: &'a TemplateConfig,
    values: &HashMap<String, String>,
) -> Vec<(&'a TemplateFieldConfig, FieldFormat)> {
    template
        .fields
        .iter()
        .filter_map(|f| {
            let format = f.format?;
            let value = values.get(&f.name)?;
            (!format_accepts(format, value)).then_some((f, format))
        })
        .collect()
}

/// What to type instead, written after the field's prompt when a value can't go
/// in the template's `path`. Shared by the TUI sub-form and the server.
pub const PATH_HINT: &str = "enter a value that can name a folder or file";

/// A piece of a template `path`: text to keep, or the inside of a `{{token}}`.
enum PathPart<'a> {
    Literal(&'a str),
    Token(&'a str),
}

fn path_parts(path: &str) -> Vec<PathPart<'_>> {
    let mut parts = Vec::new();
    let mut rest = path;
    while let Some((literal, after)) = rest.split_once("{{")
        && let Some((token, tail)) = after.split_once("}}")
    {
        parts.push(PathPart::Literal(literal));
        parts.push(PathPart::Token(token));
        rest = tail;
    }
    parts.push(PathPart::Literal(rest));
    parts
}

/// The names inside every `{{token}}` in a template `path`, in order.
pub fn path_tokens(path: &str) -> Vec<&str> {
    path_parts(path)
        .into_iter()
        .filter_map(|part| match part {
            PathPart::Token(token) => Some(token),
            PathPart::Literal(_) => None,
        })
        .collect()
}

/// The text a template field contributes to the `path`: the submitted value, or
/// the default when it's empty, made safe for a filename. `None` when neither
/// yields one. A leading dot is refused too: it would hide the note from
/// Obsidian, and a bare `..` would climb out of the folder.
fn path_value(field: &TemplateFieldConfig, values: &HashMap<String, String>) -> Option<String> {
    values
        .get(&field.name)
        .map(String::as_str)
        .filter(|v| !v.trim().is_empty())
        .or(field.default.as_deref())
        .and_then(sanitize_filename)
        .filter(|v| !v.starts_with('.'))
}

/// Template fields the `path` names whose value can't go in it, in declaration
/// order. Check this before creating the note: an empty `{{category}}` would
/// otherwise drop the folder level it stands for.
pub fn invalid_path_fields<'a>(
    template: &'a TemplateConfig,
    values: &HashMap<String, String>,
) -> Vec<&'a TemplateFieldConfig> {
    let tokens = path_tokens(&template.path);
    template
        .fields
        .iter()
        .filter(|f| tokens.contains(&f.name.as_str()) && path_value(f, values).is_none())
        .collect()
}

/// Resolve a template's `path` into a concrete vault-relative path.
///
/// Expands strftime specifiers (`%Y`, `%m`, etc.) against `now`, then replaces
/// `{{name}}` with the sanitized filename stem and any other `{{field}}` with
/// that template field's value from `values`, or its default. Each value fills
/// its own token only: a typed `%Y` or `{{category}}` stays as typed.
///
/// The path goes through the same escape pass as a module `path`
/// ([`escape_nonspecifier_percent`]) before chrono, so a `%` that starts no
/// specifier stays literal: `100% off/{{name}}.md` resolves to
/// `100% off/<name>.md`, and `%:x` is written as typed.
///
/// Returns `None` if the name or a field the path uses has no usable value, or
/// the result would contain a `.` or `..` segment.
///
/// `now` is passed explicitly so callers can supply a `captured_at`-derived
/// timestamp (server) or `Local::now()` (TUI) without internal clock calls.
pub fn resolve_template_path(
    template: &TemplateConfig,
    name: &str,
    values: &HashMap<String, String>,
    now: DateTime<Local>,
) -> Option<String> {
    let stem = sanitize_filename(name)?;
    // Expand strftime BEFORE substituting values to prevent user-typed
    // percent sequences (e.g. "Ethiopia %Y") from being interpreted as
    // format specifiers. The escaped path always formats; `try_format` turns
    // a future escaper bug into `None` rather than a panic.
    let escaped = escape_nonspecifier_percent(&template.path);
    let expanded = try_format(&now, &escaped).ok()?.replace('\\', "/");

    let mut resolved = String::with_capacity(expanded.len());
    for part in path_parts(&expanded) {
        match part {
            PathPart::Literal(text) => resolved.push_str(text),
            PathPart::Token("name") => resolved.push_str(&stem),
            PathPart::Token(token) => {
                let field = template.fields.iter().find(|f| f.name == token)?;
                resolved.push_str(&path_value(field, values)?);
            }
        }
    }

    // The path is checked for `..` at config load, but a value can form one.
    // The filesystem transport refuses it; the API transport would not.
    if resolved.split('/').any(|s| s == "." || s == "..") {
        return None;
    }
    Some(resolved)
}

/// Create a note, refusing if one already exists at `vault_path`.
///
/// Over the API `create_file` is a plain PUT and would replace a note already
/// at the path, so every create checks the vault first. A templated note can
/// land outside the field's `source` folder, where the name may be taken. A
/// bare stub is checked against an option list that can be stale. A `create`
/// module's path can render to a note an earlier capture wrote (#65, #66).
///
/// A refusal is a [`NoteExists`], whichever check made it.
///
/// The filesystem writer refuses anything at the path on its own, so that
/// backend skips the read. A folder, or a file that isn't UTF-8, fails a read
/// but is still something at the path, and the writer calls it `NoteExists`
/// (#78).
pub async fn create_new_note(
    transport: &Transport,
    vault_path: &str,
    content: &str,
) -> anyhow::Result<()> {
    if let Transport::Fs(writer) = transport {
        return writer.create_file(vault_path, content);
    }
    match transport.read_file(vault_path).await {
        Err(TransportReadError::NotFound) => transport.create_file(vault_path, content).await,
        Ok(_) => Err(NoteExists {
            vault_path: vault_path.to_string(),
            folder: false,
        }
        .into()),
        Err(e) => Err(e.into()),
    }
}

/// Whether this field is eligible for auto-creation.
fn is_eligible(field: &FieldConfig) -> bool {
    field.field_type == FieldType::DynamicSelect && field.allow_create == Some(true)
}
