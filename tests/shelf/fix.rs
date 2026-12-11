//! The shelf screen's fixes (§8.3, §6.1): close the row, set the status,
//! finish the move. Each finds the note again and writes nothing when the
//! state it fixes is gone.

use pour::shelf::{
    DateRefusal, FixError, Location, Refusal, Refused, close_row, finish_move, set_status,
};

use crate::*;

impl Outcome for Result<(), FixError> {
    fn refused(&self) -> Option<&Refused> {
        match self {
            Err(FixError::Refused(refused)) => Some(refused),
            _ => None,
        }
    }
}

type Fixed = Run<Result<(), FixError>>;

async fn close_on(before: &Files, removed: &str) -> Fixed {
    on_both(before, async |t| {
        close_row(t, &template(), DIR, NAME, removed, today()).await
    })
    .await
}

async fn status_on(before: &Files, at: Location) -> Fixed {
    on_both(before, async |t| {
        set_status(t, &template(), DIR, NAME, at).await
    })
    .await
}

async fn move_on(before: &Files) -> Fixed {
    on_both(before, async |t| {
        finish_move(t, &template(), DIR, NAME).await
    })
    .await
}

fn changed(reason: &Refusal) -> bool {
    matches!(reason, Refusal::Changed(_))
}

/// [`closed`] marked archived, as a failed archive leaves it.
fn not_moved() -> String {
    closed()
        .replace("status: shelf\n", "status: archived\n")
        .replace("last_removed: 2026-05-03\n", "last_removed: 2026-11-02\n")
}

// ─── Close the row ───────────────────────────────────────────────────────────

#[tokio::test]
async fn close_row_writes_what_archive_writes_and_moves_nothing() {
    let run = close_on(&files(&[(ARCHIVED, LOGGED)]), "2026-11-30").await;
    assert_ok(&run);
    let expected = LOGGED
        .replace("status: shelf\n", "status: archived\n")
        .replace("bags: 5\n", "bags: 2\n")
        .replace("last_removed: 2026-05-03\n", "last_removed: 2026-11-30\n")
        .replace(
            OPEN_ROW,
            "| 2026-08-25 | 2026-08-20 | 340 | 19 | market | 2026-11-30 |\n",
        );
    assert_eq!(run.after, files(&[(ARCHIVED, &expected)]));
    assert_eq!(run.puts(), 1);
}

#[tokio::test]
async fn close_row_takes_archives_date_bounds() {
    let before = files(&[(ARCHIVED, LOGGED)]);
    // Before the open row's `added`, after today, and not a date.
    for (date, is) in [
        ("2026-08-24", "TooEarly"),
        ("2026-12-10", "InFuture"),
        ("2026-02-30", "NotIso"),
    ] {
        let run = close_on(&before, date).await;
        assert_refused(&run, |r| match r {
            Refusal::Date(DateRefusal::TooEarly { .. }) => is == "TooEarly",
            Refusal::Date(DateRefusal::InFuture { .. }) => is == "InFuture",
            Refusal::Date(DateRefusal::NotIso(_)) => is == "NotIso",
            _ => false,
        });
    }
    // The open row's own `added` and today are both in bounds.
    assert_ok(&close_on(&before, "2026-08-25").await);
    assert_ok(&close_on(&before, "2026-12-09").await);
}

#[tokio::test]
async fn close_row_refuses_a_note_whose_row_is_closed_or_that_is_on_the_shelf() {
    for before in [
        files(&[(ARCHIVED, &closed())]),
        files(&[(ARCHIVED, &header_only())]),
        files(&[(SHELF, LOGGED)]),
    ] {
        let run = close_on(&before, "2026-11-30").await;
        assert_refused(&run, changed);
        let message = run.fs.unwrap_err().to_string();
        assert!(message.contains("nothing to fix"), "{message}");
    }
}

#[tokio::test]
async fn close_row_on_a_log_with_no_rows_says_so() {
    let run = close_on(&files(&[(ARCHIVED, &header_only())]), "2026-11-30").await;
    assert_refused(&run, changed);
    let message = run.fs.unwrap_err().to_string();
    assert!(message.contains("its log has no rows"), "{message}");
}

// ─── Set the status ──────────────────────────────────────────────────────────

#[tokio::test]
async fn set_status_writes_the_folders_value_and_nothing_else() {
    // A trailing comment on the key goes, as on any key Pour rewrites (§10).
    let note = LOGGED.replace("status: shelf\n", "status: archived  # mirror\n");
    let run = status_on(&files(&[(SHELF, &note)]), Location::Shelf).await;
    assert_ok(&run);
    assert_eq!(run.after, files(&[(SHELF, LOGGED)]));
    assert_eq!(run.puts(), 1);

    let run = status_on(&files(&[(ARCHIVED, LOGGED)]), Location::Archive).await;
    assert_ok(&run);
    let expected = LOGGED.replace("status: shelf\n", "status: archived\n");
    assert_eq!(run.after, files(&[(ARCHIVED, &expected)]));
}

#[tokio::test]
async fn set_status_refuses_a_matching_or_missing_key_or_another_folder() {
    let wrong = LOGGED.replace("status: shelf\n", "status: archived\n");
    for (before, at) in [
        (files(&[(SHELF, LOGGED)]), Location::Shelf),
        (
            files(&[(SHELF, &LOGGED.replace("status: shelf\n", ""))]),
            Location::Shelf,
        ),
        // The screen saw it on the shelf, and it has moved since.
        (files(&[(ARCHIVED, LOGGED)]), Location::Shelf),
        (files(&[(SHELF, &wrong)]), Location::Archive),
        // Moved since, and its status differs from the value the screen's
        // folder names: only the folder check refuses these.
        (files(&[(ARCHIVED, &wrong)]), Location::Shelf),
        (files(&[(SHELF, LOGGED)]), Location::Archive),
    ] {
        let run = status_on(&before, at).await;
        assert_refused(&run, changed);
    }
}

// ─── Finish the move ─────────────────────────────────────────────────────────

#[tokio::test]
async fn finish_move_moves_the_note_and_writes_nothing() {
    let note = not_moved();
    let run = move_on(&files(&[(SHELF, &note)])).await;
    assert_ok(&run);
    assert_eq!(run.after, files(&[(ARCHIVED, &note)]));
    assert_eq!(run.puts(), 0);
}

#[tokio::test]
async fn finish_move_refuses_unless_marked_archived_with_the_last_row_closed() {
    let open = LOGGED.replace("status: shelf\n", "status: archived\n");
    for before in [
        files(&[(SHELF, &closed())]),
        files(&[(SHELF, &open)]),
        files(&[(
            SHELF,
            &header_only().replace("status: shelf", "status: archived"),
        )]),
        files(&[(ARCHIVED, &not_moved())]),
    ] {
        let run = move_on(&before).await;
        assert_refused(&run, changed);
    }
}

#[tokio::test]
async fn finish_move_refuses_a_name_already_in_the_archive_folder() {
    // The name in both folders is refused by `find`, before the move's own
    // checks.
    let before = files(&[(SHELF, &not_moved()), (ARCHIVED, LOGGED)]);
    let run = move_on(&before).await;
    assert_refused(&run, |r| matches!(r, Refusal::InBothFolders { .. }));
}

// ─── Every fix ───────────────────────────────────────────────────────────────

#[tokio::test]
async fn every_fix_refuses_a_name_in_both_folders_or_an_unreadable_log() {
    let twice = format!("{LOGGED}\n## Bags\n");
    for before in [
        files(&[(SHELF, &not_moved()), (ARCHIVED, LOGGED)]),
        files(&[(ARCHIVED, &twice)]),
    ] {
        let both_or_unreadable =
            |r: &Refusal| matches!(r, Refusal::InBothFolders { .. } | Refusal::Unreadable(_));
        assert_refused(&close_on(&before, "2026-11-30").await, both_or_unreadable);
        assert_refused(
            &status_on(&before, Location::Archive).await,
            both_or_unreadable,
        );
        assert_refused(&move_on(&before).await, both_or_unreadable);
    }
}

#[tokio::test]
async fn the_both_folders_refusal_points_at_the_shelf_screen() {
    let before = files(&[(SHELF, LOGGED), (ARCHIVED, LOGGED)]);
    let run = move_on(&before).await;
    let message = run.fs.unwrap_err().to_string();
    assert!(message.contains("the name is in both folders"), "{message}");
    assert!(message.contains("pour shelf"), "{message}");
}
