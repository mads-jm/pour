use ratatui::{
    Frame,
    layout::{Position, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, Paragraph},
};

use crate::app::{FormState, SubFormState};
use crate::config::{TemplateFieldConfig, TemplateFieldType};
use crate::tui::form::FormAction;

/// The smallest terminal the modal opens in. Below it, a novel value takes
/// the typed text instead of opening the sub-form, and the restock overlay
/// doesn't open. A modal already open when the terminal shrinks still draws,
/// clamped to the terminal.
pub(in crate::tui::form) const MIN_HEIGHT: u16 = 10;
pub(in crate::tui::form) const MIN_WIDTH: u16 = 30;

/// Whether the terminal is at least [`MIN_WIDTH`] by [`MIN_HEIGHT`]. When its
/// size can't be read, as in tests, it counts as 80 by 24.
pub(in crate::tui::form) fn terminal_fits() -> bool {
    let (width, height) = crossterm::terminal::size().unwrap_or((80, 24));
    height >= MIN_HEIGHT && width >= MIN_WIDTH
}

// ── Render ────────────────────────────────────────────────────────────────────

/// Render a centered modal overlay for template-driven inline note creation.
///
/// Shows the template fields with the same visual style as the main form.
/// A `[ create ]` button at the bottom submits the sub-form.
pub(in crate::tui::form) fn render(
    frame: &mut Frame,
    area: Rect,
    sub_form: &SubFormState,
    template: &crate::config::TemplateConfig,
) {
    let title = format!(" New: {} ", sub_form.note_name);
    render_rows(
        frame,
        area,
        sub_form,
        &template.fields,
        &title,
        "[ create ]",
    );
}

/// The sub-form's modal for any list of template-field rows: one row per
/// field, `button` below them, then the error and the key hints. The restock
/// overlay draws its rows with this too.
pub(in crate::tui::form) fn render_rows(
    frame: &mut Frame,
    area: Rect,
    sub_form: &SubFormState,
    fields: &[TemplateFieldConfig],
    title: &str,
    button: &str,
) {
    // Clamped, never skipped: the modal takes every key, so it is drawn at
    // any size. Below the floor it fills the terminal, the rows scroll to
    // keep the active one shown, and the key hints shrink to `Esc` and
    // `Enter`.
    let field_count = fields.len();
    let error_row: u16 = if sub_form.error_message.is_some() {
        1
    } else {
        0
    };
    let room_height = area
        .height
        .saturating_sub(4)
        .max(area.height.min(MIN_HEIGHT));
    let modal_height = (field_count as u16 + 5 + error_row).min(room_height);
    let modal_width = (area.width * 3 / 5)
        .max(30)
        .min(area.width.saturating_sub(4))
        .max(area.width.min(MIN_WIDTH));
    let x = area.x + (area.width.saturating_sub(modal_width)) / 2;
    let y = area.y + (area.height.saturating_sub(modal_height)) / 2;
    let modal_area = Rect::new(x, y, modal_width, modal_height);

    frame.render_widget(Clear, modal_area);

    let block = Block::default()
        .borders(Borders::ALL)
        .title(title)
        .border_style(Style::default().fg(Color::Cyan));
    frame.render_widget(block, modal_area);

    let inner = Rect::new(
        modal_area.x + 1,
        modal_area.y + 1,
        modal_area.width.saturating_sub(2),
        modal_area.height.saturating_sub(2),
    );

    let on_submit_button = sub_form.active_field == field_count;
    let button_y = inner.y + inner.height.saturating_sub(2 + error_row);
    let visible_rows = usize::from(button_y - inner.y);
    let first_row =
        (sub_form.active_field.min(field_count.saturating_sub(1)) + 1).saturating_sub(visible_rows);
    for (i, tfield) in fields.iter().enumerate().skip(first_row) {
        let row_y = inner.y + (i - first_row) as u16;
        if row_y >= button_y {
            break;
        }

        let is_active = i == sub_form.active_field;
        let value = sub_form
            .field_values
            .get(&tfield.name)
            .map(|s| s.as_str())
            .unwrap_or("");

        let label_width = 14u16;
        let label_area = Rect::new(inner.x, row_y, label_width.min(inner.width), 1);
        let label_style = if is_active {
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::DarkGray)
        };
        let indicator = if is_active { "\u{25B8} " } else { "  " };
        let label_text = format!("{indicator}{}", tfield.prompt);
        let label = Paragraph::new(Line::from(Span::styled(
            if label_text.chars().count() > label_width as usize {
                let truncated: String = label_text.chars().take(label_width as usize - 1).collect();
                format!("{truncated}\u{2026}")
            } else {
                let char_count = label_text.chars().count();
                let padding = label_width as usize - char_count;
                format!("{label_text}{}", " ".repeat(padding))
            },
            label_style,
        )));
        frame.render_widget(label, label_area);

        let value_x = inner.x + label_width;
        let value_width = inner.width.saturating_sub(label_width);
        let value_area = Rect::new(value_x, row_y, value_width, 1);

        let (display_val, value_style) = if tfield.field_type == TemplateFieldType::StaticSelect {
            let extensible = tfield.allow_create.unwrap_or(false);
            let inner_val = if value.is_empty() { "select" } else { value };
            let text = if is_active && !extensible {
                format!("\u{25C2} {inner_val} \u{25B8}")
            } else {
                inner_val.to_string()
            };
            let style = if is_active {
                Style::default().fg(Color::White)
            } else if value.is_empty() {
                Style::default().fg(Color::DarkGray)
            } else {
                Style::default().fg(Color::Gray)
            };
            (text, style)
        } else {
            let text = if value.is_empty() {
                "\u{2026}".to_string()
            } else {
                value.to_string()
            };
            let style = if is_active {
                Style::default().fg(Color::White)
            } else if value.is_empty() {
                Style::default().fg(Color::DarkGray)
            } else {
                Style::default().fg(Color::Gray)
            };
            (text, style)
        };
        let val_widget = Paragraph::new(Line::from(Span::styled(display_val, value_style)));
        frame.render_widget(val_widget, value_area);

        let extensible_static = tfield.field_type == TemplateFieldType::StaticSelect
            && tfield.allow_create.unwrap_or(false);
        if is_active && (tfield.field_type != TemplateFieldType::StaticSelect || extensible_static)
        {
            let cx = value_x + sub_form.cursor_position as u16;
            if cx < value_x + value_width {
                frame.set_cursor_position(Position::new(cx, row_y));
            }
        }
    }

    if button_y > inner.y {
        let button_area = Rect::new(inner.x, button_y, inner.width, 1);
        let button_style = if on_submit_button {
            Style::default()
                .fg(Color::Green)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::DarkGray)
        };
        let button = Paragraph::new(Line::from(Span::styled(
            format!("  {button}"),
            button_style,
        )));
        frame.render_widget(button, button_area);
    }

    if let Some(ref err) = sub_form.error_message {
        let error_y = inner.y + inner.height.saturating_sub(1 + error_row);
        if error_y > inner.y {
            let error_area = Rect::new(inner.x, error_y, inner.width, 1);
            let msg = format!(" ! {err}");
            let error_widget = Paragraph::new(Line::from(Span::styled(
                msg,
                Style::default().fg(Color::Red).add_modifier(Modifier::BOLD),
            )));
            frame.render_widget(error_widget, error_area);
        }
    }

    let active_tfield = fields.get(sub_form.active_field);
    let on_extensible_static = active_tfield.is_some_and(|tf| {
        tf.field_type == TemplateFieldType::StaticSelect && tf.allow_create.unwrap_or(false)
    });
    let hint_y = inner.y + inner.height.saturating_sub(1);
    if hint_y > inner.y {
        let hint_area = Rect::new(inner.x, hint_y, inner.width, 1);
        let mut spans = vec![
            Span::styled(" \u{2191}\u{2193}", Style::default().fg(Color::Yellow)),
            Span::raw(" navigate  "),
            Span::styled("\u{2190}\u{2192}", Style::default().fg(Color::Yellow)),
            Span::raw(if on_extensible_static {
                " cycle  "
            } else {
                " select  "
            }),
        ];
        if on_extensible_static {
            spans.push(Span::styled("type", Style::default().fg(Color::Yellow)));
            spans.push(Span::raw(" add new  "));
        }
        spans.push(Span::styled("Enter", Style::default().fg(Color::Yellow)));
        spans.push(Span::raw(" submit  "));
        spans.push(Span::styled("Esc", Style::default().fg(Color::Yellow)));
        spans.push(Span::raw(" cancel"));
        let mut line = Line::from(spans);
        // Only a terminal below the floor gets the short hints. Above it the
        // full line draws as it always has, cut at the box edge if it must.
        let below_floor = area.width < MIN_WIDTH || area.height < MIN_HEIGHT;
        if below_floor && line.width() > usize::from(inner.width) {
            line = Line::from(vec![
                Span::styled("Esc", Style::default().fg(Color::Yellow)),
                Span::raw(" cancel  "),
                Span::styled("Enter", Style::default().fg(Color::Yellow)),
                Span::raw(" submit"),
            ]);
        }
        let hint = Paragraph::new(line);
        frame.render_widget(hint, hint_area);
    }
}

// ── Key handler ───────────────────────────────────────────────────────────────

/// What a key did to a row list: edited it or moved through it, asked to
/// confirm (Enter on the button), or asked to cancel (Esc).
pub(in crate::tui::form) enum RowKey {
    Handled,
    Confirm,
    Cancel,
}

/// Handle key events when the sub-form overlay is open.
///
/// All keys are consumed by the sub-form. Tab/Shift+Tab navigate fields,
/// Enter submits or toggles dropdowns, Esc cancels.
pub(in crate::tui::form) fn handle_key(
    form_state: &mut FormState,
    config: &crate::config::Config,
    key: crossterm::event::KeyEvent,
) -> FormAction {
    let sub_form = match &mut form_state.sub_form {
        Some(sf) => sf,
        None => return FormAction::None,
    };

    let template = config
        .templates
        .as_ref()
        .and_then(|t| t.get(&sub_form.template_name));
    let template = match template {
        Some(t) => t,
        None => return FormAction::None,
    };

    match edit_rows(sub_form, &template.fields, key) {
        RowKey::Handled => FormAction::None,
        RowKey::Cancel => {
            form_state.sub_form = None;
            FormAction::None
        }
        RowKey::Confirm => {
            // Refuse before any note exists: no action means no write and
            // no post_create_command. Typed values stay as they are.
            let invalid =
                crate::autocreate::invalid_template_fields(template, &sub_form.field_values);
            if !invalid.is_empty() {
                let prompts: Vec<&str> = invalid.iter().map(|(tf, _)| tf.prompt.as_str()).collect();
                // `date` is the only format, so the first field's hint
                // covers every prompt listed.
                sub_form.error_message = Some(format!(
                    "{}: {}",
                    prompts.join(", "),
                    crate::autocreate::format_hint(invalid[0].1)
                ));
                return FormAction::None;
            }
            let unusable = crate::autocreate::invalid_path_fields(template, &sub_form.field_values);
            if !unusable.is_empty() {
                let prompts: Vec<&str> = unusable.iter().map(|tf| tf.prompt.as_str()).collect();
                sub_form.error_message = Some(format!(
                    "{}: {}",
                    prompts.join(", "),
                    crate::autocreate::PATH_HINT
                ));
                return FormAction::None;
            }
            sub_form.error_message = None;
            FormAction::CreateFromTemplate {
                field_name: sub_form.parent_field_name.clone(),
                template_name: sub_form.template_name.clone(),
                note_name: sub_form.note_name.clone(),
                field_values: sub_form.field_values.clone(),
            }
        }
    }
}

/// Apply one key to a list of template-field rows, as the sub-form edits
/// them: Up/Down/Tab/Shift+Tab and Enter move between rows and the button, a
/// `number` row takes digits, `.` and `-`, a `static_select` row cycles with
/// Left/Right and takes typed text only with `allow_create`, and any other
/// row is a text input. The restock overlay edits its rows with this too.
pub(in crate::tui::form) fn edit_rows(
    sub_form: &mut SubFormState,
    fields: &[TemplateFieldConfig],
    key: crossterm::event::KeyEvent,
) -> RowKey {
    use crossterm::event::KeyCode;

    let field_count = fields.len();
    let navigable_count = field_count + 1;
    let on_submit_button = sub_form.active_field == field_count;
    let active_tfield = fields.get(sub_form.active_field);
    let is_static_select = active_tfield
        .map(|f| f.field_type == TemplateFieldType::StaticSelect)
        .unwrap_or(false);
    let is_static_select_extensible =
        is_static_select && active_tfield.and_then(|f| f.allow_create).unwrap_or(false);

    let sync_cursor = |sf: &mut SubFormState| {
        if let Some(tf) = fields.get(sf.active_field) {
            sf.cursor_position = sf
                .field_values
                .get(&tf.name)
                .map(|v| v.chars().count())
                .unwrap_or(0);
        } else {
            sf.cursor_position = 0;
        }
    };

    match key.code {
        KeyCode::Esc => RowKey::Cancel,

        KeyCode::Down | KeyCode::Tab => {
            sub_form.active_field = (sub_form.active_field + 1) % navigable_count;
            sync_cursor(sub_form);
            RowKey::Handled
        }

        KeyCode::Up | KeyCode::BackTab => {
            sub_form.active_field = if sub_form.active_field == 0 {
                navigable_count - 1
            } else {
                sub_form.active_field - 1
            };
            sync_cursor(sub_form);
            RowKey::Handled
        }

        KeyCode::Enter => {
            if on_submit_button {
                return RowKey::Confirm;
            }
            sub_form.active_field = (sub_form.active_field + 1) % navigable_count;
            sync_cursor(sub_form);
            RowKey::Handled
        }

        KeyCode::Left => {
            if is_static_select {
                if let Some(tf) = active_tfield
                    && let Some(opts) = sub_form.field_options.get(&tf.name)
                    && !opts.is_empty()
                {
                    let current = sub_form
                        .field_values
                        .get(&tf.name)
                        .cloned()
                        .unwrap_or_default();
                    let idx = opts.iter().position(|o| o == &current).unwrap_or(0);
                    let new_idx = if idx == 0 { opts.len() - 1 } else { idx - 1 };
                    sub_form
                        .field_values
                        .insert(tf.name.clone(), opts[new_idx].clone());
                }
            } else if sub_form.cursor_position > 0 {
                sub_form.cursor_position -= 1;
            }
            RowKey::Handled
        }

        KeyCode::Right => {
            if is_static_select {
                if let Some(tf) = active_tfield
                    && let Some(opts) = sub_form.field_options.get(&tf.name)
                    && !opts.is_empty()
                {
                    let current = sub_form
                        .field_values
                        .get(&tf.name)
                        .cloned()
                        .unwrap_or_default();
                    let idx = opts.iter().position(|o| o == &current).unwrap_or(0);
                    let new_idx = (idx + 1) % opts.len();
                    sub_form
                        .field_values
                        .insert(tf.name.clone(), opts[new_idx].clone());
                }
            } else if let Some(tf) = active_tfield {
                let char_count = sub_form
                    .field_values
                    .get(&tf.name)
                    .map(|v| v.chars().count())
                    .unwrap_or(0);
                if sub_form.cursor_position < char_count {
                    sub_form.cursor_position += 1;
                }
            }
            RowKey::Handled
        }

        KeyCode::Char(c) => {
            if on_submit_button || (is_static_select && !is_static_select_extensible) {
                return RowKey::Handled;
            }
            if let Some(tf) = active_tfield {
                if tf.field_type == TemplateFieldType::Number
                    && !c.is_ascii_digit()
                    && c != '.'
                    && c != '-'
                {
                    return RowKey::Handled;
                }
                if is_static_select_extensible {
                    let is_existing_option = sub_form
                        .field_options
                        .get(&tf.name)
                        .map(|opts| {
                            let current = sub_form
                                .field_values
                                .get(&tf.name)
                                .cloned()
                                .unwrap_or_default();
                            !current.is_empty() && opts.iter().any(|o| o == &current)
                        })
                        .unwrap_or(false);
                    if is_existing_option {
                        sub_form.field_values.insert(tf.name.clone(), String::new());
                        sub_form.cursor_position = 0;
                    }
                }
                let value = sub_form.field_values.entry(tf.name.clone()).or_default();
                let byte_pos = value
                    .char_indices()
                    .nth(sub_form.cursor_position)
                    .map(|(i, _)| i)
                    .unwrap_or(value.len());
                value.insert(byte_pos, c);
                sub_form.cursor_position += 1;
            }
            RowKey::Handled
        }

        KeyCode::Backspace => {
            if on_submit_button || (is_static_select && !is_static_select_extensible) {
                return RowKey::Handled;
            }
            if let Some(tf) = active_tfield {
                let value = sub_form.field_values.entry(tf.name.clone()).or_default();
                if sub_form.cursor_position > 0 {
                    let byte_pos = value
                        .char_indices()
                        .nth(sub_form.cursor_position - 1)
                        .map(|(i, _)| i)
                        .unwrap_or(0);
                    value.remove(byte_pos);
                    sub_form.cursor_position -= 1;
                }
            }
            RowKey::Handled
        }

        _ => RowKey::Handled,
    }
}
