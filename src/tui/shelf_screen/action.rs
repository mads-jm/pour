//! The event loop's side of the shelf screen: opening a shelf, and running
//! archive, restock and the fixes through [`crate::shelf`] over
//! `app.transport`.
//!
//! Outcomes follow the dropdown's (`tui::shelf`): a refused date or value
//! keeps the prompt open with the reason, any other refusal closes it and
//! goes on the status line, and success shows no message. The `state.json`
//! cache entry for each spelling of the shelf's folder follows as the
//! dropdown's does.

use chrono::NaiveDate;

use super::load::{self, Lists};
use super::{OpenShelf, Origin, ScreenAction, Shelf, ShelfState, module_shelves};
use crate::app::{App, Screen};
use crate::config::TemplateConfig;
use crate::data::cache::Cache;
use crate::shelf::{ArchiveError, FixError, Location, Refusal, Refused, RestockError};
use crate::tui::form::shelf::{RestockOverlay, ShelfPrompt, too_small};
use crate::tui::shelf::{recache, uncache};

/// Start the shelf screen on `shelves`: the picker, or with one shelf, that
/// shelf, read before this returns.
pub async fn enter(app: &mut App, shelves: Vec<Shelf>, origin: Origin, today: NaiveDate) {
    let one = shelves.len() == 1;
    app.shelf = Some(ShelfState {
        origin,
        shelves,
        picked: 0,
        open: None,
    });
    app.screen = Screen::Shelf;
    if one {
        open(app, 0, today).await;
    }
}

/// Run a [`ScreenAction`]. `today` is the date the operations check against
/// and the screen counts ages to.
pub async fn handle_action(
    app: &mut App,
    cache: &mut Cache,
    action: ScreenAction,
    today: NaiveDate,
) {
    match action {
        ScreenAction::Enter => {
            let Some(module) = app.module_keys.get(app.selected_module) else {
                return;
            };
            let mine = module_shelves(&app.config, module);
            if !mine.is_empty() {
                enter(app, mine, Origin::Dashboard, today).await;
            }
        }
        ScreenAction::Open(index) => open(app, index, today).await,
        ScreenAction::Archive { name, removed } => {
            archive(app, cache, &name, &removed, today).await
        }
        ScreenAction::OpenRestock { fits: false, .. } => app.set_status_warning(too_small()),
        ScreenAction::OpenRestock { name, fits: true } => open_restock(app, &name, today).await,
        ScreenAction::Restock {
            name,
            added,
            values,
        } => {
            let Some((shelf, template)) = target(app) else {
                return;
            };
            let from_archive = location_of(app, &name) == Some(Location::Archive);
            let result = crate::shelf::restock(
                &app.transport,
                &template,
                &shelf.source,
                &name,
                &added,
                &values,
                today,
            )
            .await;
            match result {
                Ok(()) => {
                    close(app);
                    if from_archive {
                        cache_all(app, cache, &shelf, &name, recache);
                    }
                    crate::tui::loop_::persist_new_template_options(app, &shelf.template, &values);
                    settle(app, &shelf, &template, &name, Location::Shelf, today).await;
                }
                Err(RestockError::Refused(Refused {
                    reason: reason @ (Refusal::Date(_) | Refusal::InvalidValue { .. }),
                    ..
                })) => {
                    if let Some(ShelfPrompt::Restock(overlay)) = prompt(app) {
                        overlay.form.error_message = Some(reason.to_string());
                    }
                }
                Err(e @ RestockError::Refused(_)) => {
                    close(app);
                    app.set_status_warning(e.to_string());
                }
                Err(e @ (RestockError::NoRow { .. } | RestockError::MaybeWritten { .. })) => {
                    close(app);
                    if from_archive {
                        cache_all(app, cache, &shelf, &name, recache);
                    }
                    settle(app, &shelf, &template, &name, Location::Shelf, today).await;
                    app.set_status_warning(e.to_string());
                }
            }
        }
        ScreenAction::CloseRow { name, removed } => {
            let fix = Fixing::CloseRow { removed: &removed };
            run_fix(app, cache, &name, fix, today).await
        }
        ScreenAction::SetStatus { name, location } => {
            run_fix(app, cache, &name, Fixing::SetStatus(location), today).await
        }
        ScreenAction::FinishMove { name } => {
            run_fix(app, cache, &name, Fixing::FinishMove, today).await
        }
    }
}

/// A fix to run, with what it needs beyond the note's name.
enum Fixing<'a> {
    CloseRow { removed: &'a str },
    SetStatus(Location),
    FinishMove,
}

/// Run a fix on `name`. Outcomes follow archive's: success shows nothing, a
/// refused date keeps the prompt open with the reason, and any other refusal
/// closes it and goes on the status line, the note left as it was shown. A
/// rewrite Obsidian didn't confirm reads the note again and says it may have
/// been written. Finishing the move drops the name from the cache as an
/// archive does.
async fn run_fix(app: &mut App, cache: &mut Cache, name: &str, fix: Fixing<'_>, today: NaiveDate) {
    let Some((shelf, template)) = target(app) else {
        return;
    };
    let (transport, dir) = (&app.transport, shelf.source.as_str());
    let (result, location) = match fix {
        Fixing::CloseRow { removed } => (
            crate::shelf::close_row(transport, &template, dir, name, removed, today).await,
            Location::Archive,
        ),
        Fixing::SetStatus(location) => (
            crate::shelf::set_status(transport, &template, dir, name, location).await,
            location,
        ),
        Fixing::FinishMove => (
            crate::shelf::finish_move(transport, &template, dir, name).await,
            Location::Archive,
        ),
    };
    let moved = matches!(fix, Fixing::FinishMove);
    match result {
        Ok(()) => {
            close(app);
            if moved {
                cache_all(app, cache, &shelf, name, uncache);
            }
            settle(app, &shelf, &template, name, location, today).await;
        }
        Err(FixError::Refused(Refused {
            reason: Refusal::Date(why),
            ..
        })) => {
            if let Some(ShelfPrompt::ArchiveDate(prompt)) = prompt(app) {
                prompt.error = Some(why.to_string());
            }
        }
        Err(e @ FixError::MaybeWritten { .. }) => {
            close(app);
            settle(app, &shelf, &template, name, location, today).await;
            app.set_status_warning(e.to_string());
        }
        Err(e) => {
            close(app);
            app.set_status_warning(e.to_string());
        }
    }
}

/// Read the shelf at `index` in the picker's list and show it.
async fn open(app: &mut App, index: usize, today: NaiveDate) {
    let Some(shelf) = app
        .shelf
        .as_ref()
        .and_then(|s| s.shelves.get(index))
        .cloned()
    else {
        return;
    };
    let Some(archive) = template(app, &shelf).and_then(|t| t.archive.as_ref()) else {
        return;
    };
    let view = load::load(&app.transport, archive, &shelf).await;
    if let Some(state) = app.shelf.as_mut() {
        state.picked = index;
        state.open = Some(OpenShelf {
            shelf,
            today,
            view,
            selected: 0,
            filter: Default::default(),
            prompt: None,
        });
    }
}

async fn archive(app: &mut App, cache: &mut Cache, name: &str, removed: &str, today: NaiveDate) {
    let Some((shelf, template)) = target(app) else {
        return;
    };
    let result = crate::shelf::archive(
        &app.transport,
        &template,
        &shelf.source,
        name,
        removed,
        today,
    )
    .await;
    match result {
        Ok(()) => {
            close(app);
            cache_all(app, cache, &shelf, name, uncache);
            settle(app, &shelf, &template, name, Location::Archive, today).await;
        }
        Err(ArchiveError::Refused(Refused {
            reason: Refusal::Date(why),
            ..
        })) => {
            if let Some(ShelfPrompt::ArchiveDate(prompt)) = prompt(app) {
                prompt.error = Some(why.to_string());
            }
        }
        Err(e @ (ArchiveError::MaybeWritten { .. } | ArchiveError::NotMoved { .. })) => {
            close(app);
            settle(app, &shelf, &template, name, Location::Shelf, today).await;
            app.set_status_warning(e.to_string());
        }
        Err(e) => {
            close(app);
            app.set_status_warning(e.to_string());
        }
    }
}

/// `r`: read the note with [`crate::shelf::find`] and open the restock
/// overlay with today and its restock defaults, as the D7 prompt's `r` does.
/// A refusal opens nothing and goes on the status line.
async fn open_restock(app: &mut App, name: &str, today: NaiveDate) {
    let Some((shelf, template)) = target(app) else {
        return;
    };
    let Some(archive) = template.archive.as_ref() else {
        return;
    };
    match crate::shelf::find(&app.transport, &template, &shelf.source, name).await {
        Ok(note) => {
            let overlay = RestockOverlay::new(
                "",
                name,
                &shelf.template,
                &template,
                archive,
                &today.format("%Y-%m-%d").to_string(),
                &note.restock_defaults(),
            );
            if let Some(open) = open_shelf(app) {
                open.prompt = Some(ShelfPrompt::Restock(overlay));
            }
        }
        Err(refused) => app.set_status_warning(refused.to_string()),
    }
}

/// After an operation left `name` at `location`: read it there, and show it
/// in that list, in its place in the list's order, highlighted. It leaves
/// the other list, so a listing that lags a move never shows it twice.
async fn settle(
    app: &mut App,
    shelf: &Shelf,
    template: &TemplateConfig,
    name: &str,
    location: Location,
    today: NaiveDate,
) {
    let Some(archive) = template.archive.as_ref() else {
        return;
    };
    let note = load::reread(&app.transport, archive, shelf, name, location).await;
    if let Some(open) = open_shelf(app) {
        open.today = today;
        if let Ok(lists) = open.view.as_mut() {
            open.selected = lists.place(note, location);
        }
    }
}

/// The open shelf and its template, cloned so an operation can borrow the
/// transport.
fn target(app: &App) -> Option<(Shelf, TemplateConfig)> {
    let shelf = app.shelf.as_ref()?.open.as_ref()?.shelf.clone();
    let template = template(app, &shelf)?.clone();
    template.archive.as_ref()?;
    Some((shelf, template))
}

fn template<'a>(app: &'a App, shelf: &Shelf) -> Option<&'a TemplateConfig> {
    app.config.templates.as_ref()?.get(&shelf.template)
}

/// Which list shows `name` now.
fn location_of(app: &App, name: &str) -> Option<Location> {
    let lists: &Lists = app.shelf.as_ref()?.open.as_ref()?.view.as_ref().ok()?;
    if lists.archived.iter().any(|n| n.name == name) {
        Some(Location::Archive)
    } else if lists.on_shelf.iter().any(|n| n.name == name) {
        Some(Location::Shelf)
    } else {
        None
    }
}

/// Apply a cache change to the entry for each spelling of the shelf's folder.
fn cache_all(
    app: &mut App,
    cache: &mut Cache,
    shelf: &Shelf,
    name: &str,
    change: fn(&mut App, &mut Cache, &str, &str),
) {
    for source in &shelf.spellings {
        change(app, cache, source, name);
    }
}

fn open_shelf(app: &mut App) -> Option<&mut OpenShelf> {
    app.shelf.as_mut()?.open.as_mut()
}

fn prompt(app: &mut App) -> Option<&mut ShelfPrompt> {
    open_shelf(app)?.prompt.as_mut()
}

fn close(app: &mut App) {
    if let Some(open) = open_shelf(app) {
        open.prompt = None;
    }
}
