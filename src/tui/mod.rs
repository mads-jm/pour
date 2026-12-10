pub mod configure;
pub mod dashboard;
pub mod form;
pub(crate) mod loop_; // main TUI event loop — re-export the two binary entry points below
mod shelf;
pub mod summary;

// Binary entry points from loop_ — exposed so main.rs can call them without
// importing the whole loop_ module into the public API. `handle_submit` is
// exposed for tests/tui_submit.rs, `handle_save` for
// tests/tui_vault_settings.rs, `handle_check_archived` for
// tests/tui_archived.rs, and `handle_create_from_template` for
// tests/server_archived.rs. `handle_shelf_action` is exposed for
// tests/tui_shelf.rs.
pub use loop_::{
    fetch_current_values, fetch_dynamic_options, handle_check_archived,
    handle_create_from_template, handle_save, handle_submit, resolve_priors, run_loop,
};
pub use shelf::handle_shelf_action;

use crate::app::{App, Screen};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use std::time::Instant;

/// Render overflow arrow hints on top of a list area.
///
/// Call this after rendering a `List` widget. It paints a small `▲` or `▼`
/// indicator in the top-right or bottom-right corner when the list has more
/// items than visible rows.
///
/// - `total_rows`: the total number of visual rows in the list (items count,
///   including any extra preview rows).
/// - `scroll_offset`: the first visible row index (0 if not scrollable).
pub(crate) fn render_overflow_hints(
    frame: &mut Frame,
    area: Rect,
    total_rows: usize,
    scroll_offset: usize,
) {
    let visible = area.height as usize;
    if total_rows <= visible {
        return;
    }

    let hint_style = Style::default().fg(Color::DarkGray);

    // Top hint: there are rows above the viewport
    if scroll_offset > 0 && area.width > 0 && area.height > 0 {
        let hint_area = Rect {
            x: area.x + area.width.saturating_sub(2),
            y: area.y,
            width: 1,
            height: 1,
        };
        frame.render_widget(Paragraph::new(Span::styled("▲", hint_style)), hint_area);
    }

    // Bottom hint: there are rows below the viewport
    if scroll_offset + visible < total_rows && area.width > 0 && area.height > 0 {
        let hint_area = Rect {
            x: area.x + area.width.saturating_sub(2),
            y: area.y + area.height - 1,
            width: 1,
            height: 1,
        };
        frame.render_widget(Paragraph::new(Span::styled("▼", hint_style)), hint_area);
    }
}

/// Top-level action returned by event handling.
#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    /// No state change needed.
    None,
    /// The user wants to quit the application.
    Quit,
    /// Submit the current form for writing.
    Submit,
    /// Navigate to a different screen.
    Navigate(Screen),
    /// Save the current configure state to disk.
    Save,
    /// Fetch a directory listing for the given vault-relative path.
    Browse(String),
    /// Add a new default field to the current module.
    AddField,
    /// Remove a field at the given index from the current module.
    RemoveField(usize),
    /// Swap two fields at the given indices in the current module.
    ReorderFields(usize, usize),
    /// Delete the current module entirely.
    DeleteModule,
    /// Reorder modules: swap selected module in the given direction, then persist.
    ReorderModules(dashboard::MoveDirection),
    /// Open the new module creation screen.
    NewModule,
    /// Save the new module being configured to disk.
    SaveNewModule,
    /// Re-attempt the API connection.
    RefreshTransport,
    /// Add a new default sub-field to a composite_array field (field_index).
    AddSubField(usize),
    /// Remove a sub-field at (field_index, sub_field_index).
    RemoveSubField(usize, usize),
    /// Swap two sub-fields at (field_index, a, b).
    ReorderSubFields(usize, usize, usize),
    /// Open in Obsidian. Carries optional vault-relative file path.
    OpenInObsidian(Option<String>),
    /// Check the archive folder for a value typed into a select. See
    /// [`form::FormAction::CheckArchived`].
    CheckArchived {
        field_name: String,
        value: String,
        sub_form: bool,
    },
    /// Archive, find or restock an option. See [`form::FormAction::Shelf`].
    Shelf(form::shelf::ShelfAction),
    /// Create a note from the sub-form template overlay.
    CreateFromTemplate {
        field_name: String,
        template_name: String,
        note_name: String,
        field_values: std::collections::HashMap<String, String>,
    },
    /// Save (upsert) a preset for the current module.
    SavePreset {
        name: String,
        description: Option<String>,
        values: std::collections::HashMap<String, String>,
    },
    /// Delete a preset by name for the current module.
    DeletePreset { name: String },
    /// Reorder a preset by name in the given direction (+1 or -1).
    ReorderPreset { name: String, direction: i32 },
    /// Append a novel option to a static_select module field's `options` list.
    AppendStaticOption { field_index: usize, value: String },
    /// Save a per-field preset (composite_array rows) for the current module.
    SaveFieldPreset {
        field_name: String,
        name: String,
        description: Option<String>,
        rows: Vec<Vec<String>>,
    },
    /// Apply a saved per-field preset, replacing the rows of the named field.
    ApplyFieldPreset {
        field_name: String,
        preset_name: String,
    },
    /// Delete a saved per-field preset by name.
    DeleteFieldPreset {
        field_name: String,
        preset_name: String,
    },
    /// Suspend the TUI and run the PWA server inline until the user hits Ctrl+C.
    Serve,
}

/// Render an ephemeral status-bar toast at the bottom of the terminal when
/// `app.status_message` is set and not yet expired.
///
/// This is called by the top-level `render` function so every screen gets it
/// for free without any per-screen changes.
fn render_status_bar(app: &App, frame: &mut Frame, area: Rect) {
    let Some(ref msg) = app.status_message else {
        return;
    };
    if Instant::now() >= msg.expires_at {
        return;
    }
    let style = Style::default()
        .fg(Color::Yellow)
        .add_modifier(Modifier::BOLD);
    let line = Line::from(vec![
        Span::styled("⚠ ", style),
        Span::styled(msg.text.clone(), style),
    ]);
    frame.render_widget(Paragraph::new(line), area);
}

/// Dispatch rendering to the correct view based on the current screen.
///
/// When `app.status_message` is active and unexpired, the toast is painted on
/// top of the bottom row of whatever the screen just rendered. Each existing
/// screen render uses `frame.area()` as its layout root, so the screen fills
/// the full terminal; the toast then overwrites the last one row — which every
/// screen uses as its footer anyway.
pub(crate) fn render(app: &App, frame: &mut Frame) {
    // Render the active screen into the full terminal area.
    match app.screen {
        Screen::Dashboard => dashboard::render(app, frame),
        Screen::Form => form::render(app, frame),
        Screen::Summary => summary::render(app, frame),
        Screen::Configure => configure::render(app, frame),
    }

    // Overlay the toast on top of the bottom row when active.
    let has_toast = app
        .status_message
        .as_ref()
        .map(|m| Instant::now() < m.expires_at)
        .unwrap_or(false);

    if has_toast {
        let full_area = frame.area();
        if full_area.height > 0 {
            let toast_area = Rect {
                x: full_area.x,
                y: full_area.y + full_area.height - 1,
                width: full_area.width,
                height: 1,
            };
            render_status_bar(app, frame, toast_area);
        }
    }
}

/// Dispatch a key event to the correct handler based on the current screen.
///
/// Returns an `Action` that the main loop should act on.
pub fn handle_event(app: &mut App, key: crossterm::event::KeyEvent) -> Action {
    match app.screen {
        Screen::Dashboard => match dashboard::handle_key(app, key) {
            dashboard::DashboardAction::Quit => Action::Quit,
            dashboard::DashboardAction::SelectModule => {
                let module_key = app.module_keys.get(app.selected_module).cloned();
                if let Some(key) = module_key {
                    app.form_state = app.init_form(&key);
                    app.screen = Screen::Form;
                }
                Action::Navigate(Screen::Form)
            }
            dashboard::DashboardAction::ConfigureModule => {
                let module_key = app.module_keys.get(app.selected_module).cloned();
                if let Some(key) = module_key {
                    app.configure_state = app.init_configure(&key);
                    app.screen = Screen::Configure;
                    Action::Navigate(Screen::Configure)
                } else {
                    Action::None
                }
            }
            dashboard::DashboardAction::ConfigureVault => {
                app.configure_state = Some(app.init_vault_configure());
                app.screen = Screen::Configure;
                Action::Navigate(Screen::Configure)
            }
            dashboard::DashboardAction::ReorderModule(dir) => Action::ReorderModules(dir),
            dashboard::DashboardAction::NewModule => Action::NewModule,
            dashboard::DashboardAction::RefreshTransport => Action::RefreshTransport,
            dashboard::DashboardAction::OpenInObsidian => Action::OpenInObsidian(None),
            dashboard::DashboardAction::Serve => Action::Serve,
            dashboard::DashboardAction::None => Action::None,
        },

        Screen::Form => match form::handle_key(app, key) {
            form::FormAction::Cancel => {
                app.form_state = None;
                app.screen = Screen::Dashboard;
                Action::Navigate(Screen::Dashboard)
            }
            form::FormAction::Submit => Action::Submit,
            form::FormAction::CheckArchived {
                field_name,
                value,
                sub_form,
            } => Action::CheckArchived {
                field_name,
                value,
                sub_form,
            },
            form::FormAction::Shelf(action) => Action::Shelf(action),
            form::FormAction::CreateFromTemplate {
                field_name,
                template_name,
                note_name,
                field_values,
            } => Action::CreateFromTemplate {
                field_name,
                template_name,
                note_name,
                field_values,
            },
            form::FormAction::SavePreset {
                name,
                description,
                values,
            } => Action::SavePreset {
                name,
                description,
                values,
            },
            form::FormAction::DeletePreset { name } => Action::DeletePreset { name },
            form::FormAction::ReorderPreset { name, direction } => {
                Action::ReorderPreset { name, direction }
            }
            form::FormAction::AppendStaticOption { field_index, value } => {
                Action::AppendStaticOption { field_index, value }
            }
            form::FormAction::SaveFieldPreset {
                field_name,
                name,
                description,
                rows,
            } => Action::SaveFieldPreset {
                field_name,
                name,
                description,
                rows,
            },
            form::FormAction::ApplyFieldPreset {
                field_name,
                preset_name,
            } => Action::ApplyFieldPreset {
                field_name,
                preset_name,
            },
            form::FormAction::CycleFieldPreset { .. } => {
                // Cycle is resolved to ApplyFieldPreset inside the form handler.
                Action::None
            }
            form::FormAction::DeleteFieldPreset {
                field_name,
                preset_name,
            } => Action::DeleteFieldPreset {
                field_name,
                preset_name,
            },
            form::FormAction::None => Action::None,
        },

        Screen::Summary => match summary::handle_key(key) {
            summary::SummaryAction::Quit => Action::Quit,
            summary::SummaryAction::Dashboard => {
                app.summary_state = None;
                app.screen = Screen::Dashboard;
                Action::Navigate(Screen::Dashboard)
            }
            summary::SummaryAction::AnotherEntry => {
                let module_key = app.module_keys.get(app.selected_module).cloned();
                if let Some(key) = module_key {
                    app.form_state = app.init_form(&key);
                    app.screen = Screen::Form;
                }
                app.summary_state = None;
                Action::Navigate(Screen::Form)
            }
            summary::SummaryAction::OpenInObsidian => {
                let file_path = app.summary_state.as_ref().and_then(|s| s.file_path.clone());
                Action::OpenInObsidian(file_path)
            }
            summary::SummaryAction::None => Action::None,
        },

        Screen::Configure => match configure::handle_key(app, key) {
            configure::ConfigureAction::Cancel => {
                app.configure_state = None;
                app.screen = Screen::Dashboard;
                Action::Navigate(Screen::Dashboard)
            }
            configure::ConfigureAction::Save => Action::Save,
            configure::ConfigureAction::BrowseDirectory(path) => Action::Browse(path),
            configure::ConfigureAction::AddField => Action::AddField,
            configure::ConfigureAction::RemoveField(idx) => Action::RemoveField(idx),
            configure::ConfigureAction::ReorderFields(a, b) => Action::ReorderFields(a, b),
            configure::ConfigureAction::DeleteModule => Action::DeleteModule,
            configure::ConfigureAction::SaveNewModule => Action::SaveNewModule,
            configure::ConfigureAction::AddSubField(fi) => Action::AddSubField(fi),
            configure::ConfigureAction::RemoveSubField(fi, si) => Action::RemoveSubField(fi, si),
            configure::ConfigureAction::ReorderSubFields(fi, a, b) => {
                Action::ReorderSubFields(fi, a, b)
            }
            configure::ConfigureAction::None => Action::None,
        },
    }
}
