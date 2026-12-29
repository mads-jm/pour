//! Drawing the shelf prompts, over the form and over the shelf screen. The date and D7 prompts are small centred boxes
//! like the callout-title prompt. The restock overlay is the sub-form's modal.

use ratatui::{
    Frame,
    layout::{Position, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, Paragraph, Wrap},
};

use super::{ArchivedPrompt, DatePrompt, ShelfPrompt};
use crate::tui::form::overlays::sub_form;

/// Draw whichever shelf prompt is open.
pub(crate) fn render(frame: &mut Frame, area: Rect, prompt: &ShelfPrompt) {
    match prompt {
        ShelfPrompt::ArchiveDate(prompt) => render_date(frame, area, prompt),
        ShelfPrompt::Archived(prompt) => render_archived(frame, area, prompt),
        ShelfPrompt::Restock(overlay) => sub_form::render_rows(
            frame,
            area,
            &overlay.form,
            &overlay.rows,
            &format!(" Restock: {} ", overlay.name),
            "[ restock ]",
        ),
    }
}

fn key(text: &str) -> Span<'_> {
    Span::styled(text, Style::default().fg(Color::Yellow))
}

fn error_line(error: &str) -> Line<'_> {
    Line::from(Span::styled(
        format!("! {error}"),
        Style::default().fg(Color::Red).add_modifier(Modifier::BOLD),
    ))
}

/// Rows `line` takes when wrapped to `width`. Word wrap can take a row more
/// than the width alone says, so a wrapped line gets one spare.
fn wrapped_rows(line: &Line, width: usize) -> u16 {
    let rows = match line.width().max(1).div_ceil(width.max(1)) {
        1 => 1,
        n => n + 1,
    };
    u16::try_from(rows).unwrap_or(u16::MAX)
}

/// A centred box with `title`, `body` and `keys`, clamped to `area` so it is
/// drawn at any size: the prompt takes every key, so it must never vanish.
/// `keys` sits on the box's last rows and `body` fills the rows above, so a
/// box too short for both loses the end of `body` first. Below three rows or
/// columns there is no room for a border, and the lines are drawn without
/// one. Returns the area `body` is drawn in.
fn modal(frame: &mut Frame, area: Rect, title: String, body: Vec<Line>, keys: Line) -> Rect {
    let width = (area.width * 3 / 5)
        .max(40)
        .min(area.width.saturating_sub(4))
        .max(area.width.min(30));
    let bordered = width >= 3 && area.height >= 3;
    let border = if bordered { 2 } else { 0 };
    let inner_width = usize::from(width - border);
    let keys_rows = wrapped_rows(&keys, inner_width);
    let body_rows = body.iter().fold(0u16, |sum, l| {
        sum.saturating_add(wrapped_rows(l, inner_width))
    });
    let height = body_rows
        .saturating_add(keys_rows)
        .saturating_add(border)
        .min(area.height);
    let x = area.x + (area.width - width) / 2;
    let y = area.y + (area.height - height) / 2;
    let modal = Rect::new(x, y, width, height);
    frame.render_widget(Clear, modal);
    let inner = if bordered {
        let block = Block::default()
            .borders(Borders::ALL)
            .title(title)
            .border_style(Style::default().fg(Color::Cyan));
        let inner = block.inner(modal);
        frame.render_widget(block, modal);
        inner
    } else {
        modal
    };
    let keys_height = keys_rows.min(inner.height);
    let body_area = Rect {
        height: inner.height - keys_height,
        ..inner
    };
    let keys_area = Rect {
        y: inner.y + body_area.height,
        height: keys_height,
        ..inner
    };
    frame.render_widget(Paragraph::new(body).wrap(Wrap { trim: false }), body_area);
    frame.render_widget(Paragraph::new(keys).wrap(Wrap { trim: false }), keys_area);
    body_area
}

fn render_date(frame: &mut Frame, area: Rect, prompt: &DatePrompt) {
    let label = format!("{}: ", prompt.label);
    let mut body = vec![Line::from(vec![
        Span::styled(label.clone(), Style::default().fg(Color::Cyan)),
        Span::styled(prompt.buffer.clone(), Style::default().fg(Color::White)),
    ])];
    if let Some(error) = &prompt.error {
        body.push(error_line(error));
    }
    let keys = Line::from(vec![
        key("Enter"),
        Span::raw(format!(" {}  ", prompt.confirm)),
        key("Esc"),
        Span::raw(" cancel"),
    ]);
    let title = format!(" {} ", prompt.title);
    let inner = modal(frame, area, title, body, keys);
    let x = inner.x + (label.chars().count() + prompt.cursor) as u16;
    if inner.height > 0 && x < inner.x + inner.width {
        frame.set_cursor_position(Position::new(x, inner.y));
    }
}

fn render_archived(frame: &mut Frame, area: Rect, prompt: &ArchivedPrompt) {
    let body = prompt
        .error
        .as_deref()
        .map(error_line)
        .into_iter()
        .collect();
    let keys = Line::from(vec![
        key("r"),
        Span::raw(" restock  "),
        key("o"),
        Span::raw(" use once  "),
        key("Esc"),
        Span::raw(" cancel"),
    ]);
    modal(
        frame,
        area,
        format!(" '{}' is archived ", prompt.name),
        body,
        keys,
    );
}
