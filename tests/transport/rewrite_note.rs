//! `rewrite_note`: several edits in one write, and every other byte left alone.
//!
//! The notes are invented, but shaped like ones Pour will meet: most end at the
//! frontmatter's closing `---`, and none has a log yet.

use pour::output::frontmatter::FrontmatterValue;
use pour::output::note_edit::{NoteEdits, TableEdit, TableEdits};
use pour::transport::fs::FsWriter;
use pour::transport::{RewriteError, Transport};

use crate::obsidian::{CLOSED_PORT, Obsidian, Reply, transport_on};

const PATH: &str = "Beans/El Faro.md";

const COLUMNS: [&str; 6] = [
    "added",
    "roast_date",
    "bag_weight_g",
    "price",
    "source",
    "removed",
];

/// Notes that end at the closing `---`. `roast_date` comes in four formats, or
/// not at all.
const NO_BODY: [&str; 5] = [
    "---\ndate: 2026-02-11\nname: Harbour - El Faro\nroaster: Harbour\nroast_date: 01.28.2026\norigin: Peru\nvarietal: Typica\nprocess: Washed\nroast_level: Medium\nbag_weight_g: \"300\"\n---\n",
    "---\ndate: 2026-03-02\nname: Tall Grass\nroaster: MMXI\nroast_date: 02/09/26\norigin: Kenya\nvarietal: \"62\"\nprocess: Natural\nroast_level: Light\nbag_weight_g: \"250\"\n---\n",
    "---\ndate: 2026-03-21\nname: Harbour - SO Gayo\nroaster: Harbour\nroast_date: 3/7/2026\norigin: Sumatra\nprocess: Honey\nroast_level: Medium-Dark\nbag_weight_g: \"300\"\n---\n",
    "---\ndate: 2026-06-01\nname: fieldnote - Red Door\nroaster: fieldnote\nroast_date: 05/19\norigin: Burundi\nprocess: Washed\nroast_level: Light\nbag_weight_g: \"125\"\n---\n",
    "---\ndate: 2026-06-30\nname: OO - Dos Rios\norigin: Guatemala\nprocess: Washed\nroast_level: Medium\nbag_weight_g: \"250\"\n---\n",
];

/// A one-line body with no newline at the end of it.
const ONE_LINE_BODY: &str = "---\ndate: 2026-04-14\nname: Night Owl - Porchlight\nroaster: \"[[Night Owl]]\"\norigin: Blend\nprocess: Washed\nroast_level: Medium\nbag_weight_g: \"340\"\n---\nthe house blend, bought again whenever it is cheap";

/// A note with a log, laid out as the spec has it. The last row is open.
const LOGGED: &str = "\
---
date: 2026-04-14                  # first received
name: Night Owl - Porchlight
roaster: \"[[Night Owl]]\"
# the two keys below are the current one's
status: shelf
roast_date: 2026-08-20
bag_weight_g: 340
bags: 2
last_added: 2026-08-25
last_removed: 2026-05-03
---

## Bags

Bought on Fridays | never on Mondays.

| added      | roast_date | bag_weight_g | price | source     | removed    |
|------------|------------|--------------|-------|------------|------------|
| 2026-04-14 |            | 340          |       |            | 2026-05-03 |
| 2026-08-25 | 2026-08-20 | 340          | 19    | market     |            |

Text after the table.

## Notes

| added | removed |
|---|---|
| another | table |
";

/// What a note looks like once Templater has filled in its template.
const TEMPLATED: &str = "\
---
date: 2026-09-01
name: Tall Grass
---

# Tall Grass
**Roaster**: [[MMXI]]  |  **Origin**: Kenya

---

## Brew Log

| # | Date | Method | Dose | Water | Ratio | Grind | Temp | Time | Rating | Notes |
|---|------|--------|------|-------|-------|-------|------|------|--------|-------|
| 1 | | | 18g | | | | | | | |

## Tasting Notes


## Notes


";

// ─── Helpers ─────────────────────────────────────────────────────────────────

fn strings(values: &[&str]) -> Vec<String> {
    values.iter().map(|v| v.to_string()).collect()
}

fn text(value: &str) -> FrontmatterValue {
    FrontmatterValue::Text(value.to_string())
}

fn append(cells: &[&str]) -> TableEdit {
    TableEdit::AppendRow(strings(cells))
}

fn set(column: &str, value: &str) -> TableEdit {
    TableEdit::SetCell {
        column: column.to_string(),
        value: value.to_string(),
    }
}

fn seed(rows: &[&[&str]]) -> TableEdit {
    TableEdit::Seed(rows.iter().map(|r| strings(r)).collect())
}

/// Edits to the log, with the usual heading and columns.
fn log(edits: impl Into<Vec<TableEdit>>) -> NoteEdits {
    table("## Bags", &COLUMNS, edits)
}

/// Edits to a log with two columns.
fn pair(edits: impl Into<Vec<TableEdit>>) -> NoteEdits {
    table("## Bags", &["a", "b"], edits)
}

fn table(heading: &str, columns: &[&str], edits: impl Into<Vec<TableEdit>>) -> NoteEdits {
    NoteEdits {
        frontmatter: Vec::new(),
        table: Some(TableEdits {
            heading: heading.to_string(),
            columns: strings(columns),
            edits: edits.into(),
        }),
    }
}

fn keys(frontmatter: &[(&str, FrontmatterValue)]) -> NoteEdits {
    NoteEdits {
        frontmatter: frontmatter
            .iter()
            .map(|(k, v)| (k.to_string(), v.clone()))
            .collect(),
        table: None,
    }
}

fn vault(note: &[u8]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("Beans")).unwrap();
    std::fs::write(dir.path().join(PATH), note).unwrap();
    dir
}

/// Rewrite `note` over both backends, which must agree: either the same bytes,
/// in one write, or the same refusal naming the note, with nothing written.
async fn rewrite(note: impl AsRef<[u8]>, edits: &NoteEdits) -> Result<String, String> {
    let note = note.as_ref();
    let dir = vault(note);
    let on_disk = Transport::Fs(FsWriter::new(dir.path().to_path_buf()))
        .rewrite_note(PATH, edits)
        .await;
    let after = std::fs::read(dir.path().join(PATH)).unwrap();
    let files = std::fs::read_dir(dir.path().join("Beans")).unwrap().count();
    assert_eq!(files, 1, "no temp file may be left behind");

    // This vault folder is empty: the API backend must not write to disk.
    let empty = tempfile::tempdir().unwrap();
    let obsidian = Obsidian::serving(note);
    let over_api = obsidian
        .transport(empty.path())
        .rewrite_note(PATH, edits)
        .await;
    assert_eq!(std::fs::read_dir(empty.path()).unwrap().count(), 0);

    match (on_disk, over_api) {
        (Ok(()), Ok(())) => {
            assert_eq!(obsidian.methods(), ["GET", "PUT"]);
            let put = &obsidian.requests()[1];
            assert_eq!(put.path, "/vault/Beans/El%20Faro.md");
            assert_eq!(put.body, after, "both backends must write the same bytes");
            Ok(String::from_utf8(after).unwrap())
        }
        (Err(RewriteError::Refused(a)), Err(RewriteError::Refused(b))) => {
            assert_eq!(a, b);
            assert!(a.contains(PATH), "the error must name the note: {a}");
            assert_eq!(after, note, "a refusal must write nothing");
            assert_eq!(obsidian.methods(), ["GET"], "a refusal must not PUT");
            Err(a)
        }
        other => panic!("the backends disagree: {other:?}"),
    }
}

/// [`rewrite`], expecting a refusal that mentions `why`.
async fn refused(note: impl AsRef<[u8]>, edits: &NoteEdits, why: &str) {
    let shown = String::from_utf8_lossy(note.as_ref()).into_owned();
    let err = rewrite(note, edits)
        .await
        .expect_err(&format!("must be refused, expecting {why:?}:\n{shown}"));
    assert!(err.contains(why), "expected {why:?}, got {err:?}");
}

/// A note with nothing but a log, whose table is `rows` under an `a | b` header.
fn pair_note(rows: &str) -> String {
    format!("---\nk: v\n---\n## Bags\n| a | b |\n|---|---|\n{rows}")
}

/// Run a rewrite on the note as given and again with CRLF line endings.
async fn rewrites_to(note: &str, edits: &NoteEdits, expected: &str) {
    assert_eq!(rewrite(note, edits).await.unwrap(), expected);
    assert_eq!(
        rewrite(note.replace('\n', "\r\n"), edits).await.unwrap(),
        expected.replace('\n', "\r\n"),
        "with CRLF"
    );
}

// ─── One write ───────────────────────────────────────────────────────────────

#[tokio::test]
async fn closes_one_row_and_appends_the_next_in_one_write() {
    let mut edits = log([
        set("removed", "2026-12-08"),
        append(&["2026-12-08", "2026-12-01", "250", "21", "roastery", ""]),
    ]);
    edits.frontmatter = vec![
        ("roast_date".to_string(), text("2026-12-01")),
        ("bags".to_string(), FrontmatterValue::Number(3.0)),
        ("price".to_string(), FrontmatterValue::Number(21.0)),
    ];

    let expected = LOGGED
        .replace("roast_date: 2026-08-20\n", "roast_date: 2026-12-01\n")
        .replace("bags: 2\n", "bags: 3\n")
        .replace(
            "last_removed: 2026-05-03\n---\n",
            "last_removed: 2026-05-03\nprice: 21\n---\n",
        )
        .replace(
            "| 2026-08-25 | 2026-08-20 | 340          | 19    | market     |            |\n",
            "| 2026-08-25 | 2026-08-20 | 340          | 19    | market     | 2026-12-08 |\n\
             | 2026-12-08 | 2026-12-01 | 250 | 21 | roastery |  |\n",
        );
    rewrites_to(LOGGED, &edits, &expected).await;
}

#[tokio::test]
async fn an_edit_that_cannot_be_applied_undoes_the_ones_before_it() {
    let mut edits = log([set("removed", "2026-12-08"), append(&["too", "few"])]);
    edits.frontmatter = vec![("status".to_string(), text("archived"))];
    refused(LOGGED, &edits, "2 cells").await;
}

#[tokio::test]
async fn frontmatter_keys_can_be_set_without_a_table() {
    for note in [LOGGED, TEMPLATED, ONE_LINE_BODY] {
        let edits = keys(&[("date", text("2026-12-08")), ("new", text("x"))]);
        let after = rewrite(note, &edits).await.unwrap();
        let date = note.lines().nth(1).unwrap();
        let expected =
            note.replacen(date, "date: 2026-12-08", 1)
                .replacen("\n---\n", "\nnew: x\n---\n", 1);
        assert_eq!(after, expected);
    }
}

// ─── Seeding ─────────────────────────────────────────────────────────────────

const SEEDED: &str = "\
## Bags

| added | roast_date | bag_weight_g | price | source | removed |
| --- | --- | --- | --- | --- | --- |
| 2026-04-14 |  | 340 |  |  | 2026-12-08 |";

/// Seed a log, close its only row, and mirror that in the frontmatter.
fn first_archive() -> NoteEdits {
    let mut edits = log([
        seed(&[&["2026-04-14", "", "340", "", "", ""]]),
        set("removed", "2026-12-08"),
    ]);
    edits.frontmatter = vec![("status".to_string(), text("archived"))];
    edits
}

#[tokio::test]
async fn seeds_a_note_that_ends_at_its_frontmatter() {
    for note in NO_BODY {
        let front = note.strip_suffix("---\n").unwrap();
        let expected = format!("{front}status: archived\n---\n\n{SEEDED}\n");
        rewrites_to(note, &first_archive(), &expected).await;

        // The same note, without the newline after its closing `---`.
        let expected = format!("{front}status: archived\n---\n\n{SEEDED}");
        rewrites_to(note.trim_end(), &first_archive(), &expected).await;
    }
}

#[tokio::test]
async fn seeds_after_a_body_with_no_final_newline() {
    let expected = ONE_LINE_BODY.replace("\n---\nthe", "\nstatus: archived\n---\nthe");
    let expected = format!("{expected}\n\n{SEEDED}");
    rewrites_to(ONE_LINE_BODY, &first_archive(), &expected).await;
}

#[tokio::test]
async fn seeds_at_the_end_of_a_templated_body() {
    let expected = TEMPLATED.replacen("\n---\n", "\nstatus: archived\n---\n", 1);
    let expected = format!("{expected}{SEEDED}\n");
    rewrites_to(TEMPLATED, &first_archive(), &expected).await;
}

#[tokio::test]
async fn seeds_then_appends() {
    let edits = pair([seed(&[&["1", "2"]]), append(&["3", "4"])]);
    let expected = "---\nk: v\n---\n\n## Bags\n\n| a | b |\n| --- | --- |\n| 1 | 2 |\n| 3 | 4 |\n";
    rewrites_to("---\nk: v\n---\n", &edits, expected).await;
}

// ─── Table edits ─────────────────────────────────────────────────────────────

#[tokio::test]
async fn appends_to_the_table_under_the_heading_and_no_other() {
    // The log comes first here, so "the last table in the note" is the wrong one.
    let log_section = format!("{SEEDED}\n\n");
    let note = TEMPLATED.replace("# Tall Grass\n", &format!("{log_section}# Tall Grass\n"));
    let row = "| 2026-12-08 | 2026-12-01 | 250 | 21 |  |  |\n";
    let expected = note.replace(SEEDED, &format!("{SEEDED}\n{}", row.trim_end()));

    let edits = log([append(&["2026-12-08", "2026-12-01", "250", "21", "", ""])]);
    rewrites_to(&note, &edits, &expected).await;
}

#[tokio::test]
async fn appends_to_a_table_that_has_no_rows() {
    let note = pair_note("\nafter\n");
    let expected = pair_note("| 1 | 2 |\n\nafter\n");
    rewrites_to(&note, &pair([append(&["1", "2"])]), &expected).await;
}

#[tokio::test]
async fn a_heading_or_a_fence_ends_the_table() {
    for after in ["### More\n", "```\n| no | no |\n```\n"] {
        let note = pair_note(&format!("| 1 | 2 |\n{after}"));
        let expected = pair_note(&format!("| 1 | 2 |\n| 3 | 4 |\n{after}"));
        rewrites_to(&note, &pair([append(&["3", "4"])]), &expected).await;
    }
}

#[tokio::test]
async fn appends_to_a_table_that_ends_the_file_without_a_newline() {
    for (rows, expected) in [("| 1 | 2 |", "| 1 | 2 |\n| 3 | 4 |"), ("", "| 3 | 4 |")] {
        let edits = pair([append(&["3", "4"])]);
        let note = pair_note(rows);
        rewrites_to(note.trim_end(), &edits, &pair_note(expected)).await;
    }
}

#[tokio::test]
async fn sets_a_cell_wherever_it_is_in_the_row() {
    let note = pair_note("| 1 | 2 |\n|old|   two   |  \n");
    for (column, row) in [("a", "| new |   two   |  \n"), ("b", "|old| new |  \n")] {
        let expected = pair_note(&format!("| 1 | 2 |\n{row}"));
        rewrites_to(&note, &pair([set(column, "new")]), &expected).await;
    }
}

#[tokio::test]
async fn cell_values_are_escaped_and_read_back_as_one_cell() {
    for (value, cell) in [
        ("x | y", r"x \| y"),
        ("[[Porchlight|the blend]]", r"[[Porchlight\|the blend]]"),
        ("two\nlines", "two lines"),
        ("two\r\nlines", "two lines"),
        (r"already \| escaped", r"already \\\| escaped"),
        (r"ends with \", r"ends with \"),
        ("  padded  ", "padded"),
    ] {
        // The second edit has to read the first one's row to find its last cell.
        let edits = pair([append(&[value, "2"]), set("b", value)]);
        let expected = pair_note(&format!("| {cell} | {cell} |\n"));
        rewrites_to(&pair_note(""), &edits, &expected).await;
    }
}

#[tokio::test]
async fn a_column_name_with_a_pipe_in_it_matches_its_header() {
    let columns = ["a|b", "c"];
    let edits = table("## Bags", &columns, [seed(&[]), append(&["1", "2"])]);
    let expected = "---\nk: v\n---\n\n## Bags\n\n| a\\|b | c |\n| --- | --- |\n| 1 | 2 |\n";
    rewrites_to("---\nk: v\n---\n", &edits, expected).await;
}

#[tokio::test]
async fn code_fences_are_not_headings_or_tables() {
    // A heading and a table in fences of every kind, before the real ones. The
    // ```` ``` ```` inside each longer fence doesn't close it.
    let fenced = "\
```md
## Bags
| a | b |
|---|---|
| no | no |
```
~~~
```
## Bags
~~~
````
```
## Bags
````
~~struck out, and not a fence~~
";
    let note = format!(
        "---\nk: v\n---\n{fenced}## Bags\n{}\n| a | b |\n|---|---|\n| 1 | 2 |\n",
        fenced
    );
    let expected = format!("{note}| 3 | 4 |\n");
    rewrites_to(&note, &pair([append(&["3", "4"])]), &expected).await;

    // Only fenced ones: there's nothing to append to, and seeding is fine.
    let note = format!("---\nk: v\n---\n{fenced}");
    refused(
        &note,
        &pair([append(&["3", "4"])]),
        "no \"## Bags\" heading",
    )
    .await;
    rewrite(&note, &pair([seed(&[])])).await.unwrap();

    let note = format!("---\nk: v\n---\n## Bags\n{fenced}");
    refused(&note, &pair([append(&["3", "4"])]), "no table").await;
}

// ─── Refusals ────────────────────────────────────────────────────────────────

#[tokio::test]
async fn refuses_a_header_that_does_not_match() {
    for columns in [
        &["a", "c"][..],
        &["b", "a"],
        &["a"],
        &["a", "b", "c"],
        &["A", "b"],
    ] {
        let row = vec!["x"; columns.len()];
        let edits = table("## Bags", columns, [append(&row)]);
        refused(pair_note("| 1 | 2 |\n"), &edits, "columns").await;
    }
}

#[tokio::test]
async fn refuses_a_row_with_the_wrong_number_of_cells() {
    for rows in [
        "| 1 |\n| 3 | 4 |\n",
        "| 1 | 2 | 3 |\n| 3 | 4 |\n",
        "| 3 | 4 |\n| 1 |\n",
        // Markdown makes any line straight after a row part of the table.
        "| 3 | 4 |\ntext\n",
        "| 3 | 4 |\n> a | b |\n",
        // Rows Markdown allows but Pour doesn't edit.
        "1 | 2\n",
        "| 1 | 2\n",
        "| 1 | 2 | 3\n",
        "    | 1 | 2 |\n",
    ] {
        for edit in [append(&["5", "6"]), set("a", "5")] {
            refused(pair_note(rows), &pair([edit]), "isn't a row of 2 cells").await;
        }
    }
    let delimiter = pair_note("").replace("|---|---|", "|---|");
    refused(delimiter, &pair([append(&["5", "6"])]), "isn't a row").await;
}

/// A table indented under a list item belongs to the list, and a row added at
/// column 0 would fall outside it.
#[tokio::test]
async fn refuses_an_indented_table() {
    let note = pair_note("| 1 | 2 |\n");
    let in_a_list = note
        .replace("## Bags\n", "## Bags\n- item\n\n")
        .replace("\n|", "\n  |");
    let one_row = pair_note("| 1 | 2 |\n  | 3 | 4 |\n");
    for note in [in_a_list, one_row] {
        for edit in [append(&["5", "6"]), set("a", "5")] {
            refused(&note, &pair([edit]), "indented").await;
        }
    }
}

#[tokio::test]
async fn refuses_when_there_is_no_heading_or_no_table() {
    for edit in [append(&["1", "2"]), set("a", "1")] {
        let edits = pair([edit]);
        for note in [NO_BODY[0], ONE_LINE_BODY, TEMPLATED] {
            refused(note, &edits, "no \"## Bags\" heading").await;
        }
        for section in [
            "",
            "just text\n",
            "a | in prose\n",
            // The next section's table isn't this one's.
            "\n## Other\n\n| a | b |\n|---|---|\n| 1 | 2 |\n",
            "\n# Other\n\n| a | b |\n|---|---|\n| 1 | 2 |\n",
            // A rule is not a delimiter row.
            "a | b\n---\n",
        ] {
            let note = format!("---\nk: v\n---\n## Bags\n{section}");
            refused(note, &edits, "no table").await;
        }
    }
}

#[tokio::test]
async fn refuses_to_set_a_cell_that_is_not_there() {
    refused(pair_note(""), &pair([set("a", "1")]), "no rows").await;
    refused(
        pair_note("| 1 | 2 |\n"),
        &pair([set("c", "1")]),
        "no \"c\" column",
    )
    .await;
}

#[tokio::test]
async fn refuses_to_seed_a_second_log() {
    refused(LOGGED, &log([seed(&[])]), "already").await;
    // Even when the section is empty.
    refused("---\nk: v\n---\n## Bags\n", &pair([seed(&[])]), "already").await;
}

#[tokio::test]
async fn refuses_to_seed_inside_an_unclosed_fence() {
    let note = format!("{ONE_LINE_BODY}\n```\ncode\n");
    refused(note, &log([seed(&[])]), "fence").await;
}

#[tokio::test]
async fn refuses_a_heading_that_is_there_twice() {
    let note = format!("{}\n## Bags\n", pair_note("| 1 | 2 |\n"));
    for edit in [append(&["3", "4"]), set("a", "3"), seed(&[])] {
        refused(&note, &pair([edit]), "more than one").await;
    }
}

#[tokio::test]
async fn refuses_a_note_without_frontmatter() {
    for note in [
        "",
        "## Bags\n| a | b |\n|---|---|\n| 1 | 2 |\n",
        "---\nnever: closed\n",
        "\n---\nlate: yes\n---\n",
    ] {
        refused(note, &pair([append(&["3", "4"])]), "frontmatter").await;
        refused(note, &keys(&[("k", text("v"))]), "frontmatter").await;
    }
}

#[tokio::test]
async fn refuses_a_note_that_is_not_utf8() {
    let mut note = pair_note("| 1 | 2 |\n").into_bytes();
    note.push(0xFF);
    refused(&note, &pair([append(&["3", "4"])]), "UTF-8").await;
}

#[tokio::test]
async fn refuses_a_frontmatter_value_that_spans_lines() {
    for value in [
        "|\n  block\n  scalar",
        "\n  - a\n  - b",
        "\n- a\n- b",
        "a plain value that\n  wraps",
        "a plain value that\n\n  wraps after a blank line",
        "[a,\n  b]",
        "[a,\nb: c]",
        "\"a quoted value\n  that wraps\"",
    ] {
        let note = format!("---\nstatus: {value}\nother: x\n---\n");
        refused(note, &keys(&[("status", text("archived"))]), "multi-line").await;
    }
}

// ─── Filesystem guard ────────────────────────────────────────────────────────

#[test]
fn a_write_after_the_first_stat_is_a_conflict() {
    let dir = vault(LOGGED.as_bytes());
    let path = dir.path().join(PATH);
    let baseline = std::fs::metadata(&path).unwrap().modified().unwrap();

    // Still a note the edit fits, so only the guard can stop it.
    let theirs = LOGGED.replace("market", "theirs");
    std::fs::write(&path, &theirs).unwrap();
    let file = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
    file.set_modified(baseline + std::time::Duration::from_secs(5))
        .unwrap();
    drop(file);

    let err = FsWriter::new(dir.path().to_path_buf())
        .rewrite_note_since(PATH, baseline, &log([set("removed", "2026-12-08")]))
        .unwrap_err();

    assert!(matches!(err, RewriteError::Conflict(_)), "got {err:?}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), theirs);
    let files = std::fs::read_dir(path.parent().unwrap()).unwrap().count();
    assert_eq!(files, 1, "no temp file may be left behind");
}

#[cfg(unix)]
#[tokio::test]
async fn a_symlinked_note_stays_a_symlink() {
    let dir = vault(NO_BODY[0].as_bytes());
    let link = dir.path().join("link.md");
    std::os::unix::fs::symlink(PATH, &link).unwrap();

    Transport::Fs(FsWriter::new(dir.path().to_path_buf()))
        .rewrite_note("link.md", &keys(&[("origin", text("Chile"))]))
        .await
        .unwrap();

    assert!(std::fs::symlink_metadata(&link).unwrap().is_symlink());
    assert_eq!(
        std::fs::read_to_string(dir.path().join(PATH)).unwrap(),
        NO_BODY[0].replace("origin: Peru", "origin: Chile")
    );
}

#[tokio::test]
async fn a_missing_note_is_not_created() {
    let dir = tempfile::tempdir().unwrap();
    let err = Transport::Fs(FsWriter::new(dir.path().to_path_buf()))
        .rewrite_note(PATH, &keys(&[("k", text("v"))]))
        .await
        .unwrap_err();
    assert!(matches!(err, RewriteError::NotFound(_)), "got {err:?}");
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
}

// ─── API failures ────────────────────────────────────────────────────────────

/// Rewrite over the API with a stand-in that answers the GET with a good note
/// and the PUT with `put`.
async fn put_fails(put: fn() -> Reply) -> RewriteError {
    let obsidian = Obsidian::start(move |request| match request.method.as_str() {
        "GET" => Reply::Ok(LOGGED.into()),
        _ => put(),
    });
    let dir = tempfile::tempdir().unwrap();
    let err = obsidian
        .transport(dir.path())
        .rewrite_note(PATH, &log([set("removed", "2026-12-08")]))
        .await
        .unwrap_err();
    assert_eq!(obsidian.methods(), ["GET", "PUT"], "a PUT is never retried");
    err
}

#[tokio::test]
async fn an_unconfirmed_put_may_have_been_written() {
    for put in [|| Reply::Drop, || Reply::Status(500)] {
        let err = put_fails(put).await;
        assert!(matches!(err, RewriteError::MaybeWritten(_)), "got {err:?}");
        assert!(err.to_string().contains("may have been written"));
    }
}

/// Takes as long as `ApiClient`'s five-second timeout.
#[tokio::test]
async fn a_put_that_times_out_may_have_been_written() {
    let err = put_fails(|| Reply::Hang).await;
    assert!(matches!(err, RewriteError::MaybeWritten(_)), "got {err:?}");
}

#[tokio::test]
async fn a_put_that_obsidian_turns_away_was_not_written() {
    let err = put_fails(|| Reply::Status(400)).await;
    assert!(matches!(err, RewriteError::Other(_)), "got {err:?}");
    assert!(err.to_string().contains("nothing written"));
}

#[tokio::test]
async fn a_put_that_never_connects_was_not_written() {
    let obsidian = Obsidian::start(|_| Reply::OkThenGone(LOGGED.into()));
    let dir = tempfile::tempdir().unwrap();
    let err = obsidian
        .transport(dir.path())
        .rewrite_note(PATH, &log([set("removed", "2026-12-08")]))
        .await
        .unwrap_err();
    assert!(matches!(err, RewriteError::Other(_)), "got {err:?}");
}

#[tokio::test]
async fn there_is_no_put_after_a_failed_get() {
    for status in [404, 500] {
        let obsidian = Obsidian::start(move |request| match request.method.as_str() {
            "GET" => Reply::Status(status),
            _ => Reply::Status(204),
        });
        // A copy on disk, to show it isn't used instead.
        let dir = vault(LOGGED.as_bytes());
        let err = obsidian
            .transport(dir.path())
            .rewrite_note(PATH, &log([set("removed", "2026-12-08")]))
            .await
            .unwrap_err();
        match status {
            404 => assert!(matches!(err, RewriteError::NotFound(_)), "got {err:?}"),
            _ => assert!(matches!(err, RewriteError::Other(_)), "got {err:?}"),
        }
        assert_eq!(obsidian.methods(), ["GET"]);
        let on_disk = std::fs::read_to_string(dir.path().join(PATH)).unwrap();
        assert_eq!(on_disk, LOGGED);
    }
}

#[tokio::test]
async fn an_unreachable_obsidian_writes_nothing() {
    let dir = vault(LOGGED.as_bytes());
    let err = transport_on(CLOSED_PORT, dir.path())
        .rewrite_note(PATH, &log([set("removed", "2026-12-08")]))
        .await
        .unwrap_err();
    assert!(matches!(err, RewriteError::Other(_)), "got {err:?}");
    let on_disk = std::fs::read_to_string(dir.path().join(PATH)).unwrap();
    assert_eq!(on_disk, LOGGED);
}

#[tokio::test]
async fn a_path_outside_the_vault_is_never_sent() {
    let dir = tempfile::tempdir().unwrap();
    let obsidian = Obsidian::serving(LOGGED);
    for transport in [
        obsidian.transport(dir.path()),
        Transport::Fs(FsWriter::new(dir.path().to_path_buf())),
    ] {
        let err = transport
            .rewrite_note("../commands/x", &keys(&[("k", text("v"))]))
            .await
            .unwrap_err();
        assert!(matches!(err, RewriteError::Other(_)), "got {err:?}");
    }
    assert_eq!(obsidian.requests(), []);
}
