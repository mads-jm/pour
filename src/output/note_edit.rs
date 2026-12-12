//! Edits to a note that already exists: frontmatter keys and one Markdown table.
//!
//! Text in, text out. [`apply_edits`] returns the whole edited note or an error,
//! and copies every byte it isn't editing. It refuses anything it doesn't fully
//! recognise, because the table it edits is the user's, and guessing which cell
//! they meant is how a note gets damaged.

use std::ops::Range;

use anyhow::{Context, Result, bail, ensure};

use crate::output::frontmatter::{
    FrontmatterValue, frontmatter_span, line_spans, patch_frontmatter_line,
};

/// Everything one rewrite changes in a note.
#[derive(Debug, Clone, Default)]
pub struct NoteEdits {
    /// Top-level frontmatter keys to set, replacing or inserting each.
    pub frontmatter: Vec<(String, FrontmatterValue)>,
    /// Edits to the log table, if any.
    pub table: Option<TableEdits>,
}

/// Edits to the first table under one heading.
#[derive(Debug, Clone)]
pub struct TableEdits {
    /// The heading's whole line, e.g. `## Log`.
    pub heading: String,
    /// The header row. A table whose header differs is refused.
    pub columns: Vec<String>,
    /// Applied in order, each to the result of the one before.
    pub edits: Vec<TableEdit>,
}

/// One edit to a table. Cell values are plain text: `|` and newlines are
/// handled on the way in.
#[derive(Debug, Clone)]
pub enum TableEdit {
    /// Add a row directly after the last one.
    AppendRow(Vec<String>),
    /// Replace one cell of the last row.
    SetCell { column: String, value: String },
    /// Add the heading and a table with these rows at the end of the note.
    Seed(Vec<Vec<String>>),
}

/// Apply `edits` to a note's text.
pub fn apply_edits(content: &str, edits: &NoteEdits) -> Result<String> {
    let mut text = content.to_string();
    for (key, value) in &edits.frontmatter {
        text = patch_frontmatter_line(&text, key, &value.to_yaml())?.0;
    }
    if let Some(table) = &edits.table {
        for edit in &table.edits {
            text = apply_table_edit(&text, table, edit)?;
        }
    }
    Ok(text)
}

/// The rows of the first table under `heading`, found and checked by the rules
/// the table edits use. Each cell is trimmed and read back to the value it was
/// written from, so `\|` is `|` again. `None` when the note has no `heading`.
///
/// A table this returns can take any [`TableEdit`] but [`TableEdit::Seed`], and
/// one it refuses, every edit refuses.
pub fn read_table(
    content: &str,
    heading: &str,
    columns: &[String],
) -> Result<Option<Vec<Vec<String>>>> {
    let log = TableEdits {
        heading: heading.to_string(),
        columns: columns.to_vec(),
        edits: Vec::new(),
    };
    let body = Body::parse(content)?;
    let Some(at) = body.find_heading(heading)? else {
        return Ok(None);
    };
    let table = body.find_table(Some(at), &log)?;
    let rows = table
        .rows
        .iter()
        .map(|row| {
            row.iter()
                .map(|cell| unescape_cell(content[cell.clone()].trim()))
                .collect()
        })
        .collect();
    Ok(Some(rows))
}

fn apply_table_edit(text: &str, log: &TableEdits, edit: &TableEdit) -> Result<String> {
    let body = Body::parse(text)?;
    let heading = body.find_heading(&log.heading)?;

    match edit {
        TableEdit::Seed(rows) => {
            ensure!(
                heading.is_none(),
                "there is already a {:?} heading",
                log.heading
            );
            seed(text, &body, log, rows)
        }
        TableEdit::AppendRow(cells) => {
            let table = body.find_table(heading, log)?;
            append_row(text, &body, &table, &format_row(cells, log)?)
        }
        TableEdit::SetCell { column, value } => {
            let table = body.find_table(heading, log)?;
            let index = log
                .columns
                .iter()
                .position(|c| c == column)
                .with_context(|| format!("there is no {column:?} column"))?;
            let cell = table
                .rows
                .last()
                .and_then(|row| row.get(index))
                .with_context(|| format!("the table under {:?} has no rows", log.heading))?;
            Ok(format!(
                "{} {} {}",
                &text[..cell.start],
                escape_cell(value),
                &text[cell.end..]
            ))
        }
    }
}

/// `row` on a line of its own, straight after the table's last one.
fn append_row(text: &str, body: &Body, table: &Table, row: &str) -> Result<String> {
    let last = &body.lines[table.last_line];
    let terminator = &text[last.end..last.next];
    Ok(if terminator.is_empty() {
        // The table ends the file, with no newline after it.
        let header = &body.lines[table.header];
        format!("{text}{}{row}", &text[header.end..header.next])
    } else {
        format!(
            "{}{row}{terminator}{}",
            &text[..last.next],
            &text[last.next..]
        )
    })
}

/// The heading and a new table, a blank line below everything else. A note with
/// no final newline still has none afterwards.
fn seed(text: &str, body: &Body, log: &TableEdits, rows: &[Vec<String>]) -> Result<String> {
    ensure!(
        !body.ends_in_fence,
        "the note ends inside an unclosed code fence"
    );
    let eol = if text.starts_with("---\r\n") {
        "\r\n"
    } else {
        "\n"
    };

    let mut lines = vec![
        log.heading.trim_end().to_string(),
        String::new(),
        format_row(&log.columns, log)?,
        format!("|{}", " --- |".repeat(log.columns.len())),
    ];
    for row in rows {
        lines.push(format_row(row, log)?);
    }

    let ended = text.ends_with('\n');
    let after_blank = body.lines.last().is_some_and(|l| l.is_blank());
    Ok(format!(
        "{text}{}{}{}{}",
        if ended { "" } else { eol },
        if ended && after_blank { "" } else { eol },
        lines.join(eol),
        if ended { eol } else { "" },
    ))
}

/// One table row, refusing a cell count that doesn't match the columns.
fn format_row(cells: &[String], log: &TableEdits) -> Result<String> {
    ensure!(
        !cells.is_empty() && cells.len() == log.columns.len(),
        "a row of {} cells doesn't fit a table of {} columns",
        cells.len(),
        log.columns.len()
    );
    let cells: Vec<String> = cells.iter().map(|c| escape_cell(c)).collect();
    Ok(format!("| {} |", cells.join(" | ")))
}

/// A value as it goes between two pipes: on one line, with `|` written `\|`.
///
/// Backslashes the value has right before a `|` are doubled, so the pipe stays
/// escaped for readers that count them and for readers that don't.
pub(crate) fn escape_cell(value: &str) -> String {
    let flat = value.replace("\r\n", " ").replace(['\r', '\n'], " ");
    let mut out = String::with_capacity(flat.len());
    let mut backslashes = 0;
    for c in flat.trim().chars() {
        if c == '|' {
            out.push_str(&"\\".repeat(backslashes + 1));
        }
        backslashes = if c == '\\' { backslashes + 1 } else { 0 };
        out.push(c);
    }
    out
}

/// A cell's text as [`escape_cell`] was given it. Inside a cell every `|` has
/// an odd run of backslashes before it, `2k + 1` of them for a value that had
/// `k`, so the run is halved and the pipe kept.
fn unescape_cell(cell: &str) -> String {
    let mut out = String::with_capacity(cell.len());
    let mut backslashes = 0;
    for c in cell.chars() {
        if c == '\\' {
            backslashes += 1;
            continue;
        }
        let kept = if c == '|' {
            backslashes / 2
        } else {
            backslashes
        };
        out.push_str(&"\\".repeat(kept));
        out.push(c);
        backslashes = 0;
    }
    out.push_str(&"\\".repeat(backslashes));
    out
}

/// A line of the note's body, as byte offsets into the whole note.
struct Line<'a> {
    text: &'a str,
    start: usize,
    /// End of the text, before the line terminator.
    end: usize,
    /// Start of the next line.
    next: usize,
    /// Inside a code fence, or the fence's own opening or closing line.
    fenced: bool,
}

impl Line<'_> {
    fn is_blank(&self) -> bool {
        self.text.trim().is_empty()
    }
}

/// Everything after the frontmatter block.
struct Body<'a> {
    lines: Vec<Line<'a>>,
    /// A code fence is still open at the end of the note.
    ends_in_fence: bool,
}

/// Where the log table is. `header` and `last_line` index [`Body::lines`].
struct Table {
    header: usize,
    /// The last row, or the delimiter row of a table that has none.
    last_line: usize,
    /// Each row's cells, as byte ranges into the note between the pipes.
    rows: Vec<Vec<Range<usize>>>,
}

impl<'a> Body<'a> {
    fn parse(text: &'a str) -> Result<Self> {
        let (_, closing) = frontmatter_span(text).context("note has no frontmatter block")?;
        let mut open: Option<(char, usize)> = None;
        let mut lines = Vec::new();
        // `closing` is where the closing `---` starts, so skip that line.
        for (start, end, next) in line_spans(&text[closing..]).into_iter().skip(1) {
            let (start, end, next) = (start + closing, end + closing, next + closing);
            let line = &text[start..end];
            let mut fenced = open.is_some();
            if let Some((marker, len, info)) = fence(line) {
                match open {
                    None => {
                        open = Some((marker, len));
                        fenced = true;
                    }
                    Some((m, l)) if m == marker && len >= l && info.trim().is_empty() => {
                        open = None;
                    }
                    Some(_) => {}
                }
            }
            lines.push(Line {
                text: line,
                start,
                end,
                next,
                fenced,
            });
        }
        Ok(Body {
            lines,
            ends_in_fence: open.is_some(),
        })
    }

    /// The line `heading` is on, if any. Having it twice is an error.
    fn find_heading(&self, heading: &str) -> Result<Option<usize>> {
        ensure!(
            heading_level(heading).is_some(),
            "{heading:?} is not a Markdown heading"
        );
        let mut found = (0..self.lines.len()).filter(|&i| {
            !self.lines[i].fenced && self.lines[i].text.trim_end() == heading.trim_end()
        });
        let first = found.next();
        ensure!(
            found.next().is_none(),
            "there is more than one {heading:?} heading"
        );
        Ok(first)
    }

    /// The first table in the heading's section, once all of it checks out.
    fn find_table(&self, heading: Option<usize>, log: &TableEdits) -> Result<Table> {
        let heading = heading.with_context(|| format!("there is no {:?} heading", log.heading))?;
        let level = heading_level(&log.heading);

        let section: Vec<usize> = (heading + 1..self.lines.len())
            .take_while(|&i| {
                let line = &self.lines[i];
                line.fenced || heading_level(line.text).is_none_or(|l| Some(l) > level)
            })
            .collect();
        let header = section
            .windows(2)
            .find(|w| {
                let (head, delimiter) = (&self.lines[w[0]], &self.lines[w[1]]);
                !head.fenced && head.text.contains('|') && is_delimiter_row(delimiter.text)
            })
            .map(|w| w[0])
            .with_context(|| format!("there is no table under {:?}", log.heading))?;

        let expected: Vec<String> = log.columns.iter().map(|c| escape_cell(c)).collect();
        let found: Vec<&str> = split_cells(self.lines[header].text)
            .unwrap_or_default()
            .into_iter()
            .map(|r| self.lines[header].text[r].trim())
            .collect();
        ensure!(
            found == expected,
            "the table under {:?} has columns {found:?}, not {expected:?}",
            log.heading
        );

        let mut table = Table {
            header,
            last_line: header + 1,
            rows: Vec::new(),
        };
        for (i, line) in self.lines.iter().enumerate().skip(header) {
            // What ends a table in Markdown, short of the end of the note.
            if line.is_blank() || line.fenced || heading_level(line.text).is_some() {
                break;
            }
            let cells = split_cells(line.text).unwrap_or_default();
            if cells.len() != expected.len() {
                bail!(
                    "this line of the table under {:?} isn't a row of {} cells: {:?}",
                    log.heading,
                    expected.len(),
                    line.text
                );
            }
            // It may be part of a list, and a new row at column 0 wouldn't be.
            ensure!(
                !line.text.starts_with(' '),
                "the table under {:?} is indented",
                log.heading
            );
            if i > header + 1 {
                table.last_line = i;
                table.rows.push(
                    cells
                        .into_iter()
                        .map(|r| line.start + r.start..line.start + r.end)
                        .collect(),
                );
            }
        }
        Ok(table)
    }
}

/// The text of `line` after the up to three spaces Markdown lets a block start
/// with. Four make it an indented code block.
fn block_start(line: &str) -> Option<&str> {
    let text = line.trim_start_matches(' ');
    (line.len() - text.len() <= 3).then_some(text)
}

/// The level of a `#` heading, or `None` if the line isn't one.
pub(crate) fn heading_level(line: &str) -> Option<usize> {
    let text = block_start(line)?;
    let rest = text.trim_start_matches('#');
    let level = text.len() - rest.len();
    let is_heading = (1..=6).contains(&level) && (rest.is_empty() || rest.starts_with([' ', '\t']));
    is_heading.then_some(level)
}

/// A code fence line: its character, its length, and the text after it.
fn fence(line: &str) -> Option<(char, usize, &str)> {
    let text = block_start(line)?;
    let marker = text.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let info = text.trim_start_matches(marker);
    let len = text.len() - info.len();
    (len >= 3 && !(marker == '`' && info.contains('`'))).then_some((marker, len, info))
}

/// Whether `line` is the `|---|:-:|` under a table's header.
fn is_delimiter_row(line: &str) -> bool {
    line.contains('|') && line.contains('-') && line.chars().all(|c| "|-: \t".contains(c))
}

/// The byte range of each cell in a `| a | b |` row, split on unescaped pipes.
///
/// `None` unless the row has both outer pipes. Markdown lets them be left off,
/// but Pour and Obsidian's table editor always write them, and without them a
/// line of prose and a row look alike.
fn split_cells(line: &str) -> Option<Vec<Range<usize>>> {
    let row = block_start(line)?;
    let first = line.len() - row.strip_prefix('|')?.len();
    let mut from = first;
    let mut cells = Vec::new();
    let mut escaped = false;
    for (i, c) in line.char_indices().skip_while(|&(i, _)| i < first) {
        if c == '|' && !escaped {
            cells.push(from..i);
            from = i + 1;
        }
        escaped = c == '\\' && !escaped;
    }
    line[from..].trim().is_empty().then_some(cells)
}
