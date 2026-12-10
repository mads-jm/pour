//! Folder-template matching (`src/priors/folder.rs`): which vault folder
//! names a token in a module's folder could have produced (#35).

use pour::output::template::{escape_nonspecifier_percent, render_path};
use pour::priors::folder::{FolderTemplate, Segment};
use std::collections::HashMap;

/// Parse `folder` and test `name` against its segment at `depth`.
fn matches(folder: &str, depth: usize, name: &str) -> bool {
    FolderTemplate::parse(folder, None).segments[depth].matches(name)
}

#[test]
fn literal_segments_are_used_as_written() {
    let t = FolderTemplate::parse("Coffee/Brews", None);
    assert_eq!(
        t.segments,
        vec![
            Segment::Literal("Coffee".to_string()),
            Segment::Literal("Brews".to_string())
        ]
    );
    assert!(FolderTemplate::parse("", None).segments.is_empty());
    assert_eq!(FolderTemplate::parse("/a//b/", None).segments.len(), 2);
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
    let t = FolderTemplate::parse("Log/%D", None);
    assert_eq!(t.segments.len(), 4);
    assert!(t.segments[1].matches("12"));
    assert!(t.segments[3].matches("26"));
}

#[test]
fn a_percent_that_starts_no_specifier_is_literal() {
    // Same rule as `escape_nonspecifier_percent` at write time. Since #61
    // `%j` starts a specifier, and a padding modifier before a name doesn't.
    assert_eq!(
        FolderTemplate::parse("100% Coffee/%%Y/%%j/%-a", None).segments,
        vec![
            Segment::Literal("100% Coffee".to_string()),
            Segment::Literal("%Y".to_string()),
            Segment::Literal("%j".to_string()),
            Segment::Literal("%-a".to_string()),
        ]
    );
}

#[test]
fn a_module_path_reads_j_q_and_the_padding_forms_as_the_writer_does() {
    assert!(matches("Log/%j", 1, "343"));
    assert!(!matches("Log/%j", 1, "Beans"));
    assert!(!matches("Log/%j", 1, "34"));
    assert!(matches("Log/Q%q", 1, "Q4"));
    assert!(matches("Log/%-d", 1, "9"));
    assert!(matches("Log/%-d", 1, "10"));
    assert!(!matches("Log/%-d", 1, "Beans"));
    assert!(matches("Log/%_d", 1, " 9"));
    assert!(matches("Log/%0e", 1, "09"));
    assert!(!matches("Log/%0e", 1, " 9"));
}

#[test]
fn modifier_specifiers_match_anything() {
    assert!(matches("tz/%:z", 1, "+09:00"));
    assert!(matches("t/%S%.3f", 1, "07.123"));
}

// ── `{{date}}` and `{{time}}` match their own shapes (#57) ───────────────────

/// Parse `folder` with `date_format` and test `name` at `depth`.
fn matches_with(folder: &str, date_format: &str, depth: usize, name: &str) -> bool {
    FolderTemplate::parse(folder, Some(date_format)).segments[depth].matches(name)
}

#[test]
fn a_date_folder_takes_the_default_date_shape() {
    assert!(matches("Journal/{{date}}", 1, "20261209"));
    assert!(!matches("Journal/{{date}}", 1, "archive"));
    assert!(!matches("Journal/{{date}}", 1, "2026-12-09"));
}

#[test]
fn a_date_folder_takes_the_vault_date_format() {
    assert!(matches_with(
        "Journal/{{date}}",
        "%Y-%m-%d",
        1,
        "2026-12-09"
    ));
    assert!(!matches_with("Journal/{{date}}", "%Y-%m-%d", 1, "20261209"));
    assert!(!matches_with("Journal/{{date}}", "%Y-%m-%d", 1, "archive"));
}

#[test]
fn a_date_format_with_slashes_spans_folder_levels() {
    let t = FolderTemplate::parse("Journal/{{date}}", Some("%Y/%m/%d"));
    assert_eq!(t.segments.len(), 4);
    assert!(t.segments[1].matches("2026"));
    assert!(t.segments[2].matches("12"));
    assert!(t.segments[3].matches("09"));
    assert!(!t.segments[2].matches("archive"));
}

/// The writer turns `\` into `/` after substitution, so a `\` in the path
/// or in the date format starts a folder level too (#62).
#[test]
fn a_backslash_spans_folder_levels_like_a_slash() {
    let slash = FolderTemplate::parse("Log/%Y/x", None);
    for folder in ["Log\\%Y\\x", "Log\\%Y/x", "Log/%Y\\x"] {
        assert_eq!(FolderTemplate::parse(folder, None), slash, "{folder:?}");
    }
    let t = FolderTemplate::parse("Journal/{{date}}", Some("%Y\\%m"));
    assert_eq!(t.segments.len(), 3);
    assert!(t.segments[1].matches("2026"));
    assert!(t.segments[2].matches("12"));
    assert!(!t.segments[1].matches("2026\\12"));
}

#[test]
fn a_date_format_expands_j_and_the_padding_forms() {
    // `date_format` reaches chrono unescaped, and `%-d` and `%j` expand there
    // as they do in the module path.
    let t = FolderTemplate::parse("J/{{date}}", Some("%Y/%-m/%-d"));
    assert!(t.segments[2].matches("1") && t.segments[2].matches("12"));
    assert!(t.segments[3].matches("9") && !t.segments[3].matches("009"));
    assert!(matches_with("J/{{date}}", "%Y-%j", 1, "2026-343"));
    assert!(!matches_with("J/{{date}}", "%Y-%j", 1, "2026-34"));
}

#[test]
fn a_time_folder_takes_hours_and_minutes() {
    assert!(matches("Log/{{time}}", 1, "14:30"));
    assert!(!matches("Log/{{time}}", 1, "notes"));
    assert!(!matches("Log/{{time}}", 1, "1430"));
}

#[test]
fn a_modifier_before_the_wrong_letter_is_literal() {
    // Same as the writer since #54: `%:q` is not a specifier.
    assert_eq!(
        FolderTemplate::parse("Log/%:q/%.3q/%#z", None).segments,
        vec![
            Segment::Literal("Log".to_string()),
            Segment::Literal("%:q".to_string()),
            Segment::Literal("%.3q".to_string()),
            Segment::Literal("%#z".to_string()),
        ]
    );
}

// ── The writer and the matcher read `%` the same way (#57) ───────────────────

/// `%` plus every printable ASCII character, `\` included (the writer turns
/// it into `/`, and so does the matcher), then each padding modifier plus
/// every printable ASCII character (#61), then the multi-character forms from
/// #54, valid and with a wrong last letter.
fn percent_probes() -> Vec<String> {
    let multi = [
        "%:z", "%::z", "%:::z", "%.f", "%.3f", "%.6f", "%.9f", "%3f", "%6f", "%9f", "%:q", "%::q",
        "%:::q", "%.q", "%.3q", "%3q", "%#q", "%#z", "%%%", "100%%",
    ];
    let printable = || (0x20u8..0x7f).map(char::from);
    printable()
        .map(|c| format!("%{c}"))
        .chain(
            ['-', '_', '0']
                .into_iter()
                .flat_map(move |pad| printable().map(move |c| format!("%{pad}{c}"))),
        )
        .chain(multi.iter().map(|s| s.to_string()))
        .collect()
}

/// A few timestamps with one- and two-digit fields, morning and evening, and
/// one with zero nanoseconds, where `%.f` renders nothing.
fn instants() -> Vec<chrono::DateTime<chrono::Local>> {
    use chrono::{Local, TimeZone, Timelike};
    [
        (2026, 1, 5, 3, 4, 5, 123_456_789),
        (2026, 12, 9, 14, 30, 0, 123_456_789),
        (1999, 10, 31, 23, 59, 59, 123_456_789),
        (2026, 6, 1, 8, 0, 7, 0),
    ]
    .into_iter()
    .map(|(y, mo, d, h, mi, s, ns)| {
        let t = Local.with_ymd_and_hms(y, mo, d, h, mi, s).unwrap();
        t.with_nanosecond(ns).unwrap()
    })
    .collect()
}

/// Whether config load takes a create module whose `path` is `path`. A path
/// it refuses never reaches the writer.
fn module_path_loads(path: &str) -> Result<(), String> {
    let toml = format!(
        r#"
[vault]
base_path = "/tmp/vault"

[modules.m]
mode = "create"
path = {}

[[modules.m.fields]]
name = "title"
field_type = "text"
prompt = "Title"
"#,
        toml::Value::String(path.to_string())
    );
    pour::config::Config::from_toml(&toml)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Whether the folder template accepts the folder `rendered`, level by level.
fn accepts(template: &FolderTemplate, rendered: &str) -> bool {
    let levels: Vec<&str> = rendered.split('/').filter(|l| !l.is_empty()).collect();
    levels.len() == template.segments.len()
        && template
            .segments
            .iter()
            .zip(&levels)
            .all(|(seg, level)| seg.matches(level))
}

/// The folder part of what the writer files `folder/n.md` under.
fn written_folder(
    folder: &str,
    date_format: Option<&str>,
    now: chrono::DateTime<chrono::Local>,
) -> String {
    let path = render_path(&format!("{folder}/n.md"), &HashMap::new(), date_format, now)
        .unwrap_or_else(|e| panic!("{folder:?} failed to render: {e}"));
    path.strip_suffix("/n.md").unwrap().to_string()
}

/// Each probe starts a folder level (`Log/%Y`) and sits mid-level
/// (`Log/t%Y`). A path config load refuses (#62) is skipped, and only the
/// fraction specifiers that write a dot folder may be refused.
#[test]
fn the_matcher_accepts_every_folder_the_writer_files_under() {
    let mut refused = Vec::new();
    for probe in percent_probes() {
        for folder in [format!("Log/{probe}"), format!("Log/t{probe}")] {
            if let Err(e) = module_path_loads(&format!("{folder}/n.md")) {
                assert!(e.contains("starts a folder with"), "{folder:?}: {e}");
                refused.push(folder);
                continue;
            }
            let template = FolderTemplate::parse(&folder, None);
            for now in instants() {
                let written = written_folder(&folder, None, now);
                assert!(
                    accepts(&template, &written),
                    "{folder:?} wrote {written:?}, which the matcher rejects"
                );
            }
        }
    }
    assert_eq!(refused, ["Log/%.f", "Log/%.3f", "Log/%.6f", "Log/%.9f"]);
}

#[test]
fn the_matcher_reads_a_percent_as_literal_exactly_when_the_writer_does() {
    for probe in percent_probes() {
        // The writer's output is fixed text when every `%` the escaper hands
        // chrono is half of a `%%`, the literal-percent specifier.
        let escaped = escape_nonspecifier_percent(&probe);
        let writer_fixed = !escaped.replace("%%", "").contains('%');
        let matcher_fixed = FolderTemplate::parse(&probe, None)
            .segments
            .iter()
            .all(|s| matches!(s, Segment::Literal(_)));
        assert_eq!(
            matcher_fixed, writer_fixed,
            "{probe:?}: escaper gave {escaped:?}, matcher literal = {matcher_fixed}"
        );
    }
}

#[test]
fn date_and_time_folders_accept_what_the_writer_files_under() {
    let date_formats = [
        None,
        Some("%Y-%m-%d"),
        Some("%Y/%m/%d"),
        Some("%Y/%-m/%-d"),
        Some("%d.%m.%Y"),
        Some("%Y-%j"),
        Some("%G-W%V"),
        Some("%_d %b"),
        Some("%%Y%m"),
        Some("%Y\\%m"),
    ];
    for date_format in date_formats {
        for folder in ["Journal/{{date}}", "Log/{{date}}/{{time}}", "x/{{date}}-%H"] {
            let template = FolderTemplate::parse(folder, date_format);
            for now in instants() {
                let written = written_folder(folder, date_format, now);
                assert!(
                    accepts(&template, &written),
                    "{folder:?} with {date_format:?} wrote {written:?}, which the matcher rejects"
                );
            }
        }
    }
}
