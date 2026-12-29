//! Keys on the picker and the shelf screen.
//!
//! The date prompt and the restock overlay take every key while open, through
//! the same handler the form uses ([`edit_prompt`]), so they accept and
//! refuse what the dropdown's prompts do.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::flags::{self, Fix};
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
///   archived one, over the rows the filter shows. `a` on an on-shelf note
///   that was read opens the date prompt, holding the screen's today. `r` on
///   any note asks the loop to find it and open the restock overlay. `f`
///   runs the highlighted note's fix ([`flags::fix`]): closing a row opens
///   the date prompt, and the other fixes go straight to the loop. `/` opens
///   the filter line, which takes every key while open ([`super::filter`]).
///   `Esc` with a filter kept clears it. Otherwise `q`/`Esc` go back to the
///   picker when there is one, or leave.
///
/// Leaving returns to the dashboard when the screen started there, and quits
/// when it started from `pour shelf`. A key with `Ctrl` does nothing outside
/// the filter line.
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
                // The prompt holds every key, so the highlight hasn't moved
                // since `a` or `f` opened it: an archived note means `f`.
                let location = open
                    .view
                    .as_ref()
                    .ok()
                    .and_then(|lists| lists.get(open.selected))
                    .map(|(_, location)| location);
                screen_action(action, location).map_or(ShelfKey::None, ShelfKey::Run)
            }
        };
    }
    if let Some(open) = state.open.as_mut()
        && open.filter.typing
    {
        open.filter_key(key);
        return ShelfKey::None;
    }
    if key.modifiers.contains(KeyModifiers::CONTROL) {
        return ShelfKey::None;
    }
    if let Some(open) = state.open.as_mut()
        && key.code == KeyCode::Esc
        && !open.filter.text.is_empty()
    {
        open.clear_filter();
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
    let highlighted = open.highlight().and_then(|i| lists.get(i));
    let archive = config
        .templates
        .as_ref()
        .and_then(|t| t.get(&open.shelf.template))
        .and_then(|t| t.archive.as_ref());
    match code {
        KeyCode::Up => open.step(false),
        KeyCode::Down => open.step(true),
        KeyCode::Char('/') => open.start_filter(),
        KeyCode::Char('a' | 'A') => {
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
        KeyCode::Char('f' | 'F') => {
            let Some(((note, location), archive)) = highlighted.zip(archive) else {
                return ShelfKey::None;
            };
            let flags = flags::flags_at(lists, open.selected, archive);
            let name = note.name.clone();
            match flags::fix(note, location, &flags, archive) {
                Some(Fix::CloseRow) => {
                    let mut prompt = DatePrompt::new("", &name, archive, open.today);
                    prompt.title = format!("Close the last row of '{name}'");
                    prompt.confirm = "close";
                    open.prompt = Some(ShelfPrompt::ArchiveDate(prompt));
                }
                Some(Fix::SetStatus(_)) => {
                    return ShelfKey::Run(ScreenAction::SetStatus { name, location });
                }
                Some(Fix::FinishMove) => {
                    return ShelfKey::Run(ScreenAction::FinishMove { name });
                }
                None => {}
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

/// A confirmed prompt as the screen runs it, for a note listed at
/// `location`. The date prompt archives an on-shelf note and closes the row
/// of an archived one. The prompts carry the form's field name, which the
/// screen leaves empty and doesn't need.
fn screen_action(action: ShelfAction, location: Option<Location>) -> Option<ScreenAction> {
    match action {
        ShelfAction::Archive { name, removed, .. } => match location? {
            Location::Shelf => Some(ScreenAction::Archive { name, removed }),
            Location::Archive => Some(ScreenAction::CloseRow { name, removed }),
        },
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
