//! The filter line: `/` on an open shelf narrows both lists to the notes
//! whose name holds the typed text, ignoring case, as the dropdown's
//! type-to-filter matches its options.
//!
//! The filter lives on the open shelf and nowhere else: leaving the shelf
//! drops it, and it is never written. The header's counts, the shelf's
//! rollup and the column widths are worked out from every note, so the
//! filter changes which rows show and nothing else.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{
    Frame,
    layout::{Position, Rect},
    text::{Line, Span},
    widgets::Paragraph,
};
use unicode_width::UnicodeWidthStr;

use super::OpenShelf;
use super::render::key;

/// The longest filter, in characters. The dropdown's search buffer stops at
/// the same number.
pub const MAX_CHARS: usize = 100;
/// What a list says when it has notes and the filter matches none of them.
pub const NO_MATCH: &str = "no match";

/// The text typed after `/`, and whether the line is open to take more.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filter {
    pub text: String,
    /// The line is open: printable keys type into it.
    pub typing: bool,
}

impl Filter {
    /// Whether a note named `name` shows: its name holds the text, ignoring
    /// case. The text is not trimmed, and empty text matches every name.
    pub fn matches(&self, name: &str) -> bool {
        name.to_lowercase().contains(&self.text.to_lowercase())
    }

    /// Whether the line is open or holds text, so the screen draws it.
    pub fn shown(&self) -> bool {
        self.typing || !self.text.is_empty()
    }
}

impl OpenShelf {
    /// The highlight, as an index [`super::load::Lists::get`] takes, when
    /// the note there is listed and matches the filter. `None` when no note
    /// does.
    pub fn highlight(&self) -> Option<usize> {
        let lists = self.view.as_ref().ok()?;
        let (note, _) = lists.get(self.selected)?;
        self.filter.matches(&note.name).then_some(self.selected)
    }

    /// The indexes of the notes that match, on-shelf list first.
    fn matching(&self) -> Vec<usize> {
        let Ok(lists) = &self.view else {
            return Vec::new();
        };
        (0..lists.len())
            .filter(|&i| {
                lists
                    .get(i)
                    .is_some_and(|(n, _)| self.filter.matches(&n.name))
            })
            .collect()
    }

    /// After the text changed: keep the highlight while its note matches,
    /// or move it to the first match. With no match, it rests on the first
    /// row, which is what clearing the filter then highlights.
    fn follow(&mut self) {
        if self.highlight().is_none() {
            self.selected = self.matching().first().copied().unwrap_or_default();
        }
    }

    /// `Up`/`Down`: the previous or next matching row, across both lists.
    pub(super) fn step(&mut self, down: bool) {
        let matching = self.matching();
        let next = if down {
            matching.into_iter().find(|&i| i > self.selected)
        } else {
            matching.into_iter().rev().find(|&i| i < self.selected)
        };
        if let Some(next) = next {
            self.selected = next;
        }
    }

    /// `/`: open the line, holding any filter kept earlier.
    pub(super) fn start_filter(&mut self) {
        if self.view.is_ok() {
            self.filter.typing = true;
        }
    }

    /// `Esc`: drop the filter and close the line.
    pub(super) fn clear_filter(&mut self) {
        self.filter = Filter::default();
        self.follow();
    }

    /// A key while the line is open. `Enter` keeps the filter and `Esc`
    /// clears it, both closing the line. A `Ctrl` letter types nothing, but
    /// `Ctrl` with `Alt` types its character: Windows reports AltGr that
    /// way.
    pub(super) fn filter_key(&mut self, key: KeyEvent) {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL)
            && !key.modifiers.contains(KeyModifiers::ALT);
        match key.code {
            KeyCode::Enter => self.filter.typing = false,
            KeyCode::Esc => self.clear_filter(),
            KeyCode::Up => self.step(false),
            KeyCode::Down => self.step(true),
            KeyCode::Backspace => {
                if self.filter.text.pop().is_some() {
                    self.follow();
                }
            }
            KeyCode::Char(c)
                if !ctrl && !c.is_control() && self.filter.text.chars().count() < MAX_CHARS =>
            {
                self.filter.text.push(c);
                self.follow();
            }
            _ => {}
        }
    }
}

/// The line: `/` and the text, the end of it with `…` before when it is
/// wider than the row. While it is open, the terminal's cursor sits after
/// the text.
pub(super) fn render(frame: &mut Frame, area: Rect, filter: &Filter) {
    if area.height == 0 || area.width == 0 {
        return;
    }
    let lead = " / ";
    // Room for the text, and while typing, a cell for the cursor after it.
    let room = usize::from(area.width)
        .saturating_sub(lead.width())
        .saturating_sub(usize::from(filter.typing));
    let shown = tail(&filter.text, room);
    let end = lead.width() + shown.width();
    let line = Line::from(vec![
        Span::raw(" "),
        key("/"),
        Span::raw(" "),
        Span::raw(shown),
    ]);
    frame.render_widget(Paragraph::new(line), area);
    if filter.typing
        && let Ok(end) = u16::try_from(end)
        && end < area.width
    {
        frame.set_cursor_position(Position::new(area.x + end, area.y));
    }
}

/// The end of `text` that fits in `room` cells, after a `…` when some of it
/// is cut.
fn tail(text: &str, room: usize) -> String {
    if text.width() <= room {
        return text.to_string();
    }
    if room == 0 {
        return String::new();
    }
    let mut kept = Vec::new();
    let mut used = 1;
    for c in text.chars().rev() {
        let w = unicode_width::UnicodeWidthChar::width(c).unwrap_or(0);
        if used + w > room {
            break;
        }
        used += w;
        kept.push(c);
    }
    std::iter::once('…').chain(kept.into_iter().rev()).collect()
}
