//! Drawing the picker and the shelf screen, at any terminal size.
//!
//! The screen is a title, the two lists, the history pane, the shelf's
//! rollup and the key hints, one rule between each part. The lists scroll to
//! keep the highlight in view and mark hidden rows with
//! [`render_overflow_hints`]. A flagged note has the flag mark before its
//! name. A row too narrow for its name and its columns drops columns from the
//! right before the name is cut. The filter line, while open or holding
//! text, takes the row above the key hints, clear of the status line that
//! covers the last row. The key hints shorten only below [`MIN_WIDTH`] by
//! [`MIN_HEIGHT`].

use ratatui::{
    Frame,
    layout::{Alignment, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
};

use super::filter::{self, NO_MATCH};
use super::flags::{self, MARK};
use super::history;
use super::load::{Lists, Note};
use super::pane::FIX_KEY;
use super::{OpenShelf, Origin, ShelfState, pane};
use crate::app::App;
use crate::config::{ArchiveConfig, TemplateConfig};
use crate::shelf::Location;
use crate::tui::form::render::select::{NO_DATE, age_hint};
use crate::tui::form::shelf::{MIN_HEIGHT, MIN_WIDTH, render_prompt};
use crate::tui::render_overflow_hints;

/// The on-shelf list's title.
pub const ON_SHELF: &str = "ON SHELF";
/// The archived list's title.
pub const ARCHIVED: &str = "ARCHIVED";
/// The age column's header.
const AGE: &str = "age";

/// Draw the picker, or the open shelf with any prompt over it.
pub fn render(app: &App, frame: &mut Frame) {
    let area = frame.area();
    let Some(state) = &app.shelf else {
        return;
    };
    match &state.open {
        None => render_picker(frame, area, state),
        Some(open) => {
            let template = app
                .config
                .templates
                .as_ref()
                .and_then(|t| t.get(&open.shelf.template));
            if let Some(template) = template
                && let Some(archive) = &template.archive
            {
                // `q` leaves Pour from a lone shelf `pour shelf` opened.
                let leave = match (state.origin, state.shelves.len()) {
                    (Origin::Cli, 1) => "quit",
                    _ => "back",
                };
                render_shelf(frame, area, open, template, archive, leave);
            }
            if let Some(prompt) = &open.prompt {
                render_prompt(frame, area, prompt);
            }
        }
    }
}

pub(super) fn key(text: &str) -> Span<'_> {
    Span::styled(text, Style::default().fg(Color::Yellow))
}

pub(super) fn dim() -> Style {
    Style::default().fg(Color::DarkGray)
}

fn rule(frame: &mut Frame, area: Rect) {
    let line = "─".repeat(usize::from(area.width));
    frame.render_widget(Paragraph::new(line).style(dim()), area);
}

/// Whether the terminal is below the floor where key hints shorten.
fn below_floor(area: Rect) -> bool {
    area.width < MIN_WIDTH || area.height < MIN_HEIGHT
}

/// `(key, what it does)` pairs as one hint line, or below the floor, the
/// keys alone.
fn hints(area: Rect, pairs: &[(&'static str, String)]) -> Line<'static> {
    let short = below_floor(area);
    let mut spans = vec![Span::raw(" ")];
    for (i, (k, what)) in pairs.iter().enumerate() {
        if i > 0 {
            spans.push(Span::raw(if short { " " } else { "  " }));
        }
        spans.push(key(k));
        if !short {
            spans.push(Span::raw(format!(" {what}")));
        }
    }
    Line::from(spans)
}

/// The first row to draw of `total` rows in `height`, so row `at` shows.
fn scroll(at: usize, total: usize, height: usize) -> usize {
    at.saturating_sub(height.saturating_sub(1))
        .min(total.saturating_sub(height))
}

/// Draw `lines` into `area`, from `offset`, with the overflow hints.
fn scrolled(frame: &mut Frame, area: Rect, lines: Vec<Line<'static>>, offset: usize) {
    let total = lines.len();
    let shown: Vec<Line> = lines
        .into_iter()
        .skip(offset)
        .take(usize::from(area.height))
        .collect();
    frame.render_widget(Paragraph::new(shown), area);
    render_overflow_hints(frame, area, total, offset);
}

/// `area` cut into `last` rows at the bottom, then rows of `top`'s heights
/// from the top, and whatever is left between them, as (top rows, middle,
/// bottom). The bottom is cut first, so it is the last part to go when
/// `area` is short. A part that doesn't fit is empty.
fn split<const N: usize>(area: Rect, top: [u16; N], last: u16) -> ([Rect; N], Rect, Rect) {
    let last = last.min(area.height);
    let bottom = area.bottom() - last;
    let mut y = area.y;
    let rows = top.map(|h| {
        let h = h.min(bottom - y);
        y += h;
        Rect {
            y: y - h,
            height: h,
            ..area
        }
    });
    let middle = Rect {
        y,
        height: bottom - y,
        ..area
    };
    let last = Rect {
        y: bottom,
        height: last,
        ..area
    };
    (rows, middle, last)
}

/// The picker: a title, a rule, the shelves, and the keys.
fn render_picker(frame: &mut Frame, area: Rect, state: &ShelfState) {
    let ([title, top_rule], list, keys) = split(area, [1, 1], 1);
    let bold = Style::default()
        .fg(Color::Cyan)
        .add_modifier(Modifier::BOLD);
    frame.render_widget(Paragraph::new(Span::styled(" Shelves", bold)), title);
    rule(frame, top_rule);

    let lines: Vec<Line> = state
        .shelves
        .iter()
        .enumerate()
        .map(|(i, shelf)| {
            if i == state.picked {
                Line::from(Span::styled(format!(" ▸ {}", shelf.label()), bold))
            } else {
                Line::from(format!("   {}", shelf.label()))
            }
        })
        .collect();
    let offset = scroll(state.picked, lines.len(), usize::from(list.height));
    scrolled(frame, list, lines, offset);

    let leave = match state.origin {
        Origin::Cli => "quit",
        Origin::Dashboard => "back",
    };
    let pairs = [("↑↓", "move"), ("Enter", "open"), ("q", leave)];
    let pairs: Vec<(&'static str, String)> = pairs
        .into_iter()
        .skip(usize::from(below_floor(area)))
        .map(|(k, what)| (k, what.to_string()))
        .collect();
    let line = hints(area, &pairs);
    frame.render_widget(Paragraph::new(line), keys);
}

fn render_shelf(
    frame: &mut Frame,
    area: Rect,
    open: &OpenShelf,
    template: &TemplateConfig,
    archive: &ArchiveConfig,
    leave: &'static str,
) {
    let columns = history::number_columns(template, archive);
    let (pane, layout_len) = match &open.view {
        Ok(lists) => {
            let pane = pane::pane(lists, open, archive, &columns);
            let len = match open.highlight() {
                Some(_) => pane.len(),
                None => pane::pane_at(lists, open, Some(open.selected), archive, &columns).len(),
            };
            (pane, len)
        }
        Err(_) => (pane::Pane::Empty, 0),
    };
    // The keys take the last row and the title the first. Between them, a
    // rule, the lists, then a rule, the pane, a rule and the shelf's rollup.
    // The pane gets at most half of the rows the fixed ones leave. Below five
    // rows between, the lists take them all. The filter line, while shown,
    // sits above the keys and takes the pane's last row, or the lists' when
    // the pane has none. The pane is sized from the note under the highlight
    // even when the filter hides it. Together these keep the lists' height,
    // and so the columns they drop, the same with and without a filter.
    let ([title], middle, keys) = split(area, [1], 1);
    let shown = u16::from(open.filter.shown());
    let pane_height = u16::try_from(layout_len)
        .unwrap_or(u16::MAX)
        .min(middle.height.saturating_sub(5) / 2);
    let (rule_1, list, [rule_2, pane_area, rule_3, totals], filter_row) = if middle.height < 5 {
        let ([], list, filter_row) = split(middle, [], shown);
        let none = Rect {
            height: 0,
            ..middle
        };
        (none, list, [none; 4], filter_row)
    } else {
        let steal = shown.min(pane_height);
        let ([rule_1], list, bottom) = split(middle, [1], pane_height + 3 + shown - steal);
        let (parts, _, filter_row) = split(bottom, [1, pane_height - steal, 1, 1], shown);
        (rule_1, list, parts, filter_row)
    };

    render_title(frame, title, open);
    for r in [rule_1, rule_2, rule_3] {
        rule(frame, r);
    }
    match &open.view {
        Err(message) => {
            let text = Paragraph::new(Span::styled(
                format!(" {message}"),
                Style::default().fg(Color::Yellow),
            ))
            .wrap(Wrap { trim: false });
            frame.render_widget(text, list);
        }
        Ok(lists) => {
            render_lists(frame, list, lists, open, archive);
            if open.filter.shown() {
                filter::render(frame, filter_row, &open.filter);
            }
            pane::render(frame, pane_area, pane);
            let rollup = history::shelf_rollup(lists, &columns, open.today);
            frame.render_widget(Paragraph::new(pane::shelf_line(&rollup, archive)), totals);
        }
    }
    frame.render_widget(Paragraph::new(key_line(area, open, archive, leave)), keys);
}

fn render_title(frame: &mut Frame, area: Rect, open: &OpenShelf) {
    let left = format!(" Shelf · {}", open.shelf.label());
    let style = Style::default()
        .fg(Color::Cyan)
        .add_modifier(Modifier::BOLD);
    frame.render_widget(Paragraph::new(Span::styled(left.clone(), style)), area);
    if let Ok(lists) = &open.view {
        let right = format!(
            "{} on shelf · {} archived ",
            lists.on_shelf.len(),
            lists.archived.len()
        );
        let room = usize::from(area.width);
        if Span::raw(&left).width() + 1 + Span::raw(&right).width() <= room {
            let right = Paragraph::new(Span::styled(right, dim())).alignment(Alignment::Right);
            frame.render_widget(right, area);
        }
    }
}

/// The keys that act on the highlighted row: `a` on an on-shelf note that
/// was read, `r` on any note, `f` and the fix's name on a note with a fix,
/// then `/` on a listed shelf, and `q` always, with what it does from here.
/// While the filter line is open, its own keys instead.
fn key_line(
    area: Rect,
    open: &OpenShelf,
    archive: &ArchiveConfig,
    leave: &'static str,
) -> Line<'static> {
    if open.filter.typing {
        let pairs = [("↑↓", "move"), ("Enter", "keep"), ("Esc", "clear")];
        return hints(area, &pairs.map(|(k, what)| (k, what.to_string())));
    }
    let lists = open.view.as_ref().ok();
    let highlighted = open.highlight().and_then(|i| lists?.get(i));
    let mut pairs = Vec::new();
    if let Some((note, Location::Shelf)) = highlighted
        && note.content().is_some()
    {
        pairs.push(("a", "archive".to_string()));
    }
    if highlighted.is_some() {
        pairs.push(("r", "restock".to_string()));
    }
    if let (Some(lists), Some((note, location))) = (lists, highlighted) {
        let flags = flags::flags_at(lists, open.selected, archive);
        if let Some(fix) = flags::fix(note, location, &flags, archive) {
            pairs.push((FIX_KEY, flags::fix_name(&fix, archive)));
        }
    }
    let quit = ("q", leave.to_string());
    if lists.is_some() {
        // `/ filter` shows only where `q` still fits after it: the key that
        // leaves matters more than the hint for one that narrows.
        let mut with = pairs.clone();
        with.extend([("/", "filter".to_string()), quit.clone()]);
        if hints(area, &with).width() <= usize::from(area.width) {
            pairs.push(("/", "filter".to_string()));
        }
    }
    pairs.push(quit);
    hints(area, &pairs)
}

/// One list row's cells after the name: the row count, then the on-shelf
/// list's last `added` and age, or the archived list's `last_removed`.
fn cells(note: &Note, location: Location, open: &OpenShelf) -> Vec<String> {
    let Some(read) = note.content() else {
        return match location {
            Location::Shelf => vec![NO_DATE.to_string(); 3],
            Location::Archive => vec![NO_DATE.to_string(); 2],
        };
    };
    let count = history::row_count(&read.log).map_or(NO_DATE.to_string(), |n| n.to_string());
    match location {
        Location::Shelf => {
            let added = read
                .log
                .as_ref()
                .ok()
                .map(|log| {
                    log.rows
                        .as_ref()
                        .and_then(|rows| rows.last())
                        .and_then(|row| row.first().cloned())
                        .unwrap_or_else(|| log.seed_row("").swap_remove(0))
                })
                .filter(|added| !added.is_empty())
                .unwrap_or_else(|| NO_DATE.to_string());
            vec![count, added, age_hint(read.shelf_date, open.today)]
        }
        Location::Archive => {
            let removed = read
                .removed
                .map_or(NO_DATE.to_string(), |d| d.format("%Y-%m-%d").to_string());
            vec![count, removed]
        }
    }
}

/// A list row: the note's name, its cells, and whether it is flagged.
type Row = (String, Vec<String>, bool);

fn render_lists(
    frame: &mut Frame,
    area: Rect,
    lists: &Lists,
    open: &OpenShelf,
    archive: &ArchiveConfig,
) {
    let headers = archive.header_row();
    let added = headers.first().cloned().unwrap_or_default();
    let removed = headers.last().cloned().unwrap_or_default();
    let count = archive.keys().count().to_string();
    let shelf_heads = [count.clone(), added, AGE.to_string()];
    let archive_heads = [count, removed];

    let both = flags::in_both(lists);
    let row = |n: &Note, location| {
        let flagged =
            !flags::flags(n, location, both.contains(n.name.as_str()), archive).is_empty();
        (n.name.clone(), cells(n, location, open), flagged)
    };
    let shelf_rows: Vec<Row> = lists
        .on_shelf
        .iter()
        .map(|n| row(n, Location::Shelf))
        .collect();
    let archive_rows: Vec<Row> = lists
        .archived
        .iter()
        .map(|n| row(n, Location::Archive))
        .collect();
    // The mark's column, there only when a note is flagged.
    let lead = if shelf_rows.iter().chain(&archive_rows).any(|(_, _, f)| *f) {
        2
    } else {
        0
    };

    // Column widths, shared by both lists so they line up.
    let width = |s: &str| Span::raw(s).width();
    let mut widths = [0usize; 3];
    for (heads, rows) in [
        (&shelf_heads[..], &shelf_rows),
        (&archive_heads[..], &archive_rows),
    ] {
        for (i, head) in heads.iter().enumerate() {
            widths[i] = widths[i].max(width(head));
        }
        for (_, cells, _) in rows.iter() {
            for (i, cell) in cells.iter().enumerate() {
                widths[i] = widths[i].max(width(cell));
            }
        }
    }
    let name_width = shelf_rows
        .iter()
        .chain(&archive_rows)
        .map(|(name, _, _)| width(name))
        .chain([width(ON_SHELF), width(ARCHIVED)])
        .max()
        .unwrap_or_default();
    // Drop columns from the right until the longest name fits beside them,
    // and beside the two cells an overflow hint takes when the list scrolls.
    let lines = 2 + shelf_rows.len().max(1) + archive_rows.len().max(1);
    let hint = if lines > usize::from(area.height) {
        2
    } else {
        0
    };
    let mut kept = widths.len();
    while kept > 0
        && 3 + lead + name_width + widths[..kept].iter().map(|w| w + 2).sum::<usize>() + hint
            > usize::from(area.width)
    {
        kept -= 1;
    }

    let pad =
        |text: &str, to: usize| format!("{text}{}", " ".repeat(to.saturating_sub(width(text))));
    let columns = |cells: &[String]| -> String {
        cells
            .iter()
            .take(kept)
            .enumerate()
            .map(|(i, cell)| {
                // The count and the age right-aligned, the dates left.
                let gap = " ".repeat(widths[i].saturating_sub(width(cell)));
                if i == 1 {
                    format!("  {cell}{gap}")
                } else {
                    format!("  {gap}{cell}")
                }
            })
            .collect()
    };
    let heading = |title: &str, heads: &[String]| {
        Line::from(vec![
            Span::styled(
                format!(" {}", pad(title, lead + name_width + 2)),
                dim().add_modifier(Modifier::BOLD),
            ),
            Span::styled(columns(heads), dim()),
        ])
    };

    // Only the rows the filter matches are drawn. Everything above is worked
    // out from every note, so typing never moves a column.
    let highlight = open.highlight();
    let mut lines = Vec::new();
    let mut at = 0;
    let mut index = 0;
    for (title, rows, heads, empty) in [
        (
            ON_SHELF,
            &shelf_rows,
            &shelf_heads[..],
            "nothing on the shelf",
        ),
        (
            ARCHIVED,
            &archive_rows,
            &archive_heads[..],
            "nothing archived",
        ),
    ] {
        lines.push(heading(title, heads));
        if !rows.iter().any(|(name, _, _)| open.filter.matches(name)) {
            let empty = if rows.is_empty() { empty } else { NO_MATCH };
            lines.push(Line::from(Span::styled(format!("   {empty}"), dim())));
        }
        for (name, cells, flagged) in rows.iter() {
            let selected = Some(index) == highlight;
            index += 1;
            if !open.filter.matches(name) {
                continue;
            }
            if selected {
                at = lines.len();
            }
            let (marker, style) = if selected {
                (
                    " ▸ ",
                    Style::default()
                        .fg(Color::Cyan)
                        .add_modifier(Modifier::BOLD),
                )
            } else {
                ("   ", Style::default())
            };
            let mark = match (lead, flagged) {
                (0, _) => String::new(),
                (_, true) => format!("{MARK} "),
                (_, false) => "  ".to_string(),
            };
            lines.push(Line::from(vec![
                Span::styled(marker, style),
                Span::styled(mark, Style::default().fg(Color::Yellow)),
                Span::styled(pad(name, name_width), style),
                Span::styled(columns(cells), dim()),
            ]));
        }
    }
    let offset = scroll(at, lines.len(), usize::from(area.height));
    scrolled(frame, area, lines, offset);
}
