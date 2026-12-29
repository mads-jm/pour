pub mod app;
pub mod autocreate;
pub mod config;
pub(crate) mod config_archive; // types re-exported from `config`
pub(crate) mod config_edit;
pub(crate) mod config_updates; // internal TUI configure helper — no external API
pub mod data;
pub mod hooks;
pub mod init;
pub mod oneshot;
pub mod output;
pub mod paths;
pub mod priors;
pub mod server;
pub mod shelf;
pub mod sound;
pub mod transport;
pub mod tui;
pub mod util;
pub mod visibility;

use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

pub fn should_handle_key_event(key_event: KeyEvent) -> bool {
    key_event.kind == KeyEventKind::Press
}

/// Read Ctrl+J as a plain Enter.
///
/// Some terminals send Shift+Enter as a line feed (0x0A), which crossterm
/// reports as `Char('j')` with CONTROL. Text inputs insert any `Char` without
/// checking modifiers, so without this Shift+Enter typed a `j`. Ctrl+J and
/// Ctrl+Shift+J (`'j'` or `'J'`) become `Enter` with no modifiers, keeping the
/// event's kind and state. Ctrl+Alt+J and every other key pass through as
/// they came.
pub fn ctrl_j_as_enter(key_event: KeyEvent) -> KeyEvent {
    let ctrl_j = matches!(key_event.code, KeyCode::Char('j' | 'J'))
        && key_event.modifiers.contains(KeyModifiers::CONTROL)
        && !key_event.modifiers.contains(KeyModifiers::ALT);
    if !ctrl_j {
        return key_event;
    }
    KeyEvent {
        code: KeyCode::Enter,
        modifiers: KeyModifiers::NONE,
        ..key_event
    }
}
