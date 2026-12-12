use crate::config::ModuleConfig;
use crate::output::{CompositeData, render_composite_table};
use crate::visibility::visible_field_indices;
use anyhow::{Context, Result};
use chrono::{DateTime, Local, TimeZone};
use std::collections::{HashMap, HashSet};
use std::fmt::{Display, Write};

/// Characters that form a chrono strftime specifier on their own after a `%`.
/// `%%` (a literal `%`) is one of them.
const SINGLE_SPECIFIERS: &[char] = &[
    'Y', 'C', 'y', 'm', 'b', 'B', 'h', 'd', 'e', 'a', 'A', 'w', 'u', 'U', 'W', 'G', 'g', 'V', 'D',
    'x', 'F', 'v', 'H', 'k', 'I', 'l', 'P', 'p', 'M', 'S', 'f', 'R', 'T', 'X', 'r', 'Z', 'z', 'c',
    '+', 's', 't', 'n', 'j', 'q', '%',
];

/// chrono's padding modifiers: `%-d` drops the padding, `%_d` pads with
/// spaces, `%0d` with zeros.
const PADDING_MODIFIERS: &[char] = &['-', '_', '0'];

/// The specifiers chrono 0.4 takes a padding modifier on: each is one number.
/// Before any other specifier (a name such as `%-a`, a composite such as
/// `%-D` or `%-F`, or `%_%`) chrono refuses the modifier with a format error.
const PADDABLE_SPECIFIERS: &[char] = &[
    'Y', 'C', 'G', 'H', 'I', 'M', 'S', 'U', 'V', 'W', 'd', 'e', 'f', 'g', 'j', 'k', 'l', 'm', 'q',
    's', 'u', 'w', 'y',
];

/// The multi-character specifiers chrono 0.4 can format, without their `%`:
/// the time-zone offsets and the fractional seconds. `%#z` is missing on
/// purpose, because chrono only parses it and formatting it fails.
const MULTI_SPECIFIERS: &[&str] = &[
    ":z", "::z", ":::z", ".f", ".3f", ".6f", ".9f", "3f", "6f", "9f",
];

/// How many bytes of `s` the strftime specifier at its start takes, `%`
/// included, or `None` when `s` does not start with a specifier Pour hands
/// to chrono.
///
/// This is the one table of specifiers. [`escape_nonspecifier_percent`]
/// decides with it which `%` to keep, and the priors folder matcher
/// (`crate::priors::folder`) decides with it which `%` starts a token, so
/// the two read a template the same way.
///
/// The table holds every specifier chrono 0.4 can format, so a module
/// `path`, an `append_template` and an autocreate template `path` expand
/// what chrono would expand. That includes `%j`, `%q`, and a padding
/// modifier before a numeric specifier (`%-d`, `%_e`, `%0j`). A padding
/// modifier before anything else (`%-a`, `%-D`, `%_%`, a trailing `%-`) and
/// `%#z` are not in it: chrono can't format those, so they stay literal.
pub fn specifier_len(s: &str) -> Option<usize> {
    let after = s.strip_prefix('%')?;
    if after.starts_with(SINGLE_SPECIFIERS) {
        return Some(2);
    }
    if after
        .strip_prefix(PADDING_MODIFIERS)
        .is_some_and(|rest| rest.starts_with(PADDABLE_SPECIFIERS))
    {
        return Some(3);
    }
    MULTI_SPECIFIERS
        .iter()
        .find(|spec| after.starts_with(*spec))
        .map(|spec| 1 + spec.len())
}

/// Escape `%` characters in a template that are NOT the start of a valid
/// chrono strftime specifier by doubling them (`%` → `%%`).
///
/// This allows templates like `"100% Coffee/{{name}}.md"` to pass through
/// `now.format()` without chrono misinterpreting `% ` as a format token,
/// while intentional specifiers like `%Y`, `%m`, `%d` continue to expand.
///
/// Chrono interprets `%%` as a literal `%`, so after `now.format()` runs, the
/// doubled `%%` becomes `%` in the output — preserving the user's intent.
///
/// Each specifier is read whole ([`specifier_len`]): `%%` is kept as one unit,
/// so `100%%/` stays `100%%/`, `%-d` is kept as one unit, and `%:q` is
/// escaped because `%:` only starts a specifier when `z` follows. So is
/// `%-a`, because chrono takes a padding modifier only before a number.
/// Every string this returns formats without error.
///
/// A module `path`, an `append_template` and an autocreate template `path`
/// all go through this before chrono, so the three read `%` the same way.
pub fn escape_nonspecifier_percent(template: &str) -> String {
    let mut out = String::with_capacity(template.len() + 4);
    let mut rest = template;

    while let Some(pos) = rest.find('%') {
        out.push_str(&rest[..pos]);
        rest = &rest[pos..];
        match specifier_len(rest) {
            Some(len) => {
                out.push_str(&rest[..len]);
                rest = &rest[len..];
            }
            None => {
                // Not a valid specifier — escape by doubling.
                out.push_str("%%");
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);

    out
}

/// Format `now` with the strftime string `fmt`, returning an error where
/// `now.format(fmt).to_string()` would panic (a specifier chrono can't
/// format, such as `%:q` or a trailing `%`).
///
/// The output of [`escape_nonspecifier_percent`] never fails here. Any other
/// format string from a config can, so a caller that formats one should go
/// through this.
pub fn try_format<Tz: TimeZone>(now: &DateTime<Tz>, fmt: &str) -> Result<String, std::fmt::Error>
where
    Tz::Offset: Display,
{
    let mut out = String::new();
    write!(out, "{}", now.format(fmt))?;
    Ok(out)
}

/// The field whose value backs the `{{slug}}` / `{{slug_or_time}}` tokens.
///
/// A reserved field name, in the same spirit as the template `{{name}}`
/// placeholder: a module opts into slugs by having a field called this.
const SLUG_SOURCE_FIELD: &str = "title";

/// Timestamp shape `{{slug_or_time}}` falls back to when there is no title.
const SLUG_TIME_FORMAT: &str = "%Y%m%d-%H%M%S";

/// Kebab-case a title into a filename slug.
///
/// Mirrors the Lyra Templater's JS exactly —
/// `title.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, "")` —
/// so a hand-authored note and a poured one land on the same name. Every run of
/// characters outside `[a-z0-9]` collapses to a single `-` (note that this
/// includes *all* non-ASCII: `[a-z0-9]` never matches `é`, so "café" slugs to
/// "caf"), then leading and trailing dashes are trimmed. An untitled or
/// punctuation-only title yields an empty string.
///
/// This is new code rather than a call to `sanitize_filename_chars`: that
/// function only swaps Windows-illegal characters and collapses dashes — it
/// does not lowercase, does not kebab-case, and does not trim.
///
/// The result is `[a-z0-9-]` by construction. That property is load-bearing:
/// it is why `{{slug}}` is safe to interpolate into `post_write_shell` without
/// quoting (see `src/hooks.rs`).
pub fn slug_from_title(title: &str) -> String {
    let lowered = title.to_lowercase();
    let mut out = String::with_capacity(lowered.len());
    let mut pending_dash = false;

    for c in lowered.chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            // Only emit a separator between kept characters — this trims the
            // leading run, and the trailing run is never emitted at all.
            if pending_dash && !out.is_empty() {
                out.push('-');
            }
            pending_dash = false;
            out.push(c);
        } else {
            pending_dash = true;
        }
    }

    out
}

/// The `{{slug}}` and `{{slug_or_time}}` values for a capture.
///
/// - `slug` is dash-**prefixed** (`-my-title`) or empty, so that
///   `%Y%m%d-%H%M%S{{slug}}.md` reads as `20260716-143255-my-title.md` when
///   titled and `20260716-143255.md` when not — no dangling separator.
/// - `slug_or_time` is the bare slug (`my-title`), falling back to a timestamp
///   when untitled, for places that need a non-empty label (a commit message).
pub fn slug_tokens(title: &str, now: DateTime<Local>) -> (String, String) {
    let bare = slug_from_title(title);

    if bare.is_empty() {
        (String::new(), now.format(SLUG_TIME_FORMAT).to_string())
    } else {
        (format!("-{bare}"), bare)
    }
}

/// What to do with a `{{key}}` placeholder whose key is not present in the
/// variable map.
enum OnUnknown {
    /// Remove the placeholder entirely (path mode — keeps filenames clean).
    Strip,
    /// Leave the placeholder as literal text (append mode — caller can see what
    /// was unresolved).
    Leave,
}

/// What to do with a multi-line value whose placeholder sits on a template
/// line that starts with `>`.
enum QuotedLines {
    /// Prefix every continuation line with `> ` so the value stays inside the
    /// blockquote or callout the template line opened (append mode).
    Bridge,
    /// Substitute the value verbatim (paths, and the single-line special
    /// tokens).
    Verbatim,
}

/// Core `{{key}}` substitution kernel shared by both render functions.
///
/// Iterates over `vars` and replaces every `{{key}}` occurrence with the
/// corresponding value.  With `QuotedLines::Bridge`, each occurrence is
/// checked separately: one on a `>`-prefixed line gets its multi-line value
/// bridged (see [`replace_bridging_quotes`]), one elsewhere gets the value
/// verbatim.  After all known keys are substituted, remaining unresolved
/// placeholders are handled according to `on_unknown`:
/// - `Strip` — each `{{...}}` span is removed.
/// - `Leave` — unresolved spans are left as-is.
fn substitute_keys(
    template: &str,
    vars: &HashMap<String, String>,
    on_unknown: OnUnknown,
    quoted_lines: QuotedLines,
) -> String {
    let mut result = template.to_owned();

    for (key, value) in vars {
        let placeholder = format!("{{{{{key}}}}}");
        result = match quoted_lines {
            QuotedLines::Bridge => replace_bridging_quotes(&result, &placeholder, value),
            QuotedLines::Verbatim => result.replace(&placeholder, value),
        };
    }

    if let OnUnknown::Strip = on_unknown {
        while let Some(start) = result.find("{{") {
            if let Some(end) = result[start..].find("}}") {
                result.replace_range(start..start + end + 2, "");
            } else {
                break;
            }
        }
    }

    result
}

/// Replace every `placeholder` in `haystack` with `value`, carrying a
/// blockquote across the value's line breaks.
///
/// An occurrence whose line in `haystack` starts with `>` gets the value with
/// `> ` in front of every line after the first, so a multi-paragraph body
/// substituted into `> {{body}}` stays inside the callout. A blank line in the
/// value becomes `> `. The value is split with [`str::lines`], the same
/// splitter the field-level `callout` wrapping uses, so `\r\n` endings leave no
/// `\r` behind and a single trailing newline is dropped.
///
/// Every other occurrence, and every single-line value, is substituted
/// verbatim, so for those this is byte-identical to [`str::replace`].
fn replace_bridging_quotes(haystack: &str, placeholder: &str, value: &str) -> String {
    if !value.contains('\n') {
        return haystack.replace(placeholder, value);
    }

    let bridged = value.lines().collect::<Vec<_>>().join("\n> ");
    let mut out = String::with_capacity(haystack.len() + bridged.len());
    let mut last = 0;

    for (idx, _) in haystack.match_indices(placeholder) {
        out.push_str(&haystack[last..idx]);
        let line_start = haystack[..idx].rfind('\n').map_or(0, |nl| nl + 1);
        if haystack[line_start..].starts_with('>') {
            out.push_str(&bridged);
        } else {
            out.push_str(value);
        }
        last = idx + placeholder.len();
    }
    out.push_str(&haystack[last..]);

    out
}

/// Render a path template by substituting `{{field}}` placeholders and
/// chrono `strftime` specifiers.
///
/// Special tokens (resolved before field lookup):
/// - `{{date}}` — current date in `YYYY-MM-DD` format
/// - `{{time}}` — current time in `HH:MM` format
/// - `{{slug}}` — dash-prefixed kebab-case of the `title` field, or empty
/// - `{{slug_or_time}}` — bare slug, or a timestamp when untitled
///
/// The slug tokens must be registered *here*, as specials, and not left to the
/// field pass: unknown placeholders are stripped in Step 3, so an unregistered
/// `{{slug}}` would render to nothing and `%Y%m%d-%H%M%S{{slug}}.md` would
/// quietly produce `20260716-143255.md` for every capture, titled or not.
///
/// A field literally named `slug` is shadowed by the special token, the same
/// way a field named `date` already is.
///
/// Processing order (prevents `%` in user values from corrupting output):
/// 1. Expand strftime specifiers (`%Y`, `%m`, `%d`, …) on the raw template.
/// 2. Replace special tokens (`{{date}}`, `{{time}}`).
/// 3. Substitute field placeholders (`{{bean}}`, etc.) from `field_values`.
///    Unknown placeholders are removed so the path stays clean.
///
/// For example, `"Coffee/{{bean}} %Y%m%d.md"` with `bean = "Ethiopian"`
/// becomes `"Coffee/Ethiopian 20260401.md"` on 2026-04-01.
///
/// `now` is passed explicitly so callers can supply a `captured_at`-derived
/// timestamp (server) or `Local::now()` (TUI) without internal clock calls.
///
/// # Errors
///
/// Returns an error if chrono fails to format the escaped template. The
/// escape pass makes every template formattable, so this is a guard that
/// turns a future escaper bug into a failed write instead of a panic.
///
/// Also returns a [`DeviceNamePath`], naming the rendered path, when the
/// rendered filename is a Windows device name judged on the text before its
/// first `.` (`Coffee/CON.md`, `con.txt.md`, `Notes/CON`). Create, append and
/// update all render through here, so the write fails in every mode. Folder
/// parts are not checked.
pub fn render_path(
    template: &str,
    field_values: &HashMap<String, String>,
    date_format: Option<&str>,
    now: DateTime<Local>,
) -> Result<String> {
    // Step 1: Expand strftime specifiers on the raw template FIRST so that
    // user-supplied field values containing `%` are never passed through chrono.
    // Escape `%` that is NOT part of a valid specifier (e.g. "100% Coffee") so
    // those literal percent signs survive the chrono pass unchanged.
    let escaped_template = escape_nonspecifier_percent(template);
    let strftime_expanded = try_format(&now, &escaped_template)
        .with_context(|| format!("path {template:?} could not be formatted"))?;

    // Step 2: Replace special tokens using already-formatted strings.
    // These are resolved after strftime so their output (e.g. "2026-04-01") is
    // treated as literal text and not re-processed.
    let date_fmt = date_format.unwrap_or("%Y%m%d");
    let mut special_vars: HashMap<String, String> = HashMap::new();
    special_vars.insert("date".to_string(), now.format(date_fmt).to_string());
    special_vars.insert("time".to_string(), now.format("%H:%M").to_string());
    let title = field_values
        .get(SLUG_SOURCE_FIELD)
        .map(String::as_str)
        .unwrap_or("");
    let (slug, slug_or_time) = slug_tokens(title, now);
    special_vars.insert("slug".to_string(), slug);
    special_vars.insert("slug_or_time".to_string(), slug_or_time);
    // Substitute special tokens first (they don't use Strip — they're known tokens;
    // we use a merged approach: insert specials, then do one substitution pass).
    let after_special = substitute_keys(
        &strftime_expanded,
        &special_vars,
        OnUnknown::Leave,
        QuotedLines::Verbatim,
    );

    // Step 3: Substitute field placeholders with Strip for unknown keys.
    let result = substitute_keys(
        &after_special,
        field_values,
        OnUnknown::Strip,
        QuotedLines::Verbatim,
    );

    // Normalize to forward slashes so the API transport receives a consistent
    // vault-relative path, and PathBuf::join on Windows can handle it cleanly
    // when the fs transport joins against a backslash-style base path.
    let normalized = result.replace('\\', "/");

    // Sanitize the filename portion (everything after the last `/`) to replace
    // characters that are illegal on Windows filesystems. Directory components
    // are left untouched — only the filename stem + extension are sanitized.
    // This handles cases like {{time}} resolving to "19:30" which contains
    // a colon, illegal on Windows.
    let path = sanitize_path_filename(&normalized);

    // A device-name filename can't be renamed into a safe one without moving
    // the capture somewhere the user didn't ask for, so the write fails.
    let filename = path.rsplit('/').next().unwrap_or_default();
    if crate::autocreate::is_device_name(filename) {
        return Err(DeviceNamePath {
            filename: filename.to_string(),
            vault_path: path,
        }
        .into());
    }
    Ok(path)
}

/// [`render_path`] rendered a filename that is a Windows device name, so
/// nothing can be written there. Resending the capture renders the same name.
///
/// Callers find it with `downcast_ref` on the `anyhow::Error`, not by its
/// text, as with [`crate::transport::NoteExists`]. It holds the rendered
/// vault-relative path, never a path on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceNamePath {
    /// The rendered path, relative to the vault root.
    pub vault_path: String,
    /// Its last part, the device name.
    pub filename: String,
}

impl Display for DeviceNamePath {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "path {:?} names its file {:?}, a Windows device name that can't be a filename",
            self.vault_path, self.filename
        )
    }
}

impl std::error::Error for DeviceNamePath {}

/// Render an append-mode template by replacing `{{field}}` placeholders
/// with values from the supplied map.
///
/// Special tokens:
/// - `{{time}}` — current time in `HH:MM` format
/// - `{{date}}` — current date in `YYYY-MM-DD` format
///
/// Composite fields (`composite_array`) are expanded as markdown tables
/// when their `{{field_name}}` placeholder appears in the template.
///
/// Placeholders whose key is not found in `fields` (and is not a special
/// token) are left as-is so the caller can see what was unresolved.
///
/// `now` is passed explicitly so callers can supply a `captured_at`-derived
/// timestamp (server) or `Local::now()` (TUI) without internal clock calls.
///
/// # Errors
///
/// Returns an error if chrono fails to format the escaped template, as
/// [`render_path`] does.
pub fn render_append_template(
    template: &str,
    fields: &HashMap<String, String>,
    module: &ModuleConfig,
    composite_data: &CompositeData,
    callout_overrides: &HashMap<String, String>,
    callout_titles: &HashMap<String, String>,
    now: DateTime<Local>,
) -> Result<String> {
    // Compute visible field names once; hidden fields render as empty string.
    let visible_indices = visible_field_indices(&module.fields, fields);
    let visible_names: HashSet<&str> = visible_indices
        .iter()
        .map(|&i| module.fields[i].name.as_str())
        .collect();

    // Step 1: Expand strftime specifiers on the raw template FIRST so that
    // user-supplied field values containing `%` are never passed through chrono.
    // Escape `%` that is NOT part of a valid specifier (e.g. "100% Coffee") so
    // those literal percent signs survive the chrono pass unchanged.
    let escaped_template = escape_nonspecifier_percent(template);
    let strftime_expanded = try_format(&now, &escaped_template)
        .with_context(|| format!("append_template {template:?} could not be formatted"))?;

    // Step 2: Replace special tokens — date always uses %Y-%m-%d in append mode.
    let mut special_vars: HashMap<String, String> = HashMap::new();
    special_vars.insert("time".to_string(), now.format("%H:%M").to_string());
    special_vars.insert("date".to_string(), now.format("%Y-%m-%d").to_string());

    // Resolve {{callout}} token from module config or runtime overrides.
    let callout_resolved = callout_overrides
        .get("_callout_type")
        .or(module.callout_type.as_ref());
    if let Some(callout) = callout_resolved {
        special_vars.insert("callout".to_string(), callout.clone());
    }

    let mut result = substitute_keys(
        &strftime_expanded,
        &special_vars,
        OnUnknown::Leave,
        QuotedLines::Verbatim,
    );

    // Replace composite field placeholders with markdown tables.
    // If the field is not visible, replace its placeholder with empty string.
    for field_cfg in &module.fields {
        if field_cfg.field_type == crate::config::FieldType::CompositeArray {
            let placeholder = format!("{{{{{}}}}}", field_cfg.name);
            if result.contains(&placeholder) {
                if !visible_names.contains(field_cfg.name.as_str()) {
                    result = result.replace(&placeholder, "");
                } else if let (Some(subs), Some(rows)) =
                    (&field_cfg.sub_fields, composite_data.get(&field_cfg.name))
                {
                    // Strip empty rows
                    let non_empty: Vec<Vec<String>> = rows
                        .iter()
                        .filter(|row| row.iter().any(|cell| !cell.trim().is_empty()))
                        .cloned()
                        .collect();
                    let table = render_composite_table(subs, &non_empty);
                    result = result.replace(&placeholder, &table);
                }
            }
        }
    }

    // Build a set of all declared field names so we can distinguish "declared
    // but hidden" from "not declared in this module at all".
    let declared_names: HashSet<&str> = module.fields.iter().map(|f| f.name.as_str()).collect();

    // Step 3: Build the resolved variable map for field substitution.
    // Declared fields that are not visible resolve to empty string.
    // Undeclared fields (not in module.fields) are substituted normally.
    // Wikilink and callout block rendering happen here as value transforms.
    let mut resolved_vars: HashMap<String, String> = HashMap::new();
    for (key, value) in fields {
        let field_cfg = module.fields.iter().find(|f| f.name == *key);
        let resolved =
            if declared_names.contains(key.as_str()) && !visible_names.contains(key.as_str()) {
                // Declared field that is currently hidden — clear its placeholder.
                String::new()
            } else if field_cfg.is_some_and(|f| f.wikilink == Some(true)) {
                let list = field_cfg.map(|f| f.list).unwrap_or(false);
                super::apply_wikilink(value.clone(), list)
            } else if let Some(callout) = callout_overrides
                .get(key)
                .or_else(|| field_cfg.and_then(|f| f.callout.as_ref()))
            {
                if value.is_empty() {
                    String::new()
                } else {
                    let title = callout_titles
                        .get(key)
                        .map(|s| s.as_str())
                        .or_else(|| field_cfg.and_then(|f| f.callout_title.as_deref()))
                        .map(str::trim)
                        .filter(|s| !s.is_empty());
                    let mut block = match title {
                        Some(t) => format!("> [!{callout}] {t}"),
                        None => format!("> [!{callout}]"),
                    };
                    for line in value.lines() {
                        block.push_str("\n> ");
                        block.push_str(line);
                    }
                    block
                }
            } else {
                value.clone()
            };
        resolved_vars.insert(key.clone(), resolved);
    }

    // Substitute field placeholders; leave unknowns as-is (Leave mode). A
    // multi-line value on a `>`-prefixed line keeps the quote going.
    Ok(substitute_keys(
        &result,
        &resolved_vars,
        OnUnknown::Leave,
        QuotedLines::Bridge,
    ))
}

/// Sanitize the filename portion of a vault-relative path.
///
/// Splits on the last `/` and sanitizes only the filename part
/// ([`sanitize_filename_chars`]). Directory components are preserved as-is.
///
/// Note: `\` and `/` are NOT replaced here — they are path separators, not
/// part of the filename. The input should already be forward-slash normalized.
fn sanitize_path_filename(path: &str) -> String {
    match path.rfind('/') {
        Some(pos) => {
            let dir = &path[..=pos];
            let filename = &path[pos + 1..];
            format!("{dir}{}", sanitize_filename_chars(filename))
        }
        None => sanitize_filename_chars(path),
    }
}

/// Replace the characters Windows refuses in a filename (`?`, `*`, `<`, `>`,
/// `|`, `"`, `:` and every character below U+0020) with `-`, collapse
/// consecutive dashes, and trim trailing `.` and spaces, which Windows strips
/// from the end of a filename.
fn sanitize_filename_chars(name: &str) -> String {
    let sanitized: String = name
        .chars()
        .map(|c| match c {
            ':' | '?' | '*' | '<' | '>' | '|' | '"' => '-',
            c if c < ' ' => '-',
            _ => c,
        })
        .collect();

    // Collapse consecutive dashes
    let mut result = String::with_capacity(sanitized.len());
    let mut prev_dash = false;
    for c in sanitized.chars() {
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
    result.trim_end_matches(['.', ' ']).to_string()
}
