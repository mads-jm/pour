//! Keys for `Ctrl+D` and the three shelf prompts.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::{
    ArchivedPrompt, DatePrompt, ShelfAction, ShelfPrompt, archive_enabled, archived, listed,
};
use crate::app::{App, FormState};
use crate::data::OptionsTier;
use crate::tui::form::FormAction;
use crate::tui::form::overlays::sub_form::{self, MIN_HEIGHT, MIN_WIDTH, RowKey};

/// The status line when `Ctrl+D` is pressed on options the vault didn't
/// list (spec §10).
pub const VAULT_UNAVAILABLE: &str =
    "vault unavailable: this list didn't come from the vault, so nothing can be archived";

/// Whether `key` is `Ctrl+D`.
pub(in crate::tui::form) fn is_ctrl_d(key: &KeyEvent) -> bool {
    key.modifiers.contains(KeyModifiers::CONTROL)
        && matches!(key.code, KeyCode::Char('d') | KeyCode::Char('D'))
}

/// `Ctrl+D` in the form, outside every overlay. On the active field, if it is
/// an archive-enabled select with its dropdown open, it opens the date prompt
/// for the highlighted option: the field's value, when the dropdown shows it.
/// Anywhere else, or with nothing highlighted, it does nothing, and it never
/// types into a field or a search buffer.
///
/// When the options came from the cache or from nothing, it opens nothing and
/// says the vault is unavailable instead.
pub(in crate::tui::form) fn handle_ctrl_d(
    app: &mut App,
    module_key: &str,
    field_name: Option<&str>,
) -> FormAction {
    let Some(field) = app.config.modules.get(module_key).and_then(|m| {
        m.fields
            .iter()
            .find(|f| Some(f.name.as_str()) == field_name)
    }) else {
        return FormAction::None;
    };
    let Some(form_state) = app.form_state.as_ref() else {
        return FormAction::None;
    };
    if !form_state.dropdown_open || !archive_enabled(&app.config, field) {
        return FormAction::None;
    }
    if form_state.options_tiers.get(&field.name) != Some(&OptionsTier::Transport) {
        app.set_status_warning(VAULT_UNAVAILABLE);
        return FormAction::None;
    }
    let Some(name) = form_state
        .field_values
        .get(&field.name)
        .filter(|value| listed(form_state, field).contains(value))
        .cloned()
    else {
        return FormAction::None;
    };

    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    let field_name = field.name.clone();
    let label = app
        .config
        .field_archive(field)
        .and_then(|archive| archive.header_row().pop())
        .unwrap_or_default();
    if let Some(form_state) = app.form_state.as_mut() {
        form_state.shelf_prompt = Some(ShelfPrompt::ArchiveDate(DatePrompt {
            field_name,
            name,
            label,
            cursor: today.chars().count(),
            buffer: today,
            error: None,
        }));
    }
    FormAction::None
}

/// A key while a shelf prompt is open. The prompt takes every key.
pub(in crate::tui::form) fn handle_prompt_key(
    form_state: &mut FormState,
    key: KeyEvent,
) -> FormAction {
    match form_state.shelf_prompt.as_mut() {
        Some(ShelfPrompt::ArchiveDate(prompt)) => match date_key(prompt, key) {
            Some(Close) => close(form_state),
            None if key.code == KeyCode::Enter => FormAction::Shelf(ShelfAction::Archive {
                field_name: prompt.field_name.clone(),
                name: prompt.name.clone(),
                removed: prompt.buffer.clone(),
            }),
            None => FormAction::None,
        },
        Some(ShelfPrompt::Archived(prompt)) => {
            let parts = prompt_parts(prompt);
            archived_key(form_state, parts, key)
        }
        // A `Ctrl` letter types nothing into a row, as in the date prompt.
        // `Ctrl` with `Alt` is let through: Windows reports AltGr characters
        // such as `@`, `€` and `{` that way.
        Some(ShelfPrompt::Restock(_))
            if key.modifiers.contains(KeyModifiers::CONTROL)
                && !key.modifiers.contains(KeyModifiers::ALT)
                && matches!(key.code, KeyCode::Char(_)) =>
        {
            FormAction::None
        }
        Some(ShelfPrompt::Restock(overlay)) => {
            match sub_form::edit_rows(&mut overlay.form, &overlay.rows, key) {
                RowKey::Handled => FormAction::None,
                RowKey::Cancel => close(form_state),
                RowKey::Confirm => {
                    let (added, values) = overlay.values();
                    FormAction::Shelf(ShelfAction::Restock {
                        field_name: overlay.field_name.clone(),
                        name: overlay.name.clone(),
                        added,
                        values,
                    })
                }
            }
        }
        None => FormAction::None,
    }
}

/// The date prompt closes.
struct Close;

/// Edit the date prompt's buffer, as the callout-title prompt edits its own.
/// `Some(Close)` on `Esc`. `Enter` is left to the caller.
fn date_key(prompt: &mut DatePrompt, key: KeyEvent) -> Option<Close> {
    let byte_at = |buffer: &str, char_index: usize| {
        buffer
            .char_indices()
            .nth(char_index)
            .map_or(buffer.len(), |(i, _)| i)
    };
    match key.code {
        KeyCode::Esc => return Some(Close),
        KeyCode::Backspace if prompt.cursor > 0 => {
            let at = byte_at(&prompt.buffer, prompt.cursor - 1);
            prompt.buffer.remove(at);
            prompt.cursor -= 1;
        }
        KeyCode::Left if prompt.cursor > 0 => prompt.cursor -= 1,
        KeyCode::Right if prompt.cursor < prompt.buffer.chars().count() => prompt.cursor += 1,
        KeyCode::Home => prompt.cursor = 0,
        KeyCode::End => prompt.cursor = prompt.buffer.chars().count(),
        KeyCode::Char(c)
            if !key.modifiers.contains(KeyModifiers::CONTROL)
                && prompt.buffer.chars().count() < 40 =>
        {
            let at = byte_at(&prompt.buffer, prompt.cursor);
            prompt.buffer.insert(at, c);
            prompt.cursor += 1;
        }
        _ => {}
    }
    None
}

/// What the D7 prompt's keys need from it, so `form_state` is free to change.
struct ArchivedParts {
    field_name: String,
    name: String,
    fits: bool,
}

fn prompt_parts(prompt: &ArchivedPrompt) -> ArchivedParts {
    ArchivedParts {
        field_name: prompt.field_name.clone(),
        name: prompt.name.clone(),
        fits: prompt.fits,
    }
}

/// `r` asks the loop to open the restock overlay, unless the terminal is too
/// small for it. `o` links the archived name as a use once: the field takes
/// it, the search text clears, the dropdown closes, and the vault is left
/// alone. `Esc` closes the prompt. Every other key does nothing.
fn archived_key(form_state: &mut FormState, prompt: ArchivedParts, key: KeyEvent) -> FormAction {
    if key.modifiers.contains(KeyModifiers::CONTROL) {
        return FormAction::None;
    }
    match key.code {
        KeyCode::Esc => close(form_state),
        KeyCode::Char('r') | KeyCode::Char('R') => {
            if !prompt.fits || !sub_form::terminal_fits() {
                if let Some(ShelfPrompt::Archived(p)) = form_state.shelf_prompt.as_mut() {
                    p.error = Some(too_small());
                }
                return FormAction::None;
            }
            FormAction::Shelf(ShelfAction::OpenRestock {
                field_name: prompt.field_name,
                name: prompt.name,
            })
        }
        KeyCode::Char('o') | KeyCode::Char('O') => {
            archived::picked(form_state, &prompt.field_name);
            form_state
                .field_values
                .insert(prompt.field_name.clone(), prompt.name);
            form_state.search_buffers.remove(&prompt.field_name);
            form_state.dropdown_open = false;
            close(form_state)
        }
        _ => FormAction::None,
    }
}

/// What the D7 prompt says when the restock overlay wouldn't fit.
pub fn too_small() -> String {
    format!(
        "the terminal is too small for the restock form, which needs {MIN_WIDTH} columns by {MIN_HEIGHT} rows"
    )
}

fn close(form_state: &mut FormState) -> FormAction {
    form_state.shelf_prompt = None;
    FormAction::None
}
