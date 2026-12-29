use crate::app::{App, FormState, SubFormState};
use crate::tui::form::FormAction;
use crate::tui::form::shelf::archived;
use crate::tui::form::shelf::{ArchivedPrompt, ShelfPrompt};

/// Inline cycle for a select field (Left/Right when dropdown closed).
pub(super) fn inline_cycle(form_state: &mut FormState, field_name: &str, delta: i32) {
    if let Some(opts) = form_state.field_options.get(field_name).cloned() {
        if opts.is_empty() {
            return;
        }
        let current = form_state
            .field_values
            .get(field_name)
            .cloned()
            .unwrap_or_default();
        let idx = opts.iter().position(|o| o == &current).unwrap_or(0);
        let new_idx = if delta < 0 {
            if idx == 0 { opts.len() - 1 } else { idx - 1 }
        } else {
            (idx + 1) % opts.len()
        };
        form_state
            .field_values
            .insert(field_name.to_string(), opts[new_idx].clone());
    }
}

/// Handle Enter for a select field.
///
/// Takes `&mut App` to avoid split-borrow issues (template lookup needs
/// `app.config`, create-template opens `app.form_state.sub_form`).
pub(super) fn handle_select_enter(
    app: &mut App,
    module_key: &str,
    field_name: &str,
    is_allow_create: bool,
    is_static_allow_create: bool,
    active_config_idx: Option<usize>,
) -> FormAction {
    // Read search buffer
    let search = app
        .form_state
        .as_ref()
        .and_then(|fs| fs.search_buffers.get(field_name).cloned())
        .unwrap_or_default();

    if !is_allow_create || search.is_empty() {
        let form_state = app.form_state.as_mut().unwrap();
        let value = form_state.field_values.get(field_name).cloned();
        if let Some(name) = value.filter(|v| archived::is_archived(form_state, field_name, v)) {
            return open_archived_prompt(app, module_key, field_name, name);
        }
        if form_state.dropdown_open {
            archived::picked(form_state, field_name);
        }
        form_state.dropdown_open = !form_state.dropdown_open;
        return FormAction::None;
    }

    // Collect filtered options, then the archived ones the dropdown shows
    let filtered: Vec<String> = app
        .form_state
        .as_ref()
        .map(|fs| {
            let on_shelf = fs.field_options.get(field_name).into_iter().flatten();
            on_shelf
                .filter(|o| o.to_lowercase().contains(&search.to_lowercase()))
                .cloned()
                .chain(
                    archived::shown(fs, field_name, &search)
                        .into_iter()
                        .map(|o| o.name.clone()),
                )
                .collect()
        })
        .unwrap_or_default();

    if filtered.is_empty() {
        return handle_novel_value(
            app,
            module_key,
            field_name,
            &search,
            is_static_allow_create,
            active_config_idx,
        );
    }

    // Matches exist — confirm the highlighted one
    let current = app
        .form_state
        .as_ref()
        .and_then(|fs| fs.field_values.get(field_name).cloned())
        .unwrap_or_default();
    let best = if filtered.contains(&current) {
        current
    } else {
        filtered.into_iter().next().unwrap_or_default()
    };
    if app
        .form_state
        .as_ref()
        .is_some_and(|fs| archived::is_archived(fs, field_name, &best))
    {
        return open_archived_prompt(app, module_key, field_name, best);
    }
    let form_state = app.form_state.as_mut().unwrap();
    archived::picked(form_state, field_name);
    form_state.field_values.insert(field_name.to_string(), best);
    form_state.search_buffers.remove(field_name);
    form_state.dropdown_open = false;
    FormAction::None
}

fn handle_novel_value(
    app: &mut App,
    module_key: &str,
    field_name: &str,
    search: &str,
    is_static_allow_create: bool,
    active_config_idx: Option<usize>,
) -> FormAction {
    let field = app
        .config
        .modules
        .get(module_key)
        .and_then(|m| m.fields.iter().find(|f| f.name == field_name));
    let archive_enabled = field.is_some_and(|f| app.config.field_archive(f).is_some());
    let sub_form = opens_sub_form(app, module_key, field_name);

    // The archive folder is read only here, once the value would otherwise be
    // novel. That takes the transport, so the event loop does it and then
    // calls `take_novel_value` on no match.
    if archive_enabled {
        return FormAction::CheckArchived {
            field_name: field_name.to_string(),
            value: search.to_string(),
            sub_form,
        };
    }
    take_novel_value(
        app,
        module_key,
        field_name,
        search,
        sub_form,
        is_static_allow_create,
        active_config_idx,
    )
}

/// `Enter` would take the archived option `name`: open the D7 prompt for it,
/// as a typed archived name does, and change nothing else. The name came from
/// the archive listing, so no request is needed.
fn open_archived_prompt(
    app: &mut App,
    module_key: &str,
    field_name: &str,
    name: String,
) -> FormAction {
    let fits = opens_sub_form(app, module_key, field_name);
    if let Some(form_state) = app.form_state.as_mut() {
        form_state.shelf_prompt = Some(ShelfPrompt::Archived(ArchivedPrompt {
            field_name: field_name.to_string(),
            name,
            fits,
            error: None,
        }));
    }
    FormAction::None
}

/// Whether a novel value on this field opens the sub-form: the field has a
/// `create_template` that exists, and the terminal is big enough to show it.
/// Otherwise the typed text is taken as is, and submit creates a bare stub.
fn opens_sub_form(app: &App, module_key: &str, field_name: &str) -> bool {
    let template = app
        .config
        .modules
        .get(module_key)
        .and_then(|m| m.fields.iter().find(|f| f.name == field_name))
        .and_then(|f| f.create_template.as_deref())
        .and_then(|name| app.config.templates.as_ref()?.get(name));
    template.is_some() && crate::tui::form::overlays::sub_form::terminal_fits()
}

/// Take `search` as a novel value: open the sub-form when `sub_form` is set,
/// or else accept the typed text (adding it to a static select's options).
pub(crate) fn take_novel_value(
    app: &mut App,
    module_key: &str,
    field_name: &str,
    search: &str,
    sub_form: bool,
    is_static_allow_create: bool,
    active_config_idx: Option<usize>,
) -> FormAction {
    // Check for create_template on the field
    let create_template = app
        .config
        .modules
        .get(module_key)
        .and_then(|m| m.fields.iter().find(|f| f.name == field_name))
        .and_then(|f| f.create_template.clone());

    if sub_form && let Some(ref tpl_name) = create_template {
        let template = app
            .config
            .templates
            .as_ref()
            .and_then(|t| t.get(tpl_name.as_str()))
            .cloned();

        if let Some(template) = template {
            let form_state = app.form_state.as_mut().unwrap();
            form_state.dropdown_open = false;
            form_state.sub_form = Some(SubFormState::new(
                tpl_name.clone(),
                search.to_string(),
                field_name.to_string(),
                &template,
            ));
            form_state.search_buffers.remove(field_name);
            return FormAction::None;
        }
    }

    // The typed text is the pick. Opening the sub-form above isn't one yet:
    // its create sets the field, and until then the field gets back what a
    // browsed archived option replaced.
    let form_state = app.form_state.as_mut().unwrap();
    archived::picked(form_state, field_name);

    if is_static_allow_create {
        if let Some(opts) = form_state.field_options.get_mut(field_name)
            && !opts.iter().any(|o| o == search)
        {
            opts.push(search.to_string());
        }
        form_state
            .field_values
            .insert(field_name.to_string(), search.to_string());
        form_state.search_buffers.remove(field_name);
        form_state.dropdown_open = false;
        if let Some(idx) = active_config_idx {
            return FormAction::AppendStaticOption {
                field_index: idx,
                value: search.to_string(),
            };
        }
        return FormAction::None;
    }

    // Fallback: accept typed text as novel value
    form_state
        .field_values
        .insert(field_name.to_string(), search.to_string());
    form_state.search_buffers.remove(field_name);
    form_state.dropdown_open = false;
    FormAction::None
}
