pub mod configure;
pub mod dashboard;
pub mod form;
pub(crate) mod loop_; // main TUI event loop — re-export the two binary entry points below
pub mod recent;
mod shelf;
pub mod shelf_screen;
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

/// Render overflow arrow hints for a list drawn with no border.
///
/// Call this after rendering a `List` widget into `area`. When the list has
/// more items than visible rows it draws `▲` on the first row (rows above the
/// viewport) and `▼` on the last row (rows below). A hint's row gives up its
/// last two columns: the hint goes in the first and the last is blanked, so
/// the row's text stops just before the hint rather than running under it
/// and on past it (#63). Rows without a hint keep their full width.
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
    let x = area.x + area.width.saturating_sub(2);
    for (y, hint) in overflow_hints(area, total_rows, scroll_offset) {
        let buf = frame.buffer_mut();
        // A wide character just left of the hint would spill into its cell.
        if x > area.x
            && let Some(cell) = buf.cell_mut((x - 1, y))
            && unicode_width::UnicodeWidthStr::width(cell.symbol()) > 1
        {
            cell.set_symbol(" ");
        }
        for cx in x..area.right() {
            if let Some(cell) = buf.cell_mut((cx, y)) {
                cell.set_symbol(" ");
            }
        }
        put_hint(frame, x, y, hint);
    }
}

/// Render overflow arrow hints for a list drawn inside a bordered box, on
/// the box's border, so they take no cell a row could use.
///
/// `inner` is the box's inner area. `▲` goes on the top border and `▼` on the
/// bottom border, each above or below the inner area's last column: where
/// the textarea editor's right-aligned `title_top` and `title_bottom` hints
/// sit. The arguments are otherwise those of [`render_overflow_hints`].
pub(crate) fn render_border_overflow_hints(
    frame: &mut Frame,
    inner: Rect,
    total_rows: usize,
    scroll_offset: usize,
) {
    let x = inner.right().saturating_sub(1);
    for (_, hint) in overflow_hints(inner, total_rows, scroll_offset) {
        let border_y = if hint == "▲" {
            inner.y.checked_sub(1)
        } else {
            Some(inner.bottom())
        };
        if let Some(y) = border_y {
            put_hint(frame, x, y, hint);
        }
    }
}

/// The rows of `area` that get an overflow hint, with the hint: `▲` on the
/// first row when rows are hidden above, `▼` on the last when rows are hidden
/// below. Nothing for an area with no cells.
fn overflow_hints(
    area: Rect,
    total_rows: usize,
    scroll_offset: usize,
) -> impl Iterator<Item = (u16, &'static str)> {
    let visible = usize::from(area.height);
    let shows = total_rows > visible && area.width > 0 && area.height > 0;
    let up = shows && scroll_offset > 0;
    let down = shows && scroll_offset + visible < total_rows;
    let last = (area.y + area.height).saturating_sub(1);
    [(up, area.y, "▲"), (down, last, "▼")]
        .into_iter()
        .filter(|&(on, _, _)| on)
        .map(|(_, y, hint)| (y, hint))
}

/// Draw one hint at (`x`, `y`), dimmed, if that cell is on screen.
fn put_hint(frame: &mut Frame, x: u16, y: u16, hint: &str) {
    if let Some(cell) = frame.buffer_mut().cell_mut((x, y)) {
        cell.set_symbol(hint)
            .set_style(Style::default().fg(Color::DarkGray));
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
    /// Open a shelf, or archive or restock from the shelf screen.
    ShelfScreen(shelf_screen::ScreenAction),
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
        Screen::Shelf => shelf_screen::render(app, frame),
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
            dashboard::DashboardAction::Shelf => {
                Action::ShelfScreen(shelf_screen::ScreenAction::Enter)
            }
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

        Screen::Shelf => match shelf_screen::handle_key(app, key) {
            shelf_screen::ShelfKey::Quit => Action::Quit,
            shelf_screen::ShelfKey::Dashboard => Action::Navigate(Screen::Dashboard),
            shelf_screen::ShelfKey::Run(action) => Action::ShelfScreen(action),
            shelf_screen::ShelfKey::None => Action::None,
        },
    }
}
