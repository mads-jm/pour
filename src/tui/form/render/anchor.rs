//! Where the select dropdown, its "+ Create" box and the table editor open:
//! under their field, or above it when the bottom of the form is too close.

use std::ops::Range;

use ratatui::layout::Rect;

/// The rows of `area` an overlay takes, for an active field on rows `field`
/// (counted from the top of `area`, end exclusive).
///
/// Below the field when at least `min` rows are free there: `max` rows tall,
/// or as many as are left. Otherwise above it, filled the same way, with its
/// bottom border on the row over the field. The field's own rows are never
/// covered, so a search buffer or a table's row stays readable. When neither
/// side has `min` rows, the overlay takes the side with more room and the
/// caller's own floor decides whether it draws. The returned rect keeps
/// `area`'s columns.
pub(super) fn overlay_rows(area: Rect, field: Range<usize>, min: u16, max: u16) -> Rect {
    let row = |n: usize| u16::try_from(n).unwrap_or(u16::MAX).min(area.height);
    let (top, below) = (row(field.start), row(field.end));
    let room_below = area.height - below;
    let (y, height) = if room_below >= min || room_below >= top {
        (below, max.min(room_below))
    } else {
        let height = max.min(top);
        (top - height, height)
    };
    Rect {
        y: area.y + y,
        height,
        ..area
    }
}

/// The `min` for a select's boxes: room for the whole option list or three
/// options, whichever is fewer, plus two borders. Pass the unfiltered count,
/// so the options box and the "+ Create" box keep one side however the
/// search narrows the list.
pub(super) fn select_min(options: usize) -> u16 {
    u16::try_from(options.min(3)).unwrap_or(3) + 2
}
