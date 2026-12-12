//! The event loop's side of the shelf prompts: each [`ShelfAction`] runs one
//! [`crate::shelf`] call, or for `Ctrl+E` one [`crate::data::list_archived`],
//! over `app.transport`, the transport that listed the dropdown, then updates
//! the form, the field's options and the `state.json` cache from the result.
//! The form repeats none of the operation's checks.

use chrono::NaiveDate;

use crate::app::App;
use crate::autocreate::is_existing_option;
use crate::config::{FieldConfig, TemplateConfig};
use crate::data::cache::Cache;
use crate::data::{ArchivedOption, sort_archived};
use crate::shelf::{ArchiveError, Refusal, Refused, RestockError};
use crate::tui::form::shelf::archived::{self, Shown};
use crate::tui::form::shelf::{RestockOverlay, ShelfAction, ShelfPrompt, listed};

/// Run a confirmed shelf prompt.
///
/// - **Archive.** Success drops the option from the dropdown and the cache,
///   and highlights the option below it, or above it if it was last. A date
///   refusal keeps the prompt open with the reason. Any other refusal, and
///   each partial outcome, closes the prompt, leaves the list alone and puts
///   the operation's message on the status line.
/// - **Open restock.** [`crate::shelf::find`] reads the note, and the restock
///   overlay opens with today and its restock defaults. A refusal opens
///   nothing and goes on the status line.
/// - **Restock.** Success puts the name in the field, the options and the
///   cache, and closes the dropdown. A value typed into an `allow_create`
///   `static_select` row joins that template field's `options`, in memory
///   and in `config.toml`, as the sub-form's create does. A date or value refusal keeps the overlay
///   open with the reason. `NoRow` and `MaybeWritten` leave the note on the
///   shelf, so they do the same as success and add the message. Any other
///   refusal closes the overlay and leaves the field alone.
///
/// - **List archived.** The field's archive folder is listed and its notes'
///   dates read. The list is kept for the rest of the form and shown under
///   the open dropdown. A failure shows nothing and goes on the status line.
///
/// With archived options listed, an archive adds the option to them, dated
/// with the removal date just confirmed, and a restock that leaves the note
/// on the shelf takes it out. Neither touches the `state.json` cache beyond
/// the on-shelf entry. Success shows no status message.
pub async fn handle_shelf_action(app: &mut App, cache: &mut Cache, action: ShelfAction) {
    let today = chrono::Local::now().date_naive();
    match action {
        ShelfAction::Archive {
            field_name,
            name,
            removed,
        } => archive(app, cache, &field_name, &name, &removed, today).await,
        ShelfAction::OpenRestock { field_name, name } => {
            open_restock(app, &field_name, &name, today).await
        }
        ShelfAction::ListArchived { field_name } => list_archived(app, &field_name).await,
        ShelfAction::Restock {
            field_name,
            name,
            added,
            values,
        } => {
            let Some((field, template)) = target(app, &field_name) else {
                return close(app);
            };
            let source = source(&field);
            let result = crate::shelf::restock(
                &app.transport,
                &template,
                &source,
                &name,
                &added,
                &values,
                today,
            )
            .await;
            match result {
                Ok(()) => {
                    take_restocked(app, cache, &field_name, &source, &name);
                    // A new `allow_create` value joins its options, as after
                    // the sub-form's create.
                    if let Some(template_name) = &field.create_template {
                        super::loop_::persist_new_template_options(app, template_name, &values);
                    }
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
                    take_restocked(app, cache, &field_name, &source, &name);
                    app.set_status_warning(e.to_string());
                }
            }
        }
    }
}

async fn archive(
    app: &mut App,
    cache: &mut Cache,
    field_name: &str,
    name: &str,
    removed: &str,
    today: NaiveDate,
) {
    let Some((field, template)) = target(app, field_name) else {
        return close(app);
    };
    let source = source(&field);
    let result =
        crate::shelf::archive(&app.transport, &template, &source, name, removed, today).await;
    match result {
        Ok(()) => {
            close(app);
            drop_archived(app, cache, &field, &source, name, removed);
        }
        Err(ArchiveError::Refused(Refused {
            reason: Refusal::Date(why),
            ..
        })) => {
            if let Some(ShelfPrompt::ArchiveDate(prompt)) = prompt(app) {
                prompt.error = Some(why.to_string());
            }
        }
        Err(e) => {
            close(app);
            app.set_status_warning(e.to_string());
        }
    }
}

async fn open_restock(app: &mut App, field_name: &str, name: &str, today: NaiveDate) {
    let Some((field, template)) = target(app, field_name) else {
        return close(app);
    };
    let Some(archive) = template.archive.as_ref() else {
        return close(app);
    };
    let template_name = field.create_template.clone().unwrap_or_default();
    let found = crate::shelf::find(&app.transport, &template, &source(&field), name).await;
    match found {
        Ok(note) => {
            let overlay = RestockOverlay::new(
                field_name,
                name,
                &template_name,
                &template,
                archive,
                &today.format("%Y-%m-%d").to_string(),
                &note.restock_defaults(),
            );
            if let Some(fs) = app.form_state.as_mut() {
                fs.shelf_prompt = Some(ShelfPrompt::Restock(overlay));
            }
        }
        Err(refused) => {
            close(app);
            app.set_status_warning(refused.to_string());
        }
    }
}

async fn list_archived(app: &mut App, field_name: &str) {
    let Some((field, _)) = target(app, field_name) else {
        return;
    };
    match crate::data::list_archived(&app.transport, &app.config, &field).await {
        Ok(list) => {
            if let Some(fs) = app.form_state.as_mut() {
                fs.archived.lists.insert(field_name.to_string(), list);
                if fs.dropdown_open {
                    fs.archived.shown = Some(Shown::new(field_name));
                }
            }
        }
        Err(e) => app.set_status_warning(list_archived_failed_message(field_name, &e)),
    }
}

/// The status line when `Ctrl+E` couldn't list a field's archive folder.
fn list_archived_failed_message(field_name: &str, error: &anyhow::Error) -> String {
    format!("couldn't list the archived options for {field_name}: {error:#}")
}

/// The field named `field_name` in the open module, and its archive-enabled
/// template, cloned so the operation can borrow the transport.
fn target(app: &App, field_name: &str) -> Option<(FieldConfig, TemplateConfig)> {
    let module_key = app.module_keys.get(app.selected_module)?;
    let field = app
        .config
        .modules
        .get(module_key)?
        .fields
        .iter()
        .find(|f| f.name == field_name)?;
    let template = app
        .config
        .templates
        .as_ref()?
        .get(field.create_template.as_deref()?)?;
    template.archive.as_ref()?;
    Some((field.clone(), template.clone()))
}

/// The folder the field lists, which the operations take as `dir`.
fn source(field: &FieldConfig) -> String {
    field.source.clone().unwrap_or_default()
}

fn prompt(app: &mut App) -> Option<&mut ShelfPrompt> {
    app.form_state.as_mut()?.shelf_prompt.as_mut()
}

fn close(app: &mut App) {
    if let Some(fs) = app.form_state.as_mut() {
        fs.shelf_prompt = None;
    }
}

/// After an archive: `name` leaves the field's options and the cache entry
/// for `source`. The highlight moves to the on-shelf option the dropdown
/// showed below it, or above it if it was last, and the field is emptied when
/// the dropdown now shows no on-shelf option. When the field's archived
/// options are listed, `name` joins them, dated `removed`.
fn drop_archived(
    app: &mut App,
    cache: &mut Cache,
    field: &FieldConfig,
    source: &str,
    name: &str,
    removed: &str,
) {
    if let Some(fs) = app.form_state.as_mut() {
        if let Some(list) = fs.archived.lists.get_mut(&field.name) {
            list.retain(|o| o.name != name);
            list.push(ArchivedOption {
                name: name.to_string(),
                removed: Some(removed.to_string()),
            });
            sort_archived(list);
        }
        let at = listed(fs, field).iter().position(|o| o == name);
        if let Some(options) = fs.field_options.get_mut(&field.name) {
            options.retain(|o| o != name);
        }
        let shown = listed(fs, field);
        let next = at.and_then(|i| shown.get(i).or_else(|| shown.get(i.checked_sub(1)?)));
        fs.field_values
            .insert(field.name.clone(), next.cloned().unwrap_or_default());
    }
    uncache(app, cache, source, name);
}

/// After an archive: `name` leaves the `state.json` cache entry for `source`,
/// if there is one. The shelf screen calls this too.
pub(super) fn uncache(app: &mut App, cache: &mut Cache, source: &str, name: &str) {
    if let Some(mut cached) = cache.get(source) {
        cached.retain(|o| o != name);
        cache.set(source, cached);
        save(app, cache);
    }
}

/// After a restock that left the note on the shelf: the field takes `name`,
/// its search text clears, the dropdown and the overlay close, and the name
/// joins the field's options and the cache entry for `source`. It leaves the
/// field's archived options, if they're listed. Shelf order isn't worked out
/// again, so the name stays at the end of the list, with no age hint until
/// the next form open.
fn take_restocked(app: &mut App, cache: &mut Cache, field_name: &str, source: &str, name: &str) {
    if let Some(fs) = app.form_state.as_mut() {
        fs.shelf_prompt = None;
        archived::picked(fs, field_name);
        if let Some(list) = fs.archived.lists.get_mut(field_name) {
            list.retain(|o| o.name != name);
        }
        if let Some(hints) = fs.shelf_hints.get_mut(field_name) {
            hints.remove(name);
        }
        fs.field_values
            .insert(field_name.to_string(), name.to_string());
        fs.search_buffers.remove(field_name);
        fs.dropdown_open = false;
        let options = fs.field_options.entry(field_name.to_string()).or_default();
        if !is_existing_option(name, options) {
            options.push(name.to_string());
        }
    }
    cache_restocked(app, cache, source, name);
}

/// After a restock that left the note on the shelf: `name` joins the
/// `state.json` cache entry for `source`, unless it's there. The shelf screen
/// calls this too.
pub(super) fn cache_restocked(app: &mut App, cache: &mut Cache, source: &str, name: &str) {
    let mut cached = cache.get(source).unwrap_or_default();
    if !is_existing_option(name, &cached) {
        cached.push(name.to_string());
        cache.set(source, cached);
        save(app, cache);
    }
}

/// The shelf screen's restock from the archive: `name` joins the cache entry
/// for `source` only if there is one. The screen can open before any form has
/// listed `source`, and an entry made from nothing would hold this one name,
/// which a later failed listing would then offer as the whole shelf.
pub(super) fn recache(app: &mut App, cache: &mut Cache, source: &str, name: &str) {
    if cache.get(source).is_some() {
        cache_restocked(app, cache, source, name);
    }
}

fn save(app: &mut App, cache: &Cache) {
    if let Err(e) = cache.save() {
        app.set_status_warning(format!("cache.save failed: {e}"));
    }
}
