//! Keys on the picker and the shelf screen.
//!
//! The date prompt and the restock overlay take every key while open, through
//! the same handler the form uses ([`edit_prompt`]), so they accept and
//! refuse what the dropdown's prompts do.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::{Origin, ScreenAction, ShelfState};
use crate::app::{App, Screen};
use crate::config::Config;
use crate::shelf::Location;
use crate::tui::form::shelf::{
    DatePrompt, PromptKey, ShelfAction, ShelfPrompt, edit_prompt, terminal_fits,
};

/// What a key on the shelf screen asks of the event loop.
#[derive(Debug, PartialEq, Eq)]
pub enum ShelfKey {
    None,
    /// Leave Pour: `q` where `pour shelf` started.
    Quit,
    /// Back on the dashboard, already switched to.
    Dashboard,
    /// Read or write the vault.
    Run(ScreenAction),
}

/// A key on the picker or the open shelf.
///
/// - **Picker.** `Up`/`Down` move, `Enter` opens the highlighted shelf, and
///   `q`/`Esc` leave.
/// - **Shelf.** `Up`/`Down` move through the on-shelf list, then the
///   archived one. `a` on an on-shelf note that was read opens the date
///   prompt, holding the screen's today. `r` on any note asks the loop to
///   find it and open the restock overlay. `q`/`Esc` go back to the picker
///   when there is one, or leave.
///
/// Leaving returns to the dashboard when the screen started there, and quits
/// when it started from `pour shelf`. A key with `Ctrl` does nothing.
pub fn handle_key(app: &mut App, key: KeyEvent) -> ShelfKey {
    let Some(state) = app.shelf.as_mut() else {
        return ShelfKey::None;
    };
    if let Some(open) = state.open.as_mut()
        && let Some(prompt) = open.prompt.as_mut()
    {
        return match edit_prompt(prompt, key) {
            PromptKey::Handled => ShelfKey::None,
            PromptKey::Close => {
                open.prompt = None;
                ShelfKey::None
            }
            PromptKey::Confirm(action) => {
                screen_action(action).map_or(ShelfKey::None, ShelfKey::Run)
            }
        };
    }
    if key.modifiers.contains(KeyModifiers::CONTROL) {
        return ShelfKey::None;
    }
    match (state.open.is_some(), key.code) {
        (_, KeyCode::Char('q') | KeyCode::Esc) => back(app),
        (false, code) => picker_key(state, code),
        (true, code) => shelf_key(state, &app.config, code),
    }
}

fn picker_key(state: &mut ShelfState, code: KeyCode) -> ShelfKey {
    match code {
        KeyCode::Up => state.picked = state.picked.saturating_sub(1),
        KeyCode::Down if state.picked + 1 < state.shelves.len() => state.picked += 1,
        KeyCode::Enter if state.picked < state.shelves.len() => {
            return ShelfKey::Run(ScreenAction::Open(state.picked));
        }
        _ => {}
    }
    ShelfKey::None
}

fn shelf_key(state: &mut ShelfState, config: &Config, code: KeyCode) -> ShelfKey {
    let Some(open) = state.open.as_mut() else {
        return ShelfKey::None;
    };
    let Ok(lists) = &open.view else {
        return ShelfKey::None;
    };
    let highlighted = lists.get(open.selected);
    match code {
        KeyCode::Up => open.selected = open.selected.saturating_sub(1),
        KeyCode::Down if open.selected + 1 < lists.len() => open.selected += 1,
        KeyCode::Char('a' | 'A') => {
            let archive = config
                .templates
                .as_ref()
                .and_then(|t| t.get(&open.shelf.template))
                .and_then(|t| t.archive.as_ref());
            if let Some((note, Location::Shelf)) = highlighted
                && note.content().is_some()
                && let Some(archive) = archive
            {
                let prompt = DatePrompt::new("", &note.name, archive, open.today);
                open.prompt = Some(ShelfPrompt::ArchiveDate(prompt));
            }
        }
        KeyCode::Char('r' | 'R') => {
            if let Some((note, _)) = highlighted {
                return ShelfKey::Run(ScreenAction::OpenRestock {
                    name: note.name.clone(),
                    fits: terminal_fits(),
                });
            }
        }
        _ => {}
    }
    ShelfKey::None
}

/// `q` or `Esc`: from a shelf to the picker, when there is one. Otherwise out
/// to where the screen started.
fn back(app: &mut App) -> ShelfKey {
    let Some(state) = app.shelf.as_mut() else {
        return ShelfKey::None;
    };
    if state.open.is_some() && state.shelves.len() > 1 {
        state.open = None;
        return ShelfKey::None;
    }
    match state.origin {
        Origin::Cli => ShelfKey::Quit,
        Origin::Dashboard => {
            app.shelf = None;
            app.screen = Screen::Dashboard;
            ShelfKey::Dashboard
        }
    }
}

/// A confirmed prompt as the screen runs it. The prompts carry the form's
/// field name, which the screen leaves empty and doesn't need.
fn screen_action(action: ShelfAction) -> Option<ScreenAction> {
    match action {
        ShelfAction::Archive { name, removed, .. } => Some(ScreenAction::Archive { name, removed }),
        ShelfAction::Restock {
            name,
            added,
            values,
            ..
        } => Some(ScreenAction::Restock {
            name,
            added,
            values,
        }),
        // The date prompt and the overlay send neither.
        ShelfAction::OpenRestock { .. } | ShelfAction::ListArchived { .. } => None,
    }
}
