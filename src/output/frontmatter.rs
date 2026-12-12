use crate::config::{SubFieldConfig, SubFieldType};
use crate::output::FrontmatterComposite;
use std::collections::BTreeMap;

/// Characters that require a YAML value to be quoted.
const YAML_SPECIAL: &[char] = &[
    ':', '#', '{', '}', '[', ']', ',', '&', '*', '?', '|', '<', '>', '=', '!', '%', '@', '`', '"',
    '\'',
];

/// Characters that only require quoting when they appear at the start of a value.
const YAML_SPECIAL_START: &[char] = &['-'];

/// Generate YAML frontmatter from scalar key-value pairs and composite fields.
///
/// `date_str` is the pre-formatted `YYYY-MM-DD` date string derived from the
/// caller's `now` timestamp (server: `captured_at`-derived; TUI: `Local::now()`).
/// This avoids calling `Local::now()` internally so the frontmatter date honours
/// the `captured_at` contract (§10).
///
/// Rules:
/// - Empty values are skipped.
/// - A `date` field is auto-injected (today, `YYYY-MM-DD`) if not already
///   present, and is always placed first.
/// - Each value is written by [`FrontmatterValue::to_yaml`]: a `Number` or
///   `Bool` bare, a `Text` double-quoted when it holds YAML-special
///   characters or reads as a number or boolean.
/// - When a `Text` field's `list` flag is `true`, comma-separated values
///   (e.g. `"a, b, c"`) are emitted as a YAML sequence. Otherwise the value
///   is treated as a literal string and properly escaped.
/// - Composite fields are emitted as YAML sequence-of-mappings, with `number`
///   cells typed by [`FrontmatterValue::number_or_text`].
/// - `statics` (`[modules.<n>.frontmatter]`) are emitted after the captured
///   fields and before composites, exactly as written in the config — arrays
///   become YAML block sequences, scalars become scalars. The caller is
///   responsible for having already dropped any static whose key collides with
///   a captured field (see `write_create`), since duplicate YAML keys are
///   invalid.
pub fn generate_frontmatter(
    fields: &[(String, FrontmatterValue, bool)],
    composites: &[FrontmatterComposite<'_>],
    date_str: &str,
    statics: &[(&str, &toml::Value)],
) -> String {
    let mut lines: Vec<String> = Vec::new();

    // Check whether the caller already supplied a date field.
    let has_date = fields.iter().any(|(k, _, _)| k == "date");

    // Date always comes first.
    if !has_date {
        lines.push(format!("date: {date_str}"));
    }

    for (key, value, list) in fields {
        if matches!(value, FrontmatterValue::Text(text) if text.is_empty()) {
            continue;
        }

        // If the key is "date", emit it first (already handled above if missing).
        if key == "date" {
            // Insert date at the front so it stays first.
            let formatted = value.to_yaml();
            lines.insert(0, format!("date: {formatted}"));
            continue;
        }

        // Comma-separated → YAML list only when the field opts in via `list = true`.
        match value {
            FrontmatterValue::Text(text) if *list && text.contains(", ") => {
                lines.push(format!("{key}:"));
                for item in text.split(", ") {
                    let formatted = format_scalar(item);
                    lines.push(format!("  - {formatted}"));
                }
            }
            _ => {
                let formatted = value.to_yaml();
                lines.push(format!("{key}: {formatted}"));
            }
        }
    }

    // Static module frontmatter → scalars and block sequences.
    //
    // This cannot reuse the `list = true` path above: that only emits a
    // sequence when the value `contains(", ")`, so a single-element
    // `tags = ["lyra"]` would come out as the scalar `tags: lyra`. An array in
    // config means a sequence in YAML, whatever its length.
    for (key, value) in statics {
        match value {
            toml::Value::Array(items) => {
                if items.is_empty() {
                    continue;
                }
                lines.push(format!("{key}:"));
                for item in items {
                    lines.push(format!("  - {}", format_toml_scalar(item)));
                }
            }
            scalar => {
                let formatted = format_toml_scalar(scalar);
                if formatted.is_empty() {
                    continue;
                }
                lines.push(format!("{key}: {formatted}"));
            }
        }
    }

    // Composite fields → YAML sequence-of-mappings
    for (key, sub_fields, rows) in composites {
        if rows.is_empty() {
            continue;
        }
        lines.push(format!("{key}:"));
        for row in rows {
            format_composite_row(sub_fields, row, &mut lines);
        }
    }

    if lines.is_empty() {
        return String::from("---\n---\n");
    }

    let mut out = String::from("---\n");
    for line in &lines {
        out.push_str(line);
        out.push('\n');
    }
    out.push_str("---\n");
    out
}

/// Format a single composite row as YAML sequence item with mappings.
///
/// The first sub-field gets `  - key: val`, subsequent get `    key: val`.
fn format_composite_row(sub_fields: &[SubFieldConfig], row: &[String], lines: &mut Vec<String>) {
    for (i, sub) in sub_fields.iter().enumerate() {
        let cell = row.get(i).map(|s| s.as_str()).unwrap_or("");
        if cell.is_empty() {
            continue;
        }

        // A `number` cell is typed as a `number` field is: bare and
        // normalized, and `inf`/`NaN` quoted. The body table keeps it as typed.
        let formatted = if sub.field_type == SubFieldType::Number {
            FrontmatterValue::number_or_text(cell).to_yaml()
        } else {
            format_scalar(cell)
        };

        if i == 0
            || lines
                .last()
                .is_none_or(|l| !l.starts_with("  - ") && !l.starts_with("    "))
        {
            // First field in row: sequence item prefix
            lines.push(format!("  - {}: {formatted}", sub.name));
        } else {
            // Continuation fields: indented mapping
            lines.push(format!("    {}: {formatted}", sub.name));
        }
    }
}

/// Render a TOML scalar from `[modules.<n>.frontmatter]` as a YAML scalar.
///
/// Numbers and booleans pass through unquoted — they are typed in the config,
/// so they should stay typed in the frontmatter. Strings go through
/// `format_scalar`, which quotes only when YAML would otherwise misread them.
///
/// Arrays, tables, and datetimes are rejected by config validation
/// (`Config::is_frontmatter_value`) and so cannot arrive here; the fallback
/// keeps this function total rather than panicking if that guard ever moves.
fn format_toml_scalar(value: &toml::Value) -> String {
    match value {
        toml::Value::String(s) => format_scalar(s),
        toml::Value::Integer(i) => i.to_string(),
        toml::Value::Float(f) => f.to_string(),
        toml::Value::Boolean(b) => b.to_string(),
        other => format_scalar(&other.to_string()),
    }
}

/// Format a single scalar value, quoting if necessary.
pub fn format_scalar(value: &str) -> String {
    if needs_quoting(value) {
        // Order matters: backslashes first, then double-quotes, then newlines.
        let escaped = value
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\n', "\\n")
            .replace('\r', "\\r");
        format!("\"{escaped}\"")
    } else {
        value.to_string()
    }
}

/// Format a value for a `key: value` line.
pub fn format_value(value: &str) -> String {
    format_scalar(value)
}

// ── Read-only parse + single-key line patch (`update` mode) ──────────────────
//
// Everything below this line is deliberately *not* a YAML round-trip. Reading
// is safe; re-emitting is what destroys key order, quoting style, and comments.
// So the patcher edits exactly one line's bytes and leaves every other byte of
// the document — frontmatter and body alike — untouched.

/// A frontmatter scalar as `update` mode writes it.
///
/// Typed rather than pre-rendered because the two transports want different
/// encodings of the same value: the filesystem path splices a YAML scalar into
/// a line, while the API path sends a JSON body (`Content-Type: application/json`,
/// per the Local REST API's frontmatter PATCH contract).
#[derive(Debug, Clone, PartialEq)]
pub enum FrontmatterValue {
    Bool(bool),
    Number(f64),
    Text(String),
}

impl FrontmatterValue {
    /// A `number` field's value as create writes it: `Number` when `raw`,
    /// trimmed, parses as a finite number, so `18.0` lands as `18` and `1e3`
    /// as `1000`, as update mode writes them. Anything else stays `Text` and
    /// is written as before: `1-2` and `about 250` as plain strings, `inf` and
    /// `NaN` quoted, since Rust parses those as numbers but YAML reads them
    /// bare as strings.
    pub fn number_or_text(raw: &str) -> FrontmatterValue {
        match raw.trim().parse::<f64>() {
            Ok(n) if n.is_finite() => FrontmatterValue::Number(n),
            _ => FrontmatterValue::Text(raw.to_string()),
        }
    }

    /// The YAML scalar text spliced into a `key: value` line.
    ///
    /// Numbers and booleans stay bare so Obsidian reads them as typed
    /// properties — `format_value` would quote them (it quotes anything that
    /// parses as a number or matches a YAML reserved word), which is correct
    /// for a `text` capture and wrong for a `counter`.
    pub fn to_yaml(&self) -> String {
        match self {
            FrontmatterValue::Bool(b) => b.to_string(),
            FrontmatterValue::Number(n) => format_number(*n),
            FrontmatterValue::Text(s) => format_value(s),
        }
    }

    /// The JSON body for the API `PATCH … Target-Type: frontmatter` request.
    pub fn to_json(&self) -> String {
        match self {
            FrontmatterValue::Bool(b) => b.to_string(),
            FrontmatterValue::Number(n) => format_number(*n),
            FrontmatterValue::Text(s) => serde_json::Value::String(s.clone()).to_string(),
        }
    }
}

/// Render a number without a trailing `.0` when it is integral.
///
/// Matches the shape a `number` field produces from user input: someone who
/// typed `16` gets `16` back, not `16.0`. Non-integral values keep the shortest
/// round-tripping float form.
pub fn format_number(n: f64) -> String {
    if n.is_finite() && n.fract() == 0.0 && n.abs() < 1e15 {
        format!("{}", n as i64)
    } else {
        format!("{n}")
    }
}

/// Byte spans of every line in `s`: `(start, content_end, next_start)`.
///
/// `content_end` excludes the line terminator (both `\n` and `\r\n`);
/// `next_start` includes it. Working in byte offsets — rather than
/// `lines().collect()` and a re-join — is what makes byte-for-byte
/// preservation possible: untouched bytes are copied verbatim, terminators
/// included, so a CRLF note stays CRLF.
pub(crate) fn line_spans(s: &str) -> Vec<(usize, usize, usize)> {
    let bytes = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let start = i;
        let mut end = i;
        while end < bytes.len() && bytes[end] != b'\n' {
            end += 1;
        }
        let next = if end < bytes.len() { end + 1 } else { end };
        let mut content_end = end;
        if content_end > start && bytes[content_end - 1] == b'\r' {
            content_end -= 1;
        }
        out.push((start, content_end, next));
        i = next;
    }
    out
}

/// Locate the frontmatter block: `(first content byte, byte offset of the
/// closing delimiter line)`.
///
/// The block must open on the very first line, exactly as Obsidian requires.
/// A document whose body merely contains `---` is not a match.
pub(crate) fn frontmatter_span(content: &str) -> Option<(usize, usize)> {
    let lines = line_spans(content);
    let first = *lines.first()?;
    if &content[first.0..first.1] != "---" {
        return None;
    }
    for line in lines.iter().skip(1) {
        let text = &content[line.0..line.1];
        if text == "---" || text == "..." {
            return Some((first.2, line.0));
        }
    }
    None
}

/// Strip one layer of matched YAML quotes and the escapes they imply.
fn unquote(value: &str) -> String {
    let bytes = value.as_bytes();
    if bytes.len() >= 2 && bytes[0] == b'"' && bytes[bytes.len() - 1] == b'"' {
        return value[1..value.len() - 1]
            .replace("\\\"", "\"")
            .replace("\\n", "\n")
            .replace("\\r", "\r")
            .replace("\\\\", "\\");
    }
    if bytes.len() >= 2 && bytes[0] == b'\'' && bytes[bytes.len() - 1] == b'\'' {
        return value[1..value.len() - 1].replace("''", "'");
    }
    value.to_string()
}

/// Read the top-level scalar keys of a document's frontmatter block.
///
/// Returns `None` when the document has no frontmatter block at all. Nested
/// mappings, block sequence items, blank lines, and comments are skipped —
/// this exists to answer "what is `water` right now?", not to model YAML.
///
/// Values are returned with surrounding quotes stripped and no type coercion:
/// `water: null` yields `"null"`, and it is the caller's job to decide that a
/// counter reads it as `0`.
pub fn read_frontmatter(content: &str) -> Option<BTreeMap<String, String>> {
    read_scalars(content, false)
}

/// [`read_frontmatter`], with a trailing comment cut off each value before its
/// quotes are stripped, so `size: "340"  # this bag` reads as `340`.
pub fn read_frontmatter_uncommented(content: &str) -> Option<BTreeMap<String, String>> {
    read_scalars(content, true)
}

fn read_scalars(content: &str, uncomment: bool) -> Option<BTreeMap<String, String>> {
    let (start, end) = frontmatter_span(content)?;
    let block = &content[start..end];

    let mut map = BTreeMap::new();
    for (s, ce, _) in line_spans(block) {
        let line = &block[s..ce];
        // Indented lines belong to a parent key; `-` opens a sequence item.
        if line.starts_with(' ') || line.starts_with('\t') || line.starts_with('-') {
            continue;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        if key.is_empty() {
            continue;
        }
        let value = value.trim();
        let value = if uncomment {
            strip_comment(value)
        } else {
            value
        };
        map.insert(key.trim().to_string(), unquote(value));
    }
    Some(map)
}

/// Whether a single-key patch replaced an existing line or inserted a new one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatchOutcome {
    Replaced,
    /// The key was absent from the frontmatter block and has been added
    /// (spec §2.4 — capture first, then tell the user their template is stale).
    Inserted,
}

/// Why a single-key patch refused to touch the document.
#[derive(Debug, Clone, PartialEq)]
pub enum PatchLineError {
    /// The document has no `---` frontmatter block opening on line 1.
    NoFrontmatterBlock,
    /// The key's current value spans more than one line — a block sequence, a
    /// block scalar, a wrapped plain or quoted string, or a `[`/`{` collection
    /// closed further down. Replacing only the `key:` line would orphan its
    /// continuation lines, so the patch aborts rather than corrupt the note.
    MultilineValue(String),
}

impl std::fmt::Display for PatchLineError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PatchLineError::NoFrontmatterBlock => {
                write!(f, "note has no frontmatter block to patch")
            }
            PatchLineError::MultilineValue(key) => write!(
                f,
                "frontmatter key '{key}' holds a multi-line value; refusing to patch it"
            ),
        }
    }
}

impl std::error::Error for PatchLineError {}

/// Whether a YAML value opens a quote, `[` or `{` that this line doesn't close.
fn leaves_value_open(value: &str) -> bool {
    value.starts_with(['"', '\'', '[', '{']) && scan_value(value).1
}

/// `value` without a trailing comment, or the whitespace before it.
fn strip_comment(value: &str) -> &str {
    match scan_value(value).0 {
        Some(at) => value[..at].trim_end(),
        None => value,
    }
}

/// Scan a one-line YAML value: where a trailing comment starts, if there is
/// one, and whether the value opens a quote, `[` or `{` that the line doesn't
/// close. Quotes and brackets only count in a value that starts with one. In a
/// plain value they are text, and only a `#` after whitespace means anything.
/// That whitespace is a space or a tab, as in YAML: `Market\u{a0}#2` is one
/// value, with no comment.
fn scan_value(value: &str) -> (Option<usize>, bool) {
    let flow = value.starts_with(['"', '\'', '[', '{']);
    let mut depth = 0usize;
    let mut quote = None;
    // `last` is the previous character; `token` the previous non-space one. A
    // quote only opens at the start of a token, so the apostrophe in `[it's]`
    // is text. A doubled `''` closes and reopens.
    let (mut last, mut token) = (' ', ',');
    let mut chars = value.char_indices();
    while let Some((at, c)) = chars.next() {
        match (quote, c) {
            (Some('"'), '\\') => {
                chars.next();
            }
            (Some(q), _) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '#') if matches!(last, ' ' | '\t') => return (Some(at), depth > 0),
            (None, _) if !flow => {}
            (None, '"' | '\'') if token == c || "[{,:".contains(token) => quote = Some(c),
            (None, '[' | '{') => depth += 1,
            (None, ']' | '}') => depth = depth.saturating_sub(1),
            (None, _) => {}
        }
        last = c;
        if !c.is_whitespace() {
            token = c;
        }
    }
    (None, quote.is_some() || depth > 0)
}

/// Replace (or insert) a single top-level frontmatter key, line-level.
///
/// `yaml_value` is spliced verbatim after `key: ` — callers pass
/// [`FrontmatterValue::to_yaml`], which has already done any quoting.
///
/// Guarantees, all pinned by tests: key order is unchanged, every untouched
/// line survives byte-for-byte (including its original terminator and any
/// comment), and the body is never read let alone rewritten. A missing key is
/// appended as the last line of the existing block.
pub fn patch_frontmatter_line(
    content: &str,
    key: &str,
    yaml_value: &str,
) -> Result<(String, PatchOutcome), PatchLineError> {
    let (start, end) = frontmatter_span(content).ok_or(PatchLineError::NoFrontmatterBlock)?;
    let block = &content[start..end];
    let spans = line_spans(block);

    for (i, &(s, ce, _)) in spans.iter().enumerate() {
        let line = &block[s..ce];
        if line.starts_with(' ') || line.starts_with('\t') || line.starts_with('-') {
            continue;
        }
        let Some((line_key, line_value)) = line.split_once(':') else {
            continue;
        };
        if line_key.trim() != key {
            continue;
        }

        // Block scalar (`key: |`, `key: >`), a value carried on by the next
        // line, or a quote or bracket left open — in every case the value is
        // not this one line.
        let rest = line_value.trim();
        let opens_block = rest.starts_with('|') || rest.starts_with('>');
        let continues = spans[i + 1..]
            .iter()
            .map(|&(ns, nce, _)| &block[ns..nce])
            .find(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'))
            .is_some_and(|l| l.starts_with([' ', '\t', '-']));
        if opens_block || continues || leaves_value_open(rest) {
            return Err(PatchLineError::MultilineValue(key.to_string()));
        }

        let mut out = String::with_capacity(content.len() + yaml_value.len());
        out.push_str(&content[..start + s]);
        out.push_str(key);
        out.push_str(": ");
        out.push_str(yaml_value);
        out.push_str(&content[start + ce..]);
        return Ok((out, PatchOutcome::Replaced));
    }

    // Key absent — append it as the block's last line, matching the line
    // terminator the document already uses.
    let terminator = if content[..start].ends_with("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let mut out = String::with_capacity(content.len() + key.len() + yaml_value.len() + 4);
    out.push_str(&content[..end]);
    out.push_str(key);
    out.push_str(": ");
    out.push_str(yaml_value);
    out.push_str(terminator);
    out.push_str(&content[end..]);
    Ok((out, PatchOutcome::Inserted))
}

/// YAML bare words that must be quoted to prevent type coercion.
const YAML_RESERVED: &[&str] = &["true", "false", "null", "yes", "no", "on", "off"];

/// Determine whether a YAML scalar needs quoting.
fn needs_quoting(value: &str) -> bool {
    if value.is_empty() {
        return false;
    }
    // Reserved bare words (case-insensitive).
    if YAML_RESERVED.iter().any(|&w| value.eq_ignore_ascii_case(w)) {
        return true;
    }
    // Numeric-looking strings would be parsed as numbers by a YAML parser.
    if value.trim().parse::<f64>().is_ok() {
        return true;
    }
    if value.starts_with(YAML_SPECIAL_START) {
        return true;
    }
    // Literal newlines or carriage returns require quoting.
    if value.contains('\n') || value.contains('\r') {
        return true;
    }
    value.chars().any(|c| YAML_SPECIAL.contains(&c))
}
