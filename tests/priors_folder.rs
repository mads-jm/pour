//! Folder-template matching (`src/priors/folder.rs`): which vault folder
//! names a token in a module's folder could have produced (#35).

use pour::priors::folder::{FolderTemplate, Segment};

/// Parse `folder` and test `name` against its segment at `depth`.
fn matches(folder: &str, depth: usize, name: &str) -> bool {
    FolderTemplate::parse(folder).segments[depth].matches(name)
}

#[test]
fn literal_segments_are_used_as_written() {
    let t = FolderTemplate::parse("Coffee/Brews");
    assert_eq!(
        t.segments,
        vec![
            Segment::Literal("Coffee".to_string()),
            Segment::Literal("Brews".to_string())
        ]
    );
    assert!(FolderTemplate::parse("").segments.is_empty());
    assert_eq!(FolderTemplate::parse("/a//b/").segments.len(), 2);
}

#[test]
fn a_year_segment_takes_four_digits_and_nothing_else() {
    assert!(matches("Coffee/%Y", 1, "2026"));
    assert!(!matches("Coffee/%Y", 1, "Beans"));
    assert!(!matches("Coffee/%Y", 1, "Brewers"));
    assert!(!matches("Coffee/%Y", 1, "202"));
    assert!(!matches("Coffee/%Y", 1, "20261"));
}

#[test]
fn a_segment_mixing_literals_and_tokens_matches_as_a_whole() {
    assert!(matches("Log/%Y-%m", 1, "2026-12"));
    assert!(!matches("Log/%Y-%m", 1, "2026-1"));
    assert!(!matches("Log/%Y-%m", 1, "archive"));
    assert!(matches("W/week-%V", 1, "week-49"));
    assert!(!matches("W/week-%V", 1, "month-12"));
}

#[test]
fn a_field_token_matches_any_name() {
    assert!(matches("Brewers/{{category}}", 1, "grinder"));
    assert!(matches("Brewers/{{category}}", 1, "kettle"));
    assert!(matches("Gear/{{kind}}-%Y", 1, "pour over-2026"));
    assert!(!matches("Gear/{{kind}}-%Y", 1, "pour over"));
}

#[test]
fn name_specifiers_take_letters_and_padded_ones_take_a_space() {
    assert!(matches("%b", 0, "Dec"));
    assert!(matches("%A", 0, "Wednesday"));
    assert!(!matches("%b", 0, "12"));
    assert!(matches("%e", 0, " 9"));
    assert!(matches("%e", 0, "19"));
    assert!(!matches("%d", 0, " 9"));
}

#[test]
fn composite_specifiers_read_as_what_they_stand_for() {
    assert!(matches("Daily/%F", 1, "2026-12-09"));
    assert!(!matches("Daily/%F", 1, "Beans"));
    // `%D` is `%m/%d/%y`: three folder levels.
    let t = FolderTemplate::parse("Log/%D");
    assert_eq!(t.segments.len(), 4);
    assert!(t.segments[1].matches("12"));
    assert!(t.segments[3].matches("26"));
}

#[test]
fn a_percent_that_starts_no_specifier_is_literal() {
    // Same rule as `escape_nonspecifier_percent` at write time.
    assert_eq!(
        FolderTemplate::parse("100% Coffee/%%Y/%j").segments,
        vec![
            Segment::Literal("100% Coffee".to_string()),
            Segment::Literal("%Y".to_string()),
            Segment::Literal("%j".to_string()),
        ]
    );
}

#[test]
fn modifier_specifiers_match_anything() {
    assert!(matches("tz/%:z", 1, "+09:00"));
    assert!(matches("t/%S%.3f", 1, "07.123"));
}
