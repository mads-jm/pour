//! Restock (§6.2): from the archive, on the shelf, and on a note with no log.

use std::collections::HashMap;
use std::path::Path;

use pour::autocreate::build_templated_note_content;
use pour::shelf::{DateRefusal, Refusal, RestockError, read_log, restock};
use pour::transport::{MoveError, RewriteError};

use crate::obsidian::{Reply, Request};
use crate::*;

/// The new bag every test restocks unless it says otherwise.
fn new_bag() -> HashMap<String, String> {
    values(&[
        ("roast_date", "2026-11-20"),
        ("bag_weight_g", "250"),
        ("price", "21"),
        ("source", "web"),
    ])
}

/// The row [`new_bag`] adds on 2026-12-01.
const NEW_ROW: &str = "| 2026-12-01 | 2026-11-20 | 250 | 21 | web |  |";

async fn restock_on(
    before: &Files,
    added: &str,
    values: &HashMap<String, String>,
) -> Run<Result<(), RestockError>> {
    let template = template();
    on_both(before, async |t| {
        restock(t, &template, DIR, NAME, added, values, today()).await
    })
    .await
}

/// [`LOGGED`]'s keys after restocking [`new_bag`] on 2026-12-01 with `rows`
/// rows in the log. The `number` keys were quoted, and come back bare.
fn restocked_keys(note: &str, rows: usize) -> String {
    note.replace("status: archived\n", "status: shelf\n")
        .replace("roast_date: 2026-08-20\n", "roast_date: 2026-11-20\n")
        .replace("bag_weight_g: \"340\"\n", "bag_weight_g: 250\n")
        .replace("price: \"19\"\n", "price: 21\n")
        .replace("source: market\n", "source: web\n")
        .replace("bags: 5\n", &format!("bags: {rows}\n"))
        .replace("last_added: 2026-08-25\n", "last_added: 2026-12-01\n")
}

// ─── From the archive ────────────────────────────────────────────────────────

#[tokio::test]
async fn from_the_archive_moves_the_note_back_and_appends_a_row() {
    let note = closed().replace("status: shelf\n", "status: archived\n");
    let run = restock_on(&files(&[(ARCHIVED, &note)]), "2026-12-01", &new_bag()).await;
    assert_ok(&run);

    let closed_row = "| 2026-08-25 | 2026-08-20 | 340 | 19 | market | 2026-11-02 |\n";
    let expected =
        restocked_keys(&note, 3).replace(closed_row, &format!("{closed_row}{NEW_ROW}\n"));
    assert_eq!(
        run.after,
        files(&[(SHELF, &expected), ("Beans/archive", "<folder>")])
    );
}

#[tokio::test]
async fn from_the_archive_an_open_last_row_stays_open() {
    // Moved into the archive by hand, so nobody closed the row.
    let run = restock_on(&files(&[(ARCHIVED, LOGGED)]), "2026-12-01", &new_bag()).await;
    assert_ok(&run);

    let expected = restocked_keys(LOGGED, 3).replace(OPEN_ROW, &format!("{OPEN_ROW}{NEW_ROW}\n"));
    assert_eq!(
        run.after,
        files(&[(SHELF, &expected), ("Beans/archive", "<folder>")])
    );
}

// ─── On the shelf ────────────────────────────────────────────────────────────

#[tokio::test]
async fn on_the_shelf_closes_the_open_row_on_the_new_added_date() {
    let run = restock_on(&files(&[(SHELF, LOGGED)]), "2026-12-01", &new_bag()).await;
    assert_ok(&run);

    // A bag was closed, so `last_removed` moves to the date it closed on.
    let closed_row = "| 2026-08-25 | 2026-08-20 | 340 | 19 | market | 2026-12-01 |\n";
    let expected = restocked_keys(LOGGED, 3)
        .replace("last_removed: 2026-05-03\n", "last_removed: 2026-12-01\n")
        .replace(OPEN_ROW, &format!("{closed_row}{NEW_ROW}\n"));
    assert_eq!(run.after, files(&[(SHELF, &expected)]));
}

#[tokio::test]
async fn on_the_shelf_with_no_open_row_closes_nothing() {
    let closed_row = "| 2026-08-25 | 2026-08-20 | 340 | 19 | market | 2026-11-02 |\n";
    let run = restock_on(&files(&[(SHELF, &closed())]), "2026-12-01", &new_bag()).await;
    assert_ok(&run);
    let expected =
        restocked_keys(&closed(), 3).replace(closed_row, &format!("{closed_row}{NEW_ROW}\n"));
    assert_eq!(run.after, files(&[(SHELF, &expected)]));

    let delimiter = "|------------|------------|-----|----|--------|------------|\n";
    let run = restock_on(&files(&[(SHELF, &header_only())]), "2026-12-01", &new_bag()).await;
    assert_ok(&run);
    let expected =
        restocked_keys(&header_only(), 1).replace(delimiter, &format!("{delimiter}{NEW_ROW}\n"));
    assert_eq!(run.after, files(&[(SHELF, &expected)]));
}

// ─── Lazy seed ───────────────────────────────────────────────────────────────

/// [`NO_BODY`] after restocking [`new_bag`] on 2026-12-01, with `extra_keys`
/// after the others and the seeded row 1 closed on `removed`.
fn seeded_from_no_body(extra_keys: &str, removed: &str) -> String {
    let front = NO_BODY
        .strip_suffix("---\n")
        .unwrap()
        .replace("roast_date: 01.28.2026\n", "roast_date: 2026-11-20\n")
        .replace("bag_weight_g: \"300\"\n", "bag_weight_g: 250\n");
    let keys = "price: 21\nsource: web\nstatus: shelf\nbags: 2\nlast_added: 2026-12-01\n";
    let row_one = format!("| 2026-02-11 | 01.28.2026 | 300 |  |  | {removed} |");
    let log = seeded(&[&row_one, NEW_ROW]);
    format!("{front}{keys}{extra_keys}---\n\n{log}\n")
}

#[tokio::test]
async fn a_note_with_no_log_gets_the_old_bag_as_row_one() {
    // From the archive, Pour doesn't know when the old bag ran out.
    let run = restock_on(&files(&[(ARCHIVED, NO_BODY)]), "2026-12-01", &new_bag()).await;
    assert_ok(&run);
    assert_eq!(run.after[SHELF], seeded_from_no_body("", ""));
}

#[tokio::test]
async fn on_the_shelf_a_note_with_no_log_gets_the_old_bag_closed_as_row_one() {
    // The old bag is the one on the shelf, so it closes as an open row would.
    let run = restock_on(&files(&[(SHELF, NO_BODY)]), "2026-12-01", &new_bag()).await;
    assert_ok(&run);
    let expected = seeded_from_no_body("last_removed: 2026-12-01\n", "2026-12-01");
    assert_eq!(run.after, files(&[(SHELF, &expected)]));
}

#[tokio::test]
async fn on_the_shelf_a_note_with_no_log_ends_as_one_with_an_open_row_does() {
    // The same bag, logged and unlogged, restocked on the same day.
    let note = "---\ndate: 2026-02-11\nroast_date: 2026-01-28\nbag_weight_g: \"300\"\nprice: \"16\"\nsource: market\n---\n";
    let logged = format!(
        "{}status: shelf\nbags: 1\nlast_added: 2026-02-11\n---\n\n{}\n",
        note.strip_suffix("---\n").unwrap(),
        seeded(&["| 2026-02-11 | 2026-01-28 | 300 | 16 | market |  |"]),
    );
    let unlogged = restock_on(&files(&[(SHELF, note)]), "2026-12-01", &new_bag()).await;
    let logged = restock_on(&files(&[(SHELF, &logged)]), "2026-12-01", &new_bag()).await;
    assert_ok(&unlogged);
    assert_ok(&logged);
    assert_eq!(unlogged.after, logged.after);
}

// ─── The added date ──────────────────────────────────────────────────────────

fn date_refused(is: impl Fn(&DateRefusal) -> bool) -> impl Fn(&Refusal) -> bool {
    move |reason| matches!(reason, Refusal::Date(why) if is(why))
}

fn too_early(earliest: &str) -> impl Fn(&Refusal) -> bool {
    let earliest = earliest.parse().unwrap();
    date_refused(
        move |why| matches!(why, DateRefusal::TooEarly { earliest: e, .. } if *e == earliest),
    )
}

#[tokio::test]
async fn refuses_an_added_date_that_is_not_yyyy_mm_dd_or_is_after_today() {
    for (from, note) in [(SHELF, LOGGED), (ARCHIVED, LOGGED)] {
        for added in ["", "12/01/2026", "2026-02-30"] {
            let run = restock_on(&files(&[(from, note)]), added, &new_bag()).await;
            assert_refused(
                &run,
                date_refused(|why| matches!(why, DateRefusal::NotIso(_))),
            );
        }
        let run = restock_on(&files(&[(from, note)]), "2026-12-10", &new_bag()).await;
        assert_refused(
            &run,
            date_refused(|why| matches!(why, DateRefusal::InFuture { .. })),
        );
    }
}

#[tokio::test]
async fn closing_a_row_bounds_added_by_that_rows_added() {
    let run = restock_on(&files(&[(SHELF, LOGGED)]), "2026-08-24", &new_bag()).await;
    assert_refused(&run, too_early("2026-08-25"));
    assert_ok(&restock_on(&files(&[(SHELF, LOGGED)]), "2026-08-25", &new_bag()).await);
}

#[tokio::test]
async fn closing_nothing_bounds_added_by_the_last_rows_removed() {
    for from in [ARCHIVED, SHELF] {
        let run = restock_on(&files(&[(from, &closed())]), "2026-11-01", &new_bag()).await;
        assert_refused(&run, too_early("2026-11-02"));
        assert_ok(&restock_on(&files(&[(from, &closed())]), "2026-11-02", &new_bag()).await);
    }
}

#[tokio::test]
async fn a_blank_removed_sets_no_bound() {
    // The archived note's last row is open, and the row seeded from the
    // archive keeps a blank `removed`. The date is long before anything in
    // either note.
    for (from, note) in [(ARCHIVED, LOGGED), (ARCHIVED, NO_BODY)] {
        assert_ok(&restock_on(&files(&[(from, note)]), "2000-01-01", &new_bag()).await);
    }
}

#[tokio::test]
async fn on_the_shelf_with_no_log_added_is_bounded_by_the_date_key() {
    // Row 1 is seeded from `date` and closed on `added`, so `added` can't
    // come first.
    let run = restock_on(&files(&[(SHELF, NO_BODY)]), "2026-02-10", &new_bag()).await;
    assert_refused(&run, too_early("2026-02-11"));
    assert_ok(&restock_on(&files(&[(SHELF, NO_BODY)]), "2026-02-11", &new_bag()).await);

    // No `date`, or a commented one that still reads as a date.
    assert_ok(&restock_on(&files(&[(SHELF, NO_DATE)]), "2000-01-01", &new_bag()).await);
    let commented = NO_BODY.replace("date: 2026-02-11\n", "date: 2026-02-11  # first bag\n");
    let run = restock_on(&files(&[(SHELF, &commented)]), "2026-02-10", &new_bag()).await;
    assert_refused(&run, too_early("2026-02-11"));
}

// ─── Restock values ──────────────────────────────────────────────────────────

#[tokio::test]
async fn refuses_a_value_its_field_format_refuses() {
    for from in [SHELF, ARCHIVED] {
        let mut bag = new_bag();
        bag.insert("roast_date".to_string(), "11/20/2026".to_string());
        let run = restock_on(&files(&[(from, LOGGED)]), "2026-12-01", &bag).await;
        assert_refused(
            &run,
            |r| matches!(r, Refusal::InvalidValue { field, .. } if field == "roast_date"),
        );
        let message = run.fs.unwrap_err().to_string();
        assert!(
            message.contains("Roast date: enter a date as YYYY-MM-DD"),
            "{message}"
        );
    }
}

#[tokio::test]
async fn values_are_written_as_create_writes_them() {
    let template = template();
    let bag = values(&[
        ("roast_date", " 2026-11-20 "),
        ("bag_weight_g", "250"),
        ("price", "21.50"),
        ("source", "Shop: \"web\" #2"),
    ]);
    let run = restock_on(&files(&[(SHELF, LOGGED)]), "2026-12-01", &bag).await;
    assert_ok(&run);
    let created = build_templated_note_content(&template, NAME, &bag, "2026-12-01");
    for field in ["roast_date", "bag_weight_g", "price", "source"] {
        let line = |note: &str| {
            note.lines()
                .find(|l| l.starts_with(&format!("{field}:")))
                .unwrap()
                .to_string()
        };
        assert_eq!(line(&run.after[SHELF]), line(&created), "{field}");
    }
    assert!(
        run.after[SHELF]
            .contains("| 2026-12-01 | 2026-11-20 | 250 | 21.50 | Shop: \"web\" #2 |  |\n")
    );
}

/// A key line of `note`.
fn key_line<'a>(note: &'a str, key: &str) -> &'a str {
    note.lines()
        .find(|l| l.starts_with(&format!("{key}:")))
        .unwrap_or_else(|| panic!("no {key} in:\n{note}"))
}

#[tokio::test]
async fn a_hand_written_bare_number_comes_back_bare() {
    let note = LOGGED.replace("price: \"19\"\n", "price: 19\n");
    for from in [SHELF, ARCHIVED] {
        let run = restock_on(&files(&[(from, &note)]), "2026-12-01", &new_bag()).await;
        assert_ok(&run);
        assert_eq!(key_line(&run.after[SHELF], "price"), "price: 21", "{from}");
    }
}

#[tokio::test]
async fn a_number_is_normalized_in_its_key_and_kept_as_typed_in_its_cell() {
    let bag = values(&[
        ("roast_date", "2026-11-20"),
        ("bag_weight_g", "1e3"),
        ("price", "18.0"),
        ("source", "web"),
    ]);
    let run = restock_on(&files(&[(SHELF, LOGGED)]), "2026-12-01", &bag).await;
    assert_ok(&run);
    let after = &run.after[SHELF];
    assert_eq!(key_line(after, "bag_weight_g"), "bag_weight_g: 1000");
    assert_eq!(key_line(after, "price"), "price: 18");
    assert!(
        after.contains("| 2026-12-01 | 2026-11-20 | 1e3 | 18.0 | web |  |\n"),
        "{after}"
    );
}

#[tokio::test]
async fn a_text_field_that_looks_like_a_number_or_boolean_stays_quoted() {
    for source in ["62", "true"] {
        let mut bag = new_bag();
        bag.insert("source".to_string(), source.to_string());
        let run = restock_on(&files(&[(SHELF, LOGGED)]), "2026-12-01", &bag).await;
        assert_ok(&run);
        let after = &run.after[SHELF];
        assert_eq!(key_line(after, "source"), format!("source: \"{source}\""));
        assert!(
            after.contains(&format!("| 21 | {source} |  |\n")),
            "{after}"
        );
    }
}

#[tokio::test]
async fn a_number_that_does_not_parse_is_written_as_text_as_before() {
    // No submit check on a template `number`, so this reaches the writer. It
    // is a plain YAML string, which the writer leaves unquoted, while `inf`
    // reads as a string to YAML and keeps its quotes.
    for (typed, written) in [
        ("about 250", "about 250"),
        ("1-2", "1-2"),
        ("inf", "\"inf\""),
    ] {
        let mut bag = new_bag();
        bag.insert("bag_weight_g".to_string(), typed.to_string());
        let run = restock_on(&files(&[(SHELF, LOGGED)]), "2026-12-01", &bag).await;
        assert_ok(&run);
        let after = &run.after[SHELF];
        assert_eq!(
            key_line(after, "bag_weight_g"),
            format!("bag_weight_g: {written}")
        );
        assert!(after.contains(&format!("| {typed} | 21 |")), "{after}");
    }
}

#[tokio::test]
async fn an_empty_value_writes_an_empty_key_and_a_blank_cell() {
    // `source` held a value; `price` was absent.
    let note = LOGGED.replace("price: \"19\"\n", "");
    let bag = values(&[
        ("roast_date", "2026-11-20"),
        ("bag_weight_g", "250"),
        ("price", ""),
        ("source", ""),
    ]);
    let run = restock_on(&files(&[(SHELF, &note)]), "2026-12-01", &bag).await;
    assert_ok(&run);

    let after = &run.after[SHELF];
    assert!(
        after.contains("| 2026-12-01 | 2026-11-20 | 250 |  |  |  |\n"),
        "{after}"
    );
    let log = read_log(after, template().archive.as_ref().unwrap()).unwrap();
    for field in ["price", "source"] {
        let value = log.restock.iter().find(|(f, _)| f == field).unwrap();
        assert_eq!(value.1.as_deref(), Some(""), "{field}");
        let lines = after
            .lines()
            .filter(|l| l.starts_with(&format!("{field}:")))
            .count();
        assert_eq!(lines, 1, "{field} in:\n{after}");
    }
}

#[tokio::test]
async fn refuses_a_restock_field_left_out_of_the_values() {
    for from in [SHELF, ARCHIVED] {
        let mut bag = new_bag();
        bag.remove("price");
        let run = restock_on(&files(&[(from, LOGGED)]), "2026-12-01", &bag).await;
        assert_refused(
            &run,
            |r| matches!(r, Refusal::MissingValue { field } if field == "price"),
        );
    }
}

#[tokio::test]
async fn a_commented_key_seeds_its_value_without_the_comment() {
    let note = NO_BODY
        .replace(
            "bag_weight_g: \"300\"\n",
            "bag_weight_g: \"300\"  # this bag\n",
        )
        .replace(
            "roast_date: 01.28.2026\n",
            "roast_date: 01.28.2026 # guessed\n",
        );
    let run = restock_on(&files(&[(ARCHIVED, &note)]), "2026-12-01", &new_bag()).await;
    assert_ok(&run);
    assert!(
        run.after[SHELF].contains("| 2026-02-11 | 01.28.2026 | 300 |  |  |  |\n"),
        "{}",
        run.after[SHELF]
    );
}

// ─── Refusals ────────────────────────────────────────────────────────────────

#[tokio::test]
async fn refuses_inside_a_folder_named_like_the_archive() {
    let template = template_from(&config("Things/archive", LABELLED));
    let note = format!("Things/archive/{NAME}.md");
    let bag = new_bag();
    let run = on_both(&files(&[(&note, LOGGED)]), async |t| {
        restock(
            t,
            &template,
            "Things/archive",
            NAME,
            "2026-12-01",
            &bag,
            today(),
        )
        .await
    })
    .await;
    assert_refused(&run, |r| matches!(r, Refusal::InsideArchive { .. }));
}

#[tokio::test]
async fn refuses_a_name_in_both_folders() {
    for (shelf, archived) in [
        (LOGGED.to_string(), closed()),
        (closed(), LOGGED.to_string()),
    ] {
        let before = files(&[(SHELF, &shelf), (ARCHIVED, &archived)]);
        let run = restock_on(&before, "2026-12-01", &new_bag()).await;
        assert_refused(&run, |r| matches!(r, Refusal::InBothFolders { .. }));
    }
}

#[tokio::test]
async fn from_the_archive_an_edit_the_rewrite_would_refuse_stops_it_before_the_move() {
    let note = LOGGED.replace("source: market\n", "source:\n  - market\n  - web\n");
    let run = restock_on(&files(&[(ARCHIVED, &note)]), "2026-12-01", &new_bag()).await;
    assert_refused(
        &run,
        |r| matches!(r, Refusal::Unreadable(m) if m.contains("multi-line")),
    );
}

#[tokio::test]
async fn over_the_api_a_wrong_base_path_refuses_the_move() {
    let obsidian_vault = files(&[(ARCHIVED, &closed())]);
    let root = super::vault(&obsidian_vault);
    let elsewhere = tempfile::tempdir().unwrap();
    let obsidian = crate::obsidian::Obsidian::over(root.path(), |_| None);

    let result = restock(
        &obsidian.transport(elsewhere.path()),
        &template(),
        DIR,
        NAME,
        "2026-12-01",
        &new_bag(),
        today(),
    )
    .await;
    assert!(
        matches!(&result, Err(RestockError::Refused(r)) if matches!(r.reason, Refusal::Move(MoveError::SourceMissing(_)))),
        "got {result:?}"
    );
    assert_eq!(snapshot(root.path()), obsidian_vault);
    assert!(obsidian.methods().iter().all(|m| m == "GET"));
}

// ─── Partial outcomes ────────────────────────────────────────────────────────

/// Restock `note` from `from` over the API, with `put` answering the PUT.
async fn restock_when_put(
    from: &str,
    note: &str,
    put: impl Fn(&Path, &Request) -> Option<Reply> + Send + 'static,
) -> (Result<(), RestockError>, Files) {
    let template = template();
    let bag = new_bag();
    let (result, after, requests) = on_api(
        &files(&[(from, note)]),
        |root| {
            let root = root.to_path_buf();
            move |request: &Request| match request.method.as_str() {
                "PUT" => put(&root, request),
                _ => None,
            }
        },
        async |t| restock(t, &template, DIR, NAME, "2026-12-01", &bag, today()).await,
    )
    .await;
    assert_eq!(requests.iter().filter(|r| r.method == "PUT").count(), 1);
    (result, after)
}

#[tokio::test]
async fn from_the_archive_a_failed_rewrite_leaves_it_on_the_shelf_without_a_row() {
    let (result, after) =
        restock_when_put(ARCHIVED, &closed(), |_, _| Some(Reply::Status(400))).await;
    assert!(
        matches!(&result, Err(RestockError::NoRow { note, error: RewriteError::Other(_) }) if note == SHELF),
        "got {result:?}"
    );
    assert_eq!(
        after,
        files(&[(SHELF, &closed()), ("Beans/archive", "<folder>")])
    );
    let message = result.unwrap_err().to_string();
    assert!(
        message.contains("is back on the shelf, without a new row"),
        "{message}"
    );
}

#[tokio::test]
async fn an_unconfirmed_rewrite_may_have_written_the_row() {
    for (from, moved) in [(ARCHIVED, true), (SHELF, false)] {
        let (result, after) =
            restock_when_put(from, &closed(), |_, _| Some(Reply::Status(500))).await;
        assert!(
            matches!(&result, Err(RestockError::MaybeWritten { note, moved: m, .. }) if note == SHELF && *m == moved),
            "from {from}: got {result:?}"
        );
        assert_eq!(after[SHELF], closed());
        let message = result.unwrap_err().to_string();
        assert!(
            message.contains("may or may not be in the log"),
            "{message}"
        );
    }
}

#[tokio::test]
async fn on_the_shelf_a_failed_rewrite_changes_nothing() {
    let (result, after) = restock_when_put(SHELF, LOGGED, |_, _| Some(Reply::Status(400))).await;
    assert!(
        matches!(&result, Err(RestockError::Refused(r)) if matches!(r.reason, Refusal::Rewrite(_))),
        "got {result:?}"
    );
    assert_eq!(after, files(&[(SHELF, LOGGED)]));
}

// ─── The retry after the move ────────────────────────────────────────────────

/// Restock [`closed`] from the archive over the API, with `get` answering
/// each GET of the note's shelf path, given the vault root and how many such
/// GETs came after the move before this one. Returns the result, the vault,
/// the number of GETs of the shelf path after the move, and how long the
/// `restock` call took.
async fn restock_when_moved_note_get(
    get: impl Fn(usize) -> Option<Reply> + Send + 'static,
) -> (Result<(), RestockError>, Files, usize, std::time::Duration) {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    let template = template();
    let bag = new_bag();
    let after_move = Arc::new(AtomicUsize::new(0));
    let counted = after_move.clone();
    let ((result, elapsed), after, _) = on_api(
        &files(&[(ARCHIVED, &closed())]),
        |root| {
            let moved = root.join(SHELF);
            move |request: &Request| {
                let path = crate::obsidian::percent_decode(&request.path);
                // Before the move the shelf path is empty and 404s anyway.
                if request.method != "GET" || path != format!("/vault/{SHELF}") || !moved.exists() {
                    return None;
                }
                get(counted.fetch_add(1, Ordering::SeqCst))
            }
        },
        // The clock starts once the stand-in is up, so it times the restock
        // alone.
        async |t| {
            let started = std::time::Instant::now();
            let result = restock(t, &template, DIR, NAME, "2026-12-01", &bag, today()).await;
            (result, started.elapsed())
        },
    )
    .await;
    (result, after, after_move.load(Ordering::SeqCst), elapsed)
}

#[tokio::test]
async fn over_the_api_a_404_right_after_the_move_is_retried() {
    // Obsidian hasn't seen the rename yet, then has.
    let (result, after, gets, _) =
        restock_when_moved_note_get(|n| (n == 0).then_some(Reply::Status(404))).await;
    assert!(result.is_ok(), "got {result:?}");
    assert_eq!(gets, 2, "one 404, then the GET that read it");
    assert!(
        after[SHELF].contains(&format!("{NEW_ROW}\n")),
        "{}",
        after[SHELF]
    );
    assert!(after[SHELF].contains("bags: 3\n"), "{}", after[SHELF]);
}

#[tokio::test]
async fn over_the_api_a_note_that_stays_404_gives_no_row_after_five_attempts() {
    let (result, after, gets, elapsed) =
        restock_when_moved_note_get(|_| Some(Reply::Status(404))).await;
    assert!(
        matches!(&result, Err(RestockError::NoRow { note, error: RewriteError::NotFound(_) }) if note == SHELF),
        "got {result:?}"
    );
    assert_eq!(gets, 5, "the first attempt and four retries");
    assert!(elapsed < std::time::Duration::from_secs(1), "{elapsed:?}");
    assert_eq!(
        after,
        files(&[(SHELF, &closed()), ("Beans/archive", "<folder>")])
    );
}

#[tokio::test]
async fn over_the_api_no_other_error_after_the_move_is_retried() {
    let (result, _, gets, _) = restock_when_moved_note_get(|_| Some(Reply::Status(500))).await;
    assert!(
        matches!(
            &result,
            Err(RestockError::NoRow {
                error: RewriteError::Other(_),
                ..
            })
        ),
        "got {result:?}"
    );
    assert_eq!(gets, 1);
}

#[tokio::test]
async fn on_the_shelf_a_404_is_not_retried() {
    // No move came first, so a 404 means the note is gone.
    let template = template();
    let bag = new_bag();
    let (result, _, requests) = on_api(
        &files(&[(SHELF, LOGGED)]),
        |_| {
            let reads = std::sync::atomic::AtomicUsize::new(0);
            // `find` reads the note once, then the rewrite's GET 404s.
            move |request: &Request| {
                let path = crate::obsidian::percent_decode(&request.path);
                if request.method == "GET" && path == format!("/vault/{SHELF}") {
                    let n = reads.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    return (n > 0).then_some(Reply::Status(404));
                }
                None
            }
        },
        async |t| restock(t, &template, DIR, NAME, "2026-12-01", &bag, today()).await,
    )
    .await;
    assert!(
        matches!(&result, Err(RestockError::Refused(r)) if matches!(r.reason, Refusal::Rewrite(RewriteError::NotFound(_)))),
        "got {result:?}"
    );
    let shelf_gets = requests
        .iter()
        .filter(|r| {
            r.method == "GET"
                && crate::obsidian::percent_decode(&r.path) == format!("/vault/{SHELF}")
        })
        .count();
    assert_eq!(shelf_gets, 2);
}
