//! The log reader, and what step 6's prompts are drawn from.

use pour::output::note_edit::{NoteEdits, TableEdit, apply_edits};
use pour::shelf::{Location, find, read_log};
use pour::transport::Transport;
use pour::transport::fs::FsWriter;

use crate::*;

fn read(note: &str) -> Result<pour::shelf::Log, String> {
    read_log(note, template().archive.as_ref().unwrap())
}

fn strings(values: &[&str]) -> Vec<String> {
    values.iter().map(|v| v.to_string()).collect()
}

#[test]
fn reports_rows_the_open_row_and_the_top_level_values() {
    let log = read(LOGGED).unwrap();
    assert_eq!(
        log.rows,
        Some(vec![
            strings(&["2026-04-14", "", "340", "", "", "2026-05-03"]),
            strings(&["2026-08-25", "2026-08-20", "340", "19", "market", ""]),
        ])
    );
    assert!(log.is_open());
    assert_eq!(log.open_row(), log.last_row());
    assert_eq!(log.date.as_deref(), Some("2026-04-14"));
    assert_eq!(
        log.restock,
        [
            ("roast_date".to_string(), Some("2026-08-20".to_string())),
            ("bag_weight_g".to_string(), Some("340".to_string())),
            ("price".to_string(), Some("19".to_string())),
            ("source".to_string(), Some("market".to_string())),
        ]
    );
}

#[test]
fn a_closed_last_row_or_no_rows_is_not_open() {
    for note in [closed(), header_only()] {
        let log = read(&note).unwrap();
        assert!(!log.is_open());
        assert_eq!(log.open_row(), None);
    }
    assert_eq!(read(&header_only()).unwrap().rows, Some(vec![]));
}

#[test]
fn a_note_with_no_log_heading_has_no_rows() {
    let log = read(NO_BODY).unwrap();
    assert_eq!(log.rows, None);
    assert!(!log.is_open());
    assert_eq!(log.date.as_deref(), Some("2026-02-11"));
    assert_eq!(log.restock[2], ("price".to_string(), None));
    assert_eq!(read(NO_DATE).unwrap().date, None);
}

/// [`LOGGED`] with a trailing comment on `date` and on each restock key, one
/// a `#` with no space before it and one inside quotes, which aren't comments.
fn commented() -> String {
    LOGGED
        .replace("date: 2026-04-14\n", "date: 2026-04-14  # first bag\n")
        .replace("roast_date: 2026-08-20\n", "roast_date: 2026-08-20 #\n")
        .replace("bag_weight_g: \"340\"\n", "bag_weight_g: \"340\" # g\n")
        .replace("price: \"19\"\n", "price: \"19 # each\"\n")
        .replace("source: market\n", "source: market#2\t# stall 2\n")
}

#[test]
fn a_trailing_comment_is_not_part_of_the_value() {
    let log = read(&commented()).unwrap();
    assert_eq!(log.date.as_deref(), Some("2026-04-14"));
    assert_eq!(
        log.restock,
        [
            ("roast_date".to_string(), Some("2026-08-20".to_string())),
            ("bag_weight_g".to_string(), Some("340".to_string())),
            ("price".to_string(), Some("19 # each".to_string())),
            ("source".to_string(), Some("market#2".to_string())),
        ]
    );
}

#[test]
fn cells_read_back_as_written() {
    // Written by the rewrite's own escaping, then read back.
    for value in [
        "x | y",
        "[[Porchlight|the blend]]",
        r"a \| b",
        r"ends with \",
        r"\\|",
    ] {
        let edits = NoteEdits {
            frontmatter: Vec::new(),
            table: Some(pour::output::note_edit::TableEdits {
                heading: "## Bags".to_string(),
                columns: template().archive.as_ref().unwrap().header_row(),
                edits: vec![TableEdit::AppendRow(strings(&[
                    value, "", "", "", value, "",
                ]))],
            }),
        };
        let note = apply_edits(&closed(), &edits).unwrap();
        let log = read(&note).unwrap();
        let row = log.last_row().unwrap();
        assert_eq!((row[0].as_str(), row[4].as_str()), (value, value), "{note}");
    }
}

/// Step 3's table refusals: the reader refuses each, with the rewrite's own
/// message.
#[test]
fn refuses_every_table_the_rewrite_refuses() {
    let header = "| added      | roast      | g   | $  | source | removed    |\n";
    let delimiter = "|------------|------------|-----|----|--------|------------|\n";
    let table = format!("{header}{delimiter}");
    let refused = [
        (
            "header mismatch",
            LOGGED.replace("| roast      |", "| roasted    |"),
        ),
        (
            "too few cells",
            LOGGED.replace(OPEN_ROW, "| 2026-08-25 | 2026-08-20 |\n"),
        ),
        (
            "too many cells",
            LOGGED.replace(OPEN_ROW, &OPEN_ROW.replace("market |", "market | x |")),
        ),
        (
            "prose after a row",
            LOGGED.replace(OPEN_ROW, &format!("{OPEN_ROW}text\n")),
        ),
        (
            "indented",
            LOGGED.replace(OPEN_ROW, &format!("  {OPEN_ROW}")),
        ),
        ("heading twice", format!("{LOGGED}\n## Bags\n")),
        (
            "heading, no table",
            LOGGED.replace(&table, "").replace("| 2026", "2026"),
        ),
        ("heading, nothing under it", format!("{NO_BODY}\n## Bags\n")),
        ("no frontmatter", LOGGED.replacen("---\n", "", 1)),
    ];
    let archive = template().archive.unwrap();
    for (what, note) in refused {
        let reader = read(&note).expect_err(&format!("{what}: the reader must refuse"));
        for edit in [
            TableEdit::AppendRow(strings(&["1", "2", "3", "4", "5", "6"])),
            TableEdit::SetCell {
                column: "removed".to_string(),
                value: "1".to_string(),
            },
        ] {
            let edits = NoteEdits {
                frontmatter: Vec::new(),
                table: Some(pour::output::note_edit::TableEdits {
                    heading: archive.heading().to_string(),
                    columns: archive.header_row(),
                    edits: vec![edit],
                }),
            };
            let rewrite = apply_edits(&note, &edits)
                .expect_err(&format!("{what}: the rewrite must refuse"))
                .to_string();
            assert_eq!(reader, rewrite, "{what}");
        }
    }
}

#[test]
fn every_table_the_reader_accepts_the_rewrite_accepts() {
    let archive = template().archive.unwrap();
    for note in [LOGGED.to_string(), closed()] {
        read(&note).unwrap();
        for edit in [
            TableEdit::AppendRow(strings(&["1", "2", "3", "4", "5", "6"])),
            TableEdit::SetCell {
                column: "removed".to_string(),
                value: "1".to_string(),
            },
        ] {
            let edits = NoteEdits {
                frontmatter: Vec::new(),
                table: Some(pour::output::note_edit::TableEdits {
                    heading: archive.heading().to_string(),
                    columns: archive.header_row(),
                    edits: vec![edit],
                }),
            };
            apply_edits(&note, &edits).unwrap();
        }
    }
}

// ─── Prompts ─────────────────────────────────────────────────────────────────

/// Find [`NAME`] in a vault of `before`, over the filesystem.
async fn found(
    before: &[(&str, &str)],
) -> (
    Location,
    Option<String>,
    Option<String>,
    Vec<(String, String)>,
) {
    let root = super::vault(&files(before));
    let transport = Transport::Fs(FsWriter::new(root.path().to_path_buf()));
    let template = template();
    let note = find(&transport, &template, DIR, NAME).await.unwrap();
    let show = |d: Option<chrono::NaiveDate>| d.map(|d| d.to_string());
    (
        note.location,
        show(note.earliest_removal()),
        show(note.earliest_added()),
        note.restock_defaults(),
    )
}

#[tokio::test]
async fn earliest_dates_follow_the_log() {
    let some = |d: &str| Some(d.to_string());
    for (before, location, removal, added) in [
        // On the shelf, open: both bounded by the open row's `added`.
        (
            (SHELF, LOGGED.to_string()),
            Location::Shelf,
            some("2026-08-25"),
            some("2026-08-25"),
        ),
        // Archived with an open row: restock closes nothing, and `removed` is blank.
        (
            (ARCHIVED, LOGGED.to_string()),
            Location::Archive,
            some("2026-08-25"),
            None,
        ),
        // Closed: archive refuses whatever the date, restock is bounded by `removed`.
        ((SHELF, closed()), Location::Shelf, None, some("2026-11-02")),
        (
            (ARCHIVED, closed()),
            Location::Archive,
            None,
            some("2026-11-02"),
        ),
        ((SHELF, header_only()), Location::Shelf, None, None),
        // No log: the seeded row starts at `date`. On the shelf restock closes
        // it, so `date` bounds both. From the archive it stays open.
        (
            (SHELF, NO_BODY.to_string()),
            Location::Shelf,
            some("2026-02-11"),
            some("2026-02-11"),
        ),
        (
            (ARCHIVED, NO_BODY.to_string()),
            Location::Archive,
            some("2026-02-11"),
            None,
        ),
        ((SHELF, NO_DATE.to_string()), Location::Shelf, None, None),
    ] {
        let got = found(&[(before.0, &before.1)]).await;
        assert_eq!(
            (got.0, got.1, got.2),
            (location, removal, added),
            "{}",
            before.0
        );
    }
}

#[tokio::test]
async fn restock_defaults_are_the_current_values_except_dates() {
    let pairs = |p: &[(&str, &str)]| {
        p.iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect::<Vec<_>>()
    };
    let (.., defaults) = found(&[(SHELF, LOGGED)]).await;
    assert_eq!(
        defaults,
        pairs(&[
            ("roast_date", ""),
            ("bag_weight_g", "340"),
            ("price", "19"),
            ("source", "market")
        ])
    );
    let (.., defaults) = found(&[(SHELF, &commented())]).await;
    assert_eq!(
        defaults,
        pairs(&[
            ("roast_date", ""),
            ("bag_weight_g", "340"),
            ("price", "19 # each"),
            ("source", "market#2")
        ])
    );
    let (.., defaults) = found(&[(ARCHIVED, NO_BODY)]).await;
    assert_eq!(
        defaults,
        pairs(&[
            ("roast_date", ""),
            ("bag_weight_g", "300"),
            ("price", ""),
            ("source", "")
        ])
    );
}

/// A bare number, as create and restock write one now, starts restock's prompt
/// at the same value as the quoted form older notes hold.
#[tokio::test]
async fn restock_defaults_read_a_bare_number_as_its_quoted_form() {
    let bare = LOGGED
        .replace("bag_weight_g: \"340\"\n", "bag_weight_g: 340\n")
        .replace("price: \"19\"\n", "price: 19\n");
    let (.., quoted) = found(&[(SHELF, LOGGED)]).await;
    let (.., unquoted) = found(&[(SHELF, &bare)]).await;
    assert_eq!(unquoted, quoted);
    assert_eq!(unquoted[1], ("bag_weight_g".to_string(), "340".to_string()));
    assert_eq!(unquoted[2], ("price".to_string(), "19".to_string()));
}

#[tokio::test]
async fn refuses_before_reading_a_name_that_cannot_be_a_file_or_a_template_with_no_table() {
    use pour::shelf::Refusal;

    let root = super::vault(&files(&[(SHELF, LOGGED)]));
    let obsidian = crate::obsidian::Obsidian::over(root.path(), |_| None);
    let transport = obsidian.transport(root.path());
    let template = template();
    for name in ["", "  ", ".", "..", "../Beans/x", "a/b", "a\\b"] {
        let refused = find(&transport, &template, DIR, name).await.unwrap_err();
        assert!(
            matches!(&refused.reason, Refusal::BadName(n) if n == name),
            "{refused:?}"
        );
    }

    let mut plain = template.clone();
    plain.archive = None;
    let refused = find(&transport, &plain, DIR, NAME).await.unwrap_err();
    assert!(
        matches!(refused.reason, Refusal::NotArchiveEnabled),
        "{refused:?}"
    );
    assert_eq!(obsidian.requests(), []);
}
