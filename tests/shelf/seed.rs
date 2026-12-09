//! A note created through an archive-enabled template starts with its log
//! (spec §6.4), in the shape archive and restock read and write.

use pour::autocreate::{build_templated_note_content, new_note_content};
use pour::output::note_edit::{NoteEdits, TableEdit, TableEdits};
use pour::shelf::{Location, archive, find, restock};

use super::*;

/// [`LABELLED`], with a `default` on `bag_weight_g`.
fn template_with_default() -> TemplateConfig {
    let toml = config(DIR, LABELLED).replace(
        "prompt = \"Weight\"\n",
        "prompt = \"Weight\"\ndefault = \"340\"\n",
    );
    template_from(&toml)
}

/// What the sub-form collects: `bag_weight_g` left to its default, `price`
/// empty with no default, and a `|` in `source`.
fn submitted() -> HashMap<String, String> {
    values(&[
        ("roaster", "[[Night Owl]]"),
        ("roast_date", " 2026-11-20 "),
        ("price", ""),
        ("source", "Stall | 4"),
    ])
}

fn created(date: &str) -> String {
    new_note_content(&template_with_default(), NAME, &submitted(), date).unwrap()
}

/// From the log heading to the end.
fn log_of(note: &str) -> &str {
    &note[note.find("## Bags").expect("a log heading")..]
}

#[test]
fn a_created_note_starts_with_its_log() {
    assert_eq!(
        created("2026-12-01"),
        "\
---
date: 2026-12-01
name: Night Owl - Porchlight
roaster: \"[[Night Owl]]\"
roast_date: 2026-11-20
bag_weight_g: \"340\"
source: \"Stall | 4\"
status: shelf
bags: 1
last_added: 2026-12-01
---

## Bags

| added | roast | g | $ | source | removed |
| --- | --- | --- | --- | --- | --- |
| 2026-12-01 | 2026-11-20 | 340 |  | Stall \\| 4 |  |
"
    );
}

#[test]
fn every_default_names_the_keys_and_heading() {
    // `DEFAULTS` restocks `price` only, under `## Log`, with `stocked`.
    let template = template_from(&config(DIR, DEFAULTS));
    let note = new_note_content(&template, NAME, &values(&[("price", "19")]), "2026-12-01");
    assert_eq!(
        note.unwrap(),
        "---\ndate: 2026-12-01\nname: Night Owl - Porchlight\nprice: \"19\"\nstatus: shelf\nstocked: 1\nlast_added: 2026-12-01\n---\n\n## Log\n\n| added | price | removed |\n| --- | --- | --- |\n| 2026-12-01 | 19 |  |\n"
    );
}

#[tokio::test]
async fn the_log_is_the_table_the_seed_edit_writes() {
    // The same note without a log, given row 1 through `rewrite_note`.
    let template = template_with_default();
    let bare = build_templated_note_content(&template, NAME, &submitted(), "2026-12-01");
    let row = ["2026-12-01", "2026-11-20", "340", "", "Stall | 4", ""];
    let edits = NoteEdits {
        frontmatter: Vec::new(),
        table: Some(TableEdits {
            heading: "## Bags".to_string(),
            columns: template.archive.as_ref().unwrap().header_row(),
            edits: vec![TableEdit::Seed(vec![
                row.iter().map(|c| c.to_string()).collect(),
            ])],
        }),
    };
    let run = on_both(&files(&[(SHELF, &bare)]), async |t: &Transport| {
        t.rewrite_note(SHELF, &edits).await
    })
    .await;
    assert_ok(&run);
    let lines = |note: &str| log_of(note).lines().map(str::to_string).collect::<Vec<_>>();
    assert_eq!(lines(&created("2026-12-01")), lines(&run.after[SHELF]));
}

#[tokio::test]
async fn find_reads_a_created_note_as_on_the_shelf_with_one_open_row() {
    let template = template_with_default();
    let run = on_both(&files(&[(SHELF, &created("2026-12-01"))]), async |t| {
        let note = find(t, &template, DIR, NAME).await.unwrap();
        (note.location, note.log.clone(), note.restock_defaults())
    })
    .await;
    for (location, log, defaults) in run.results() {
        assert_eq!(*location, Location::Shelf);
        assert_eq!(log.rows.as_ref().map(Vec::len), Some(1));
        assert!(log.is_open());
        // The values the note got, with the date field blank.
        let expected: Vec<(String, String)> = [
            ("roast_date", ""),
            ("bag_weight_g", "340"),
            ("price", ""),
            ("source", "Stall | 4"),
        ]
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
        assert_eq!(defaults, &expected);
    }
}

#[tokio::test]
async fn archive_closes_the_created_row_without_seeding_another() {
    let template = template_with_default();
    let run = on_both(&files(&[(SHELF, &created("2026-12-01"))]), async |t| {
        archive(t, &template, DIR, NAME, "2026-12-05", today()).await
    })
    .await;
    assert_ok(&run);
    assert!(!run.after.contains_key(SHELF));
    let note = &run.after[ARCHIVED];
    assert_eq!(note.matches("## Bags").count(), 1, "{note}");
    assert_eq!(
        log_of(note),
        "## Bags\n\n| added | roast | g | $ | source | removed |\n| --- | --- | --- | --- | --- | --- |\n| 2026-12-01 | 2026-11-20 | 340 |  | Stall \\| 4 | 2026-12-05 |\n"
    );
    assert!(note.contains("\nstatus: archived\nbags: 1\n"), "{note}");
    assert!(note.contains("\nlast_removed: 2026-12-05\n"), "{note}");
}

#[tokio::test]
async fn restock_closes_the_created_row_on_the_new_added_date() {
    let template = template_with_default();
    let bag = values(&[
        ("roast_date", "2026-12-02"),
        ("bag_weight_g", "250"),
        ("price", "21"),
        ("source", "Stall | 4"),
    ]);
    let run = on_both(&files(&[(SHELF, &created("2026-12-01"))]), async |t| {
        restock(t, &template, DIR, NAME, "2026-12-05", &bag, today()).await
    })
    .await;
    assert_ok(&run);
    let note = &run.after[SHELF];
    assert_eq!(note.matches("## Bags").count(), 1, "{note}");
    assert_eq!(
        log_of(note),
        "## Bags\n\n| added | roast | g | $ | source | removed |\n| --- | --- | --- | --- | --- | --- |\n| 2026-12-01 | 2026-11-20 | 340 |  | Stall \\| 4 | 2026-12-05 |\n| 2026-12-05 | 2026-12-02 | 250 | 21 | Stall \\| 4 |  |\n"
    );
    assert!(
        note.contains("\nstatus: shelf\nbags: 2\nlast_added: 2026-12-05\n"),
        "{note}"
    );
}
