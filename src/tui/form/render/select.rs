//! The select dropdown: its options box, the archived options `Ctrl+E` shows
//! under the on-shelf ones, and the "+ Create" box.

use ratatui::{
    Frame,
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph},
};

use crate::app::FormState;
use crate::config::FieldConfig;
use crate::data::ArchivedOption;
use crate::tui::form::cells::str_cells;
use crate::tui::form::shelf::archived;

/// The archived part's one row when there's nothing in it to show.
pub const NO_ARCHIVED: &str = "no archived options";
/// The same, when there are archived options but the search hides them all.
pub const NO_ARCHIVED_MATCH: &str = "no archived options match";

/// Render a scrollable options list for select fields.
///
/// `field_rows` are the select's rows, counted from the top of `area`; the
/// list opens under them, or above them near the bottom of the form.
/// `search` is the current search buffer text. When non-empty, only
/// options matching the search (case-insensitive substring) are shown. An
/// empty `search` means show all options (the standard closed-list behaviour).
///
/// When the dropdown shows its archived options, they follow the on-shelf
/// ones, dimmed, each with its `last_removed` date on the right, or `—`. A row
/// too narrow for both keeps the name and drops the date. With no archived
/// option to show, one dimmed row says so.
pub(super) fn render_select_options(
    frame: &mut Frame,
    area: Rect,
    field_rows: std::ops::Range<usize>,
    field: &FieldConfig,
    form_state: &FormState,
    search: &str,
) {
    let all_options: &[String] = form_state
        .field_options
        .get(&field.name)
        .map_or(&[], Vec::as_slice);
    let archived_shown = archived::is_shown(form_state, &field.name);
    if all_options.is_empty() && !archived_shown {
        return;
    }
    let archived_all = archived::shown(form_state, &field.name, "");
    let archived = archived::shown(form_state, &field.name, search);

    // Apply search filter when the buffer is non-empty.
    let options: Vec<&String> = if search.is_empty() {
        all_options.iter().collect()
    } else {
        all_options
            .iter()
            .filter(|o| o.to_lowercase().contains(&search.to_lowercase()))
            .collect()
    };

    let current_value = form_state
        .field_values
        .get(&field.name)
        .map(|s| s.as_str())
        .unwrap_or("");

    // Both boxes open on the side the unfiltered list picks, so typing a
    // search never moves them across the field. The archived part counts at
    // least its one "none" row.
    let archived_rows = |shown: usize| if archived_shown { shown.max(1) } else { 0 };
    let side = super::anchor::select_min(all_options.len() + archived_rows(archived_all.len()));

    // When searching and no options match, show a "+ Create" affordance hint.
    if options.is_empty() && archived.is_empty() && !search.is_empty() {
        render_create_hint(frame, area, field_rows, side, search);
        return;
    }

    let total = options.len() + archived_rows(archived.len());
    let full = u16::try_from(total).unwrap_or(u16::MAX).saturating_add(2);
    let options_area = Rect {
        x: area.x + 4,
        width: area.width.saturating_sub(8).min(40),
        ..super::anchor::overlay_rows(area, field_rows, side, full)
    };

    // A box needs its two borders and a row or column inside them. In a
    // terminal a few columns wide the box starts past the right edge with no
    // width, and its `▼` hint would be drawn outside the buffer (#73).
    if options_area.height < 3 || options_area.width < 3 {
        return;
    }

    // Inner area excludes borders
    let inner = Rect {
        x: options_area.x + 1,
        y: options_area.y + 1,
        width: options_area.width.saturating_sub(2),
        height: options_area.height.saturating_sub(2),
    };

    let mut items: Vec<ListItem> = options
        .iter()
        .map(|opt| {
            let is_selected = opt.as_str() == current_value;
            let base_style = if is_selected {
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(Color::White)
            };
            let highlight_style = if is_selected {
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD | Modifier::UNDERLINED)
            } else {
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD)
            };
            let marker = if is_selected { "▸ " } else { "  " };
            ListItem::new(Line::from(name_spans(
                marker,
                opt,
                search,
                base_style,
                highlight_style,
            )))
        })
        .collect();

    // The ▼ overflow hint sits two cells in from the right edge, so a date
    // stops short of it when the list scrolls.
    let room = usize::from(inner.width).saturating_sub(if total > usize::from(inner.height) {
        2
    } else {
        0
    });
    if archived_shown {
        if archived.is_empty() {
            let text = if archived_all.is_empty() {
                NO_ARCHIVED
            } else {
                NO_ARCHIVED_MATCH
            };
            items.push(ListItem::new(Line::from(Span::styled(
                format!("  {text}"),
                Style::default().fg(Color::DarkGray),
            ))));
        }
        items.extend(
            archived
                .iter()
                .map(|o| archived_item(o, o.name == current_value, search, room)),
        );
    }

    let list = List::new(items).block(
        Block::default()
            .borders(Borders::ALL)
            .title(" Options ")
            .border_style(Style::default().fg(Color::Yellow)),
    );
    // Draw from the offset that keeps the selected option in the box, on its
    // last row once past the first screenful; the ▲/▼ hints use the same one.
    let selected_idx = options
        .iter()
        .position(|o| o.as_str() == current_value)
        .or_else(|| {
            archived
                .iter()
                .position(|o| o.name == current_value)
                .map(|i| options.len() + i)
        })
        .unwrap_or(0);
    let scroll = selected_idx.saturating_sub(usize::from(inner.height).saturating_sub(1));
    let mut list_state = ListState::default().with_offset(scroll);
    frame.render_widget(Clear, options_area);
    frame.render_stateful_widget(list, options_area, &mut list_state);
    crate::tui::render_overflow_hints(frame, inner, total, scroll);
}

/// The "+ Create" box, for a search that matches no option.
fn render_create_hint(
    frame: &mut Frame,
    area: Rect,
    field_rows: std::ops::Range<usize>,
    side: u16,
    search: &str,
) {
    let hint_area = Rect {
        x: area.x + 4,
        width: area.width.saturating_sub(8).min(40),
        ..super::anchor::overlay_rows(area, field_rows, side, 3)
    };
    if hint_area.height < 3 || hint_area.width < 3 {
        return;
    }
    let create_line = Line::from(vec![
        Span::styled(
            "  + ",
            Style::default()
                .fg(Color::Green)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled("Create ", Style::default().fg(Color::Green)),
        Span::styled(
            format!("\"{search}\""),
            Style::default()
                .fg(Color::Green)
                .add_modifier(Modifier::BOLD),
        ),
    ]);
    let hint = Paragraph::new(create_line).block(
        Block::default()
            .borders(Borders::ALL)
            .title(" New ")
            .border_style(Style::default().fg(Color::Green)),
    );
    frame.render_widget(Clear, hint_area);
    frame.render_widget(hint, hint_area);
}

/// An archived option's row: dimmed, or cyan when highlighted, with its date
/// or `—` against the right of `room` cells. When the row is too narrow for
/// the name, a space and the date, the date is left off and the name keeps
/// the row.
fn archived_item<'a>(
    option: &'a ArchivedOption,
    is_selected: bool,
    search: &str,
    room: usize,
) -> ListItem<'a> {
    let style = Style::default().fg(if is_selected {
        Color::Cyan
    } else {
        Color::DarkGray
    });
    let marker = if is_selected { "▸ " } else { "  " };
    let mut spans = name_spans(
        marker,
        &option.name,
        search,
        style,
        style.add_modifier(Modifier::UNDERLINED),
    );
    let date = option.removed.as_deref().unwrap_or("—");
    let used = str_cells(marker) + str_cells(&option.name);
    let date_cells = str_cells(date);
    if used + 1 + date_cells <= room {
        let pad = " ".repeat(room - used - date_cells);
        spans.push(Span::styled(format!("{pad}{date}"), style));
    }
    ListItem::new(Line::from(spans))
}

/// `marker` then `opt`, with the first run matching `search` (ignoring
/// case) in `highlight_style` and the rest in `base_style`.
///
/// The match is found char by char in the original string, avoiding
/// byte-index misalignment from case folding.
fn name_spans<'a>(
    marker: &str,
    opt: &'a str,
    search: &str,
    base_style: Style,
    highlight_style: Style,
) -> Vec<Span<'a>> {
    if !search.is_empty() {
        let search_chars: Vec<char> = search.chars().flat_map(|c| c.to_lowercase()).collect();
        let match_pos = opt.char_indices().find_map(|(byte_idx, _)| {
            let remaining = &opt[byte_idx..];
            let mut opt_chars = remaining.chars();
            let mut matched_bytes = 0usize;
            for &sc in &search_chars {
                match opt_chars.next() {
                    Some(oc) if oc.to_lowercase().next() == Some(sc) => {
                        matched_bytes += oc.len_utf8();
                    }
                    _ => return None,
                }
            }
            Some((byte_idx, matched_bytes))
        });
        if let Some((match_start, match_len)) = match_pos {
            let before = &opt[..match_start];
            let matched = &opt[match_start..match_start + match_len];
            let after = &opt[match_start + match_len..];
            return vec![
                Span::styled(format!("{marker}{before}"), base_style),
                Span::styled(matched, highlight_style),
                Span::styled(after, base_style),
            ];
        }
    }
    vec![Span::styled(format!("{marker}{opt}"), base_style)]
}
