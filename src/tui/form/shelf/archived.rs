//! `Ctrl+E`: archived options under an archive-enabled select's open
//! dropdown (option-archive spec §8.1, §8.2).
//!
//! The first `Ctrl+E` for a field asks the event loop to list its archive
//! folder ([`ShelfAction::ListArchived`]). The list is kept for the life of
//! the form, so later presses show it again without a request. It is shown
//! only while the dropdown that showed it stays open. Once the dropdown
//! closes it is forgotten, so every dropdown opens with on-shelf options
//! only.
//!
//! `Up` and `Down` move onto archived options as they move onto on-shelf
//! ones, by writing the name into the field, and remember the value it held
//! before (`Shown::restore`). Only `Enter`, through the D7 prompt, picks one.
//! Every pick calls `picked`, which forgets that value. Anything else that
//! closes the dropdown puts it back: `Esc`, `Tab`, `Shift+Tab` and the
//! `Ctrl+E` hide through `leave`, and any other close (the sub-form opening,
//! a preset skipping the field) through `forget_if_closed`.

use std::collections::HashMap;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::{ShelfAction, archive_enabled};
use crate::app::{App, FormState};
use crate::autocreate::is_existing_option;
use crate::data::{ArchivedOption, OptionsTier};
use crate::tui::form::FormAction;

/// The status line when `Ctrl+E` is pressed on options the vault didn't
/// list (spec §10).
pub const ARCHIVED_UNAVAILABLE: &str = "vault unavailable: this list didn't come from the vault, so its archived options can't be listed";

/// The form's archived options: each field's listing, and which dropdown
/// shows its own.
#[derive(Debug, Default)]
pub struct Archived {
    /// Each field's archived options, from its first `Ctrl+E` in this form,
    /// newest `last_removed` first. Archive and restock in this form keep it
    /// up to date.
    pub lists: HashMap<String, Vec<ArchivedOption>>,
    /// The open dropdown showing its archived options, if one is.
    pub shown: Option<Shown>,
}

/// An open dropdown showing its archived options.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    pub field_name: String,
    /// The value the field held before the highlight moved onto an archived
    /// option. `None` while the highlight is on an on-shelf option, or hasn't
    /// moved since the list was shown.
    pub restore: Option<String>,
}

impl Shown {
    pub fn new(field_name: &str) -> Self {
        Shown {
            field_name: field_name.to_string(),
            restore: None,
        }
    }
}

/// Whether `key` is `Ctrl+E`.
pub(in crate::tui::form) fn is_ctrl_e(key: &KeyEvent) -> bool {
    key.modifiers.contains(KeyModifiers::CONTROL)
        && matches!(key.code, KeyCode::Char('e') | KeyCode::Char('E'))
}

/// `Ctrl+E` in the form, outside every overlay. On the active field, if it is
/// an archive-enabled select with its dropdown open, it shows the field's
/// archived options, or hides them when they're shown. Anywhere else it does
/// nothing, and it never types into a field or a search buffer.
///
/// The first press for a field returns [`ShelfAction::ListArchived`] for the
/// event loop to run. Later presses in the same form show the list they
/// got. When the options came from the cache or from nothing, it shows
/// nothing and says the vault is unavailable.
pub(in crate::tui::form) fn handle_ctrl_e(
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
    let field_name = field.name.clone();
    if is_shown(form_state, &field_name) {
        if let Some(form_state) = app.form_state.as_mut() {
            leave(form_state);
        }
        return FormAction::None;
    }
    if form_state.options_tiers.get(&field_name) != Some(&OptionsTier::Transport) {
        app.set_status_warning(ARCHIVED_UNAVAILABLE);
        return FormAction::None;
    }
    if !form_state.archived.lists.contains_key(&field_name) {
        return FormAction::Shelf(ShelfAction::ListArchived { field_name });
    }
    if let Some(form_state) = app.form_state.as_mut() {
        form_state.archived.shown = Some(Shown::new(&field_name));
    }
    FormAction::None
}

/// Whether `field_name`'s dropdown is open and showing its archived options.
pub fn is_shown(form_state: &FormState, field_name: &str) -> bool {
    form_state.dropdown_open
        && form_state
            .archived
            .shown
            .as_ref()
            .is_some_and(|s| s.field_name == field_name)
}

/// The archived options `field_name`'s dropdown shows after its on-shelf
/// ones: none unless [`is_shown`]. Otherwise the field's listing, less any
/// name the field's on-shelf options hold (spec §10), and with a non-empty
/// `search`, those holding it, ignoring case, as the on-shelf options are
/// filtered.
pub fn shown<'a>(
    form_state: &'a FormState,
    field_name: &str,
    search: &str,
) -> Vec<&'a ArchivedOption> {
    if !is_shown(form_state, field_name) {
        return Vec::new();
    }
    let on_shelf: &[String] = form_state
        .field_options
        .get(field_name)
        .map_or(&[], Vec::as_slice);
    let search = search.to_lowercase();
    form_state
        .archived
        .lists
        .get(field_name)
        .into_iter()
        .flatten()
        .filter(|o| !is_existing_option(&o.name, on_shelf))
        .filter(|o| search.is_empty() || o.name.to_lowercase().contains(&search))
        .collect()
}

/// Whether `value` is one of the archived options `field_name`'s dropdown
/// shows, whatever the search text.
pub fn is_archived(form_state: &FormState, field_name: &str, value: &str) -> bool {
    shown(form_state, field_name, "")
        .iter()
        .any(|o| o.name == value)
}

/// Before `Up` or `Down` writes `next` into `field_name`: moving onto an
/// archived option remembers the value it's leaving, unless one is already
/// remembered, and moving onto an on-shelf option forgets it.
pub(in crate::tui::form) fn track(form_state: &mut FormState, field_name: &str, next: &str) {
    if !is_shown(form_state, field_name) {
        return;
    }
    let onto_archived = is_archived(form_state, field_name, next);
    let current = form_state
        .field_values
        .get(field_name)
        .cloned()
        .unwrap_or_default();
    if let Some(shown) = form_state.archived.shown.as_mut() {
        if !onto_archived {
            shown.restore = None;
        } else if shown.restore.is_none() {
            shown.restore = Some(current);
        }
    }
}

/// Hide the archived options. With the dropdown open, the field gets back
/// the value it held before the highlight moved onto an archived option.
/// `Esc` and `Tab` and `Shift+Tab` call this as they close the dropdown,
/// and `Ctrl+E` as it hides the list.
pub(in crate::tui::form) fn leave(form_state: &mut FormState) {
    let Some(shown) = form_state.archived.shown.take() else {
        return;
    };
    if form_state.dropdown_open
        && let Some(value) = shown.restore
    {
        form_state.field_values.insert(shown.field_name, value);
    }
}

/// `field_name` just took a value the user picked: an option confirmed with
/// `Enter`, `o` or a restock on the D7 prompt, a novel value, or a preset.
/// The shown list and the value `leave` would put back are forgotten, so
/// nothing undoes the pick.
pub(crate) fn picked(form_state: &mut FormState, field_name: &str) {
    if form_state
        .archived
        .shown
        .as_ref()
        .is_some_and(|s| s.field_name == field_name)
    {
        form_state.archived.shown = None;
    }
}

/// Once the dropdown that showed the list has closed, forget the list and
/// put back any value `leave` would have: a close that wasn't a pick (see
/// [`picked`]) leaves no archived name in the field. Called before and after
/// each form key, and after the archive check opens the sub-form, so every
/// dropdown opens with on-shelf options only.
pub(crate) fn forget_if_closed(form_state: &mut FormState) {
    if form_state.dropdown_open {
        return;
    }
    if let Some(Shown {
        field_name,
        restore: Some(value),
    }) = form_state.archived.shown.take()
    {
        form_state.field_values.insert(field_name, value);
    }
}

/// The form's values as a preset saves them: a field whose highlight is on
/// an archived option counts with the value it held before, the one `leave`
/// would put back, since browsing the list picks nothing.
pub(in crate::tui::form) fn chosen_values(form_state: &FormState) -> HashMap<String, String> {
    let mut values = form_state.field_values.clone();
    if let Some(Shown {
        field_name,
        restore: Some(value),
    }) = form_state.archived.shown.as_ref()
    {
        values.insert(field_name.clone(), value.clone());
    }
    values
}
