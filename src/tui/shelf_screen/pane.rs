//! The history pane under the lists, and the rollup lines.
//!
//! The pane follows the highlight: the note's rollup line, its flags in words
//! with the key that fixes them, then its log as a table with `days`, oldest
//! row first. When the pane is too short for every row, the newest rows show
//! and `▲` marks the hidden ones above them.

use ratatui::{
    Frame,
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
};

use super::OpenShelf;
use super::flags::{self, Fix, Flag, MARK};
use super::history::{self, Ends, HistoryRow, NumberColumn, OptionRollup, ShelfRollup, Total};
use super::load::{Lists, Note, NoteRead};
use super::render::{dim, key};
use crate::config::ArchiveConfig;
use crate::shelf::Location;
use crate::tui::form::render::select::NO_DATE;
use crate::tui::render_overflow_hints;

/// The `removed` cell of a row whose end Pour doesn't know (§6.2).
pub const UNKNOWN: &str = "unknown";
/// The pane's note on a note with no log yet.
pub const NO_LOG: &str = "no log yet: this is the row the first archive or restock will write";
/// The header of the computed column.
pub const DAYS: &str = "days";
/// The key that runs a note's fix.
pub const FIX_KEY: &str = "f";
/// What `r` does for an on-shelf note with no open row.
pub const RESTOCK_FIX: &str = "add a row";

/// What the pane draws.
pub(super) enum Pane {
    /// Nothing is highlighted.
    Empty,
    /// A note that wasn't read, or whose read or log failed: wrapped.
    Message(Vec<Line<'static>>),
    /// The rollup line and any note above the table, which always show,
    /// then the table's header and rows.
    Table {
        head: Vec<Line<'static>>,
        rows: Vec<Line<'static>>,
    },
}

impl Pane {
    /// The rows the pane would fill if it had room.
    pub(super) fn len(&self) -> usize {
        match self {
            Pane::Empty => 0,
            // One spare row, for a message that wraps.
            Pane::Message(lines) => lines.len() + 1,
            Pane::Table { head, rows } => head.len() + rows.len(),
        }
    }
}

fn bold() -> Style {
    Style::default().add_modifier(Modifier::BOLD)
}

/// The pane for the highlighted note.
pub(super) fn pane(
    lists: &Lists,
    open: &OpenShelf,
    archive: &ArchiveConfig,
    columns: &[NumberColumn],
) -> Pane {
    pane_at(lists, open, open.highlight(), archive, columns)
}

/// The pane for the note at `index`, highlighted or not. The layout sizes
/// the pane from the note under `open.selected` even when the filter hides
/// it, so typing to no match doesn't make the lists taller.
pub(super) fn pane_at(
    lists: &Lists,
    open: &OpenShelf,
    index: Option<usize>,
    archive: &ArchiveConfig,
    columns: &[NumberColumn],
) -> Pane {
    let Some((note, location)) = index.and_then(|i| lists.get(i)) else {
        return Pane::Empty;
    };
    let name = Span::styled(format!(" {}", note.name), bold());
    let warn = Style::default().fg(Color::Yellow);
    let flags = flags::flags_at(lists, open.selected, archive);
    let flag_lines = flag_lines(note, location, &flags, open, archive);
    let read = match &note.read {
        NoteRead::NotRead(why) => {
            return Pane::Message(vec![
                Line::from(name),
                Line::from(Span::styled(format!(" not read: {why}"), dim())),
            ]);
        }
        NoteRead::Failed(error) => {
            return Pane::Message(vec![
                Line::from(name),
                Line::from(Span::styled(format!(" the read failed: {error}"), warn)),
            ]);
        }
        NoteRead::Read(read) => read,
    };
    let log = match &read.log {
        Ok(log) => log,
        Err(message) => {
            let mut lines = vec![
                Line::from(name),
                Line::from(Span::styled(format!(" {message}"), warn)),
            ];
            lines.extend(flag_lines);
            return Pane::Message(lines);
        }
    };

    let rows = history::rows(log, location, open.today);
    let rollup = history::option_rollup(&rows, columns);
    let mut head = vec![option_line(&note.name, &rollup, archive)];
    if log.rows.is_none() {
        head.push(Line::from(Span::styled(format!("   {NO_LOG}"), dim())));
    }
    head.extend(flag_lines);
    let backwards = flags
        .iter()
        .find_map(|f| match f {
            Flag::EndsBeforeStarts(rows) => Some(rows.as_slice()),
            _ => None,
        })
        .unwrap_or_default();
    let (header, rows) = table(archive, &rows, backwards);
    head.push(header);
    Pane::Table { head, rows }
}

/// One line per flag in words, each after the [`MARK`], then the key that
/// fixes them: `f` and the fix's name, or `r` for an on-shelf note with no
/// open row.
fn flag_lines(
    note: &Note,
    location: Location,
    flags: &[Flag],
    open: &OpenShelf,
    archive: &ArchiveConfig,
) -> Vec<Line<'static>> {
    let warn = Style::default().fg(Color::Yellow);
    let mut lines: Vec<Line<'static>> = flags
        .iter()
        .map(|flag| {
            let words = flags::words(flag, location, &open.shelf, archive);
            Line::from(Span::styled(format!(" {MARK} {words}"), warn))
        })
        .collect();
    let fix = match flags::fix(note, location, flags, archive) {
        Some(fix) => Some((FIX_KEY, flags::fix_name(&fix, archive))),
        None if flags::restock_fixes(flags) => Some(("r", RESTOCK_FIX.to_string())),
        None => None,
    };
    if let Some((k, what)) = &fix {
        lines.push(Line::from(vec![
            Span::raw("   press "),
            key(k),
            Span::raw(format!(" to {what}")),
        ]));
    }
    if matches!(
        flags::fix(note, location, flags, archive),
        Some(Fix::FinishMove)
    ) {
        // A note moved back to the shelf by hand looks the same on disk as
        // an archive whose move failed.
        lines.push(Line::from(vec![
            Span::styled("   moved it back yourself? press ", dim()),
            key("r"),
            Span::styled(" to keep it on the shelf", dim()),
        ]));
    }
    if fix.is_none()
        && let Some(k) = key_after_blocker(note, location, flags, archive)
    {
        lines.push(Line::from(Span::styled(
            format!("   once that's done by hand, {k} fixes the rest"),
            dim(),
        )));
    }
    lines
}

/// The table's header line and one line per row, in columns as wide as
/// their widest cell. A row in `backwards`, whose `removed` is before its
/// `added`, has the [`MARK`] before it.
fn table(
    archive: &ArchiveConfig,
    rows: &[HistoryRow],
    backwards: &[usize],
) -> (Line<'static>, Vec<Line<'static>>) {
    let mut header = archive.header_row();
    header.push(DAYS.to_string());
    let shown: Vec<Vec<String>> = rows
        .iter()
        .map(|row| {
            let mut cells = row.cells.clone();
            if row.ends == Ends::Unknown
                && let Some(removed) = cells.last_mut()
            {
                *removed = UNKNOWN.to_string();
            }
            cells.push(row.days.map_or(NO_DATE.to_string(), |d| d.to_string()));
            cells
        })
        .collect();
    let width = |s: &str| Span::raw(s).width();
    let widths: Vec<usize> = (0..header.len())
        .map(|i| {
            shown
                .iter()
                .filter_map(|cells| cells.get(i))
                .chain(header.get(i))
                .map(|c| width(c))
                .max()
                .unwrap_or_default()
        })
        .collect();
    let join = |cells: &[String], marked: bool| {
        let mut text = if marked {
            format!(" {MARK}")
        } else {
            String::from("  ")
        };
        for (i, cell) in cells.iter().enumerate() {
            let w = widths.get(i).copied().unwrap_or_default();
            text.push(' ');
            text.push_str(cell);
            text.push_str(&" ".repeat(w.saturating_sub(width(cell)) + 1));
        }
        text.trim_end().to_string()
    };
    let header = Line::from(Span::styled(
        join(&header, false),
        dim().add_modifier(Modifier::BOLD),
    ));
    let rows = shown
        .iter()
        .enumerate()
        .map(|(i, cells)| Line::from(join(cells, backwards.contains(&i))))
        .collect();
    (header, rows)
}

/// `<name> · <n> <count key> · <total> <header>… · avg <n> days`.
fn option_line(name: &str, rollup: &OptionRollup, archive: &ArchiveConfig) -> Line<'static> {
    let mut parts = vec![format!("{} {}", rollup.rows, archive.keys().count())];
    parts.extend(totals(&rollup.totals));
    if let Some(days) = rollup.average_days {
        parts.push(format!("avg {days} {DAYS}"));
    }
    Line::from(vec![
        Span::styled(format!(" {name}"), bold()),
        Span::raw(format!(" · {}", parts.join(" · "))),
    ])
}

/// The footer: `<year>: <n> <count key> · <total> <header>… · <n> on shelf`.
pub(super) fn shelf_line(rollup: &ShelfRollup, archive: &ArchiveConfig) -> Line<'static> {
    let mut parts = vec![format!("{} {}", rollup.rows, archive.keys().count())];
    parts.extend(totals(&rollup.totals));
    parts.push(format!("{} on shelf", rollup.on_shelf));
    Line::from(vec![
        Span::styled(format!(" {}:", rollup.year), bold()),
        Span::raw(format!(" {}", parts.join(" · "))),
    ])
}

fn totals(totals: &[Total]) -> Vec<String> {
    totals
        .iter()
        .map(|t| format!("{} {}", history::format_number(t.sum), t.header))
        .collect()
}

/// Draw `pane` into `area`.
pub(super) fn render(frame: &mut Frame, area: Rect, pane: Pane) {
    match pane {
        Pane::Empty => {}
        Pane::Message(lines) => {
            frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), area);
        }
        Pane::Table { head, rows } => {
            let head_height = u16::try_from(head.len())
                .unwrap_or(u16::MAX)
                .min(area.height);
            frame.render_widget(Paragraph::new(head), area);
            let rows_area = Rect {
                y: area.y + head_height,
                height: area.height - head_height,
                ..area
            };
            let room = usize::from(rows_area.height);
            let offset = rows.len().saturating_sub(room);
            let total = rows.len();
            let shown: Vec<Line> = rows.into_iter().skip(offset).collect();
            frame.render_widget(Paragraph::new(shown), rows_area);
            render_overflow_hints(frame, rows_area, total, offset);
        }
    }
}

/// The key that fixes the note's other flags once a flag that blocks every
/// fix (both folders, an unreadable log) is dealt with by hand, if any.
fn key_after_blocker(
    note: &Note,
    location: Location,
    flags: &[Flag],
    archive: &ArchiveConfig,
) -> Option<&'static str> {
    let rest: Vec<Flag> = flags
        .iter()
        .filter(|f| !matches!(f, Flag::BothFolders | Flag::UnreadableLog))
        .cloned()
        .collect();
    if rest.len() == flags.len() {
        None
    } else if flags::fix(note, location, &rest, archive).is_some() {
        Some(FIX_KEY)
    } else if flags::restock_fixes(&rest) {
        Some("r")
    } else {
        None
    }
}
