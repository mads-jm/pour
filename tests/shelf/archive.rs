//! Archive (§6.1): check, rewrite, move.

use std::path::Path;

use pour::config::TemplateConfig;
use pour::shelf::{ArchiveError, DateRefusal, Refusal, archive};
use pour::transport::{MoveError, RewriteError};

use crate::obsidian::{Reply, Request};
use crate::*;

/// Archive [`NAME`] from [`DIR`] on a vault of `before`, over both backends.
async fn archive_on(before: &Files, removed: &str) -> Run<Result<(), ArchiveError>> {
    archive_with(&template(), before, removed).await
}

async fn archive_with(
    template: &TemplateConfig,
    before: &Files,
    removed: &str,
) -> Run<Result<(), ArchiveError>> {
    on_both(before, async |t| {
        archive(t, template, DIR, NAME, removed, today()).await
    })
    .await
}

/// `note` on the shelf, archived on 2026-11-30, must end up in the archive
/// folder as `expected`.
async fn archives_to(note: &str, expected: &str) {
    let run = archive_on(&files(&[(SHELF, note)]), "2026-11-30").await;
    assert_ok(&run);
    assert_eq!(run.after, files(&[(ARCHIVED, expected)]));
}

// ─── The edit ────────────────────────────────────────────────────────────────

#[tokio::test]
async fn closes_the_open_row_sets_the_keys_and_moves_the_note() {
    let expected = LOGGED
        .replace("status: shelf\n", "status: archived\n")
        .replace("bags: 5\n", "bags: 2\n")
        .replace("last_removed: 2026-05-03\n", "last_removed: 2026-11-30\n")
        .replace(
            OPEN_ROW,
            "| 2026-08-25 | 2026-08-20 | 340 | 19 | market | 2026-11-30 |\n",
        );
    archives_to(LOGGED, &expected).await;
}

#[tokio::test]
async fn a_note_with_no_count_key_gets_one() {
    let note = LOGGED.replace("bags: 5\n", "");
    let expected = note
        .replace("status: shelf\n", "status: archived\n")
        .replace(
            "last_removed: 2026-05-03\n",
            "last_removed: 2026-11-30\nbags: 2\n",
        )
        .replace(
            OPEN_ROW,
            "| 2026-08-25 | 2026-08-20 | 340 | 19 | market | 2026-11-30 |\n",
        );
    archives_to(&note, &expected).await;
}

#[tokio::test]
async fn keys_heading_and_columns_come_from_the_archive_table() {
    let template = template_from(&config(DIR, DEFAULTS));
    let note = "---\ndate: 2026-04-14\nprice: \"19\"\n---\n\n## Log\n\n| added | price | removed |\n|---|---|---|\n| 2026-04-14 | 19 |  |\n";
    let run = archive_with(&template, &files(&[(SHELF, note)]), "2026-11-30").await;
    assert_ok(&run);
    let expected = "---\ndate: 2026-04-14\nprice: \"19\"\nstatus: archived\nstocked: 1\nlast_removed: 2026-11-30\n---\n\n## Log\n\n| added | price | removed |\n|---|---|---|\n| 2026-04-14 | 19 | 2026-11-30 |\n";
    assert_eq!(run.after, files(&[(ARCHIVED, expected)]));
}

// ─── Lazy seed ───────────────────────────────────────────────────────────────

/// The keys archive adds to a note that has none of them.
const ADDED_KEYS: &str = "status: archived\nbags: 1\nlast_removed: 2026-11-30\n";

#[tokio::test]
async fn seeds_a_note_that_ends_at_its_frontmatter() {
    let front = NO_BODY.strip_suffix("---\n").unwrap();
    let log = seeded(&["| 2026-02-11 | 01.28.2026 | 300 |  |  | 2026-11-30 |"]);
    archives_to(NO_BODY, &format!("{front}{ADDED_KEYS}---\n\n{log}\n")).await;
}

#[tokio::test]
async fn seeds_after_a_one_line_body_with_no_final_newline() {
    let log = seeded(&["| 2026-04-02 | 2026-03-20 | 250 | 18 | corner shop | 2026-11-30 |"]);
    let expected = ONE_LINE_BODY.replace("\n---\nthe", &format!("\n{ADDED_KEYS}---\nthe"));
    archives_to(ONE_LINE_BODY, &format!("{expected}\n\n{log}")).await;
}

#[tokio::test]
async fn seeds_a_blank_added_when_there_is_no_date() {
    let front = NO_DATE.strip_suffix("---\n").unwrap();
    let log = seeded(&["|  |  | 250 |  |  | 2026-11-30 |"]);
    archives_to(NO_DATE, &format!("{front}{ADDED_KEYS}---\n\n{log}\n")).await;
}

#[tokio::test]
async fn seeds_a_crlf_note_with_crlf() {
    let note = NO_BODY.replace('\n', "\r\n");
    let front = NO_BODY.strip_suffix("---\n").unwrap();
    let log = seeded(&["| 2026-02-11 | 01.28.2026 | 300 |  |  | 2026-11-30 |"]);
    let expected = format!("{front}{ADDED_KEYS}---\n\n{log}\n").replace('\n', "\r\n");
    archives_to(&note, &expected).await;
}

// ─── The removal date ────────────────────────────────────────────────────────

fn date_refused(is: impl Fn(&DateRefusal) -> bool) -> impl Fn(&Refusal) -> bool {
    move |reason| matches!(reason, Refusal::Date(why) if is(why))
}

#[tokio::test]
async fn refuses_a_removal_date_that_is_not_yyyy_mm_dd() {
    for removed in ["", "2026-1-05", "11/30/2026", "2026-11-31", "yesterday"] {
        let run = archive_on(&files(&[(SHELF, LOGGED)]), removed).await;
        assert_refused(
            &run,
            date_refused(|why| matches!(why, DateRefusal::NotIso(_))),
        );
    }
}

#[tokio::test]
async fn refuses_a_removal_date_after_today() {
    let run = archive_on(&files(&[(SHELF, LOGGED)]), "2026-12-10").await;
    assert_refused(
        &run,
        date_refused(|why| matches!(why, DateRefusal::InFuture { .. })),
    );
    let message = run.fs.unwrap_err().to_string();
    assert!(
        message.contains("2026-12-10 is after today, 2026-12-09"),
        "{message}"
    );
}

#[tokio::test]
async fn refuses_a_removal_date_before_the_open_row_was_added() {
    let run = archive_on(&files(&[(SHELF, LOGGED)]), "2026-08-24").await;
    assert_refused(
        &run,
        date_refused(|why| {
            *why == DateRefusal::TooEarly {
                date: "2026-08-24".parse().unwrap(),
                earliest: "2026-08-25".parse().unwrap(),
            }
        }),
    );
}

#[tokio::test]
async fn a_seeded_row_is_bounded_by_the_date_key() {
    let run = archive_on(&files(&[(SHELF, NO_BODY)]), "2026-02-10").await;
    assert_refused(
        &run,
        date_refused(|why| matches!(why, DateRefusal::TooEarly { .. })),
    );
}

#[tokio::test]
async fn today_and_the_added_date_itself_are_accepted() {
    for removed in ["2026-12-09", "2026-08-25"] {
        assert_ok(&archive_on(&files(&[(SHELF, LOGGED)]), removed).await);
    }
}

#[tokio::test]
async fn a_blank_or_unparseable_added_sets_no_bound() {
    for added in ["          ", "08/25/2026"] {
        let note = LOGGED.replace(
            "| 2026-08-25 | 2026-08-20 |",
            &format!("| {added} | 2026-08-20 |"),
        );
        assert_ok(&archive_on(&files(&[(SHELF, &note)]), "2000-01-01").await);
    }
    assert_ok(&archive_on(&files(&[(SHELF, NO_DATE)]), "2000-01-01").await);
}

// ─── Nothing to close ────────────────────────────────────────────────────────

#[tokio::test]
async fn refuses_a_log_with_no_open_row() {
    for note in [closed(), header_only()] {
        let run = archive_on(&files(&[(SHELF, &note)]), "2026-11-30").await;
        assert_refused(&run, |r| matches!(r, Refusal::NoOpenRow { .. }));
        let message = run.fs.unwrap_err().to_string();
        assert!(message.contains(SHELF), "{message}");
        assert!(
            message.contains("Clear the last row's \"removed\" cell, or add a row"),
            "{message}"
        );
    }
}

// ─── Refusals ────────────────────────────────────────────────────────────────

#[tokio::test]
async fn refuses_a_note_already_in_the_archive() {
    let run = archive_on(&files(&[(ARCHIVED, LOGGED)]), "2026-11-30").await;
    assert_refused(&run, |r| matches!(r, Refusal::AlreadyArchived));
}

#[tokio::test]
async fn refuses_a_note_that_is_not_there() {
    let run = archive_on(&files(&[("Beans/Other.md", LOGGED)]), "2026-11-30").await;
    assert_refused(&run, |r| matches!(r, Refusal::NotFound));
}

#[tokio::test]
async fn refuses_a_log_the_rewrite_would_refuse() {
    let note = LOGGED.replace("| added      | roast ", "| added      | roasted ");
    let run = archive_on(&files(&[(SHELF, &note)]), "2026-11-30").await;
    assert_refused(
        &run,
        |r| matches!(r, Refusal::Unreadable(m) if m.contains("columns")),
    );
}

#[tokio::test]
async fn refuses_inside_a_folder_named_like_the_archive() {
    let template = template_from(&config("Things/archive", LABELLED));
    let note = format!("Things/archive/{NAME}.md");
    let run = on_both(&files(&[(&note, LOGGED)]), async |t| {
        archive(t, &template, "Things/archive", NAME, "2026-11-30", today()).await
    })
    .await;
    assert_refused(
        &run,
        |r| matches!(r, Refusal::InsideArchive { folder } if folder == "archive"),
    );
}

#[tokio::test]
async fn refuses_a_name_in_both_folders() {
    let run = archive_on(
        &files(&[(SHELF, LOGGED), (ARCHIVED, &closed())]),
        "2026-11-30",
    )
    .await;
    assert_refused(
        &run,
        |r| matches!(r, Refusal::InBothFolders { archived } if archived == ARCHIVED),
    );
    let message = run.api.unwrap_err().to_string();
    assert!(message.contains("in both folders"), "{message}");
}

#[cfg(unix)]
#[tokio::test]
async fn refuses_when_something_already_has_the_archived_name() {
    // A dangling link reads as missing, so only the move check sees it.
    let before = files(&[(SHELF, LOGGED), (ARCHIVED, "-> nowhere.md")]);
    let run = archive_on(&before, "2026-11-30").await;
    assert_refused(&run, |r| {
        matches!(r, Refusal::Move(MoveError::DestinationExists(_)))
    });
}

#[tokio::test]
async fn over_the_api_a_folder_with_the_archived_name_stops_it_before_the_put() {
    // Obsidian has no note there, but the disk the rename runs on has a folder.
    let before = files(&[(SHELF, LOGGED), (&format!("{ARCHIVED}/x.md"), "x")]);
    let template = template();
    let (result, after, requests) = on_api(
        &before,
        |_| |_: &Request| None,
        async |t| archive(t, &template, DIR, NAME, "2026-11-30", today()).await,
    )
    .await;
    assert!(
        matches!(&result, Err(ArchiveError::Refused(r)) if matches!(r.reason, Refusal::Move(MoveError::DestinationExists(_)))),
        "got {result:?}"
    );
    assert_eq!(after, before);
    assert!(requests.iter().all(|r| r.method == "GET"), "{requests:?}");
}

#[tokio::test]
async fn over_the_api_a_wrong_base_path_stops_it_before_the_put() {
    let obsidian_vault = files(&[(SHELF, LOGGED)]);
    let root = super::vault(&obsidian_vault);
    let elsewhere = tempfile::tempdir().unwrap();
    let obsidian = crate::obsidian::Obsidian::over(root.path(), |_| None);

    let result = archive(
        &obsidian.transport(elsewhere.path()),
        &template(),
        DIR,
        NAME,
        "2026-11-30",
        today(),
    )
    .await;
    assert!(
        matches!(&result, Err(ArchiveError::Refused(r)) if matches!(r.reason, Refusal::Move(MoveError::SourceMissing(_)))),
        "got {result:?}"
    );
    assert_eq!(snapshot(root.path()), obsidian_vault);
    assert_eq!(snapshot(elsewhere.path()), Files::new());
    assert!(obsidian.methods().iter().all(|m| m == "GET"));
}

// ─── Partial outcomes ────────────────────────────────────────────────────────

/// Archive over the API, with `put` answering the rewrite's PUT. It gets the
/// vault's root, to change files there first.
async fn archive_when_put(
    put: impl Fn(&Path, &Request) -> Option<Reply> + Send + 'static,
) -> (Result<(), ArchiveError>, Files) {
    let template = template();
    let (result, after, requests) = on_api(
        &files(&[(SHELF, LOGGED)]),
        |root| {
            let root = root.to_path_buf();
            move |request: &Request| match request.method.as_str() {
                "PUT" => put(&root, request),
                _ => None,
            }
        },
        async |t| archive(t, &template, DIR, NAME, "2026-11-30", today()).await,
    )
    .await;
    assert_eq!(requests.iter().filter(|r| r.method == "PUT").count(), 1);
    (result, after)
}

/// What [`LOGGED`] says once marked archived on 2026-11-30.
fn marked() -> String {
    LOGGED
        .replace("status: shelf\n", "status: archived\n")
        .replace("bags: 5\n", "bags: 2\n")
        .replace("last_removed: 2026-05-03\n", "last_removed: 2026-11-30\n")
        .replace(
            OPEN_ROW,
            "| 2026-08-25 | 2026-08-20 | 340 | 19 | market | 2026-11-30 |\n",
        )
}

#[tokio::test]
async fn a_rewrite_obsidian_turns_away_changes_nothing_and_moves_nothing() {
    let (result, after) = archive_when_put(|_, _| Some(Reply::Status(400))).await;
    assert!(
        matches!(&result, Err(ArchiveError::Refused(r)) if matches!(r.reason, Refusal::Rewrite(RewriteError::Other(_)))),
        "got {result:?}"
    );
    assert_eq!(after, files(&[(SHELF, LOGGED)]));
}

#[tokio::test]
async fn an_unconfirmed_rewrite_is_not_followed_by_a_move() {
    // Not written, then written: either way the note stays on the shelf.
    let (result, after) = archive_when_put(|_, _| Some(Reply::Status(500))).await;
    assert!(
        matches!(&result, Err(ArchiveError::MaybeWritten { note, .. }) if note == SHELF),
        "got {result:?}"
    );
    assert_eq!(after, files(&[(SHELF, LOGGED)]));

    let (result, after) = archive_when_put(|root, put| {
        std::fs::write(root.join(SHELF), &put.body).unwrap();
        Some(Reply::Status(500))
    })
    .await;
    assert!(
        matches!(&result, Err(ArchiveError::MaybeWritten { .. })),
        "got {result:?}"
    );
    assert_eq!(after, files(&[(SHELF, &marked())]));
    let message = result.unwrap_err().to_string();
    assert!(
        message.contains("may be marked archived while still on the shelf"),
        "{message}"
    );
}

#[tokio::test]
async fn a_move_that_fails_after_the_rewrite_leaves_it_marked_on_the_shelf() {
    // Something takes the archived name between the check and the move.
    let (result, after) = archive_when_put(|root, _| {
        std::fs::create_dir_all(root.join("Beans/archive")).unwrap();
        std::fs::write(root.join(ARCHIVED), "theirs").unwrap();
        None
    })
    .await;
    assert!(
        matches!(&result, Err(ArchiveError::NotMoved { note, error: MoveError::DestinationExists(_) }) if note == SHELF),
        "got {result:?}"
    );
    assert_eq!(after, files(&[(SHELF, &marked()), (ARCHIVED, "theirs")]));
    let message = result.unwrap_err().to_string();
    assert!(
        message.contains("is marked archived but is still on the shelf"),
        "{message}"
    );
}

#[cfg(unix)]
#[tokio::test]
async fn over_the_filesystem_a_read_only_archive_folder_leaves_it_marked_on_the_shelf() {
    use pour::transport::Transport;
    use pour::transport::fs::FsWriter;
    use std::os::unix::fs::PermissionsExt;

    let chmod = |path: &Path, mode| {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    let root = super::vault(&files(&[(SHELF, LOGGED), ("Beans/archive", "<folder>")]));
    let folder = root.path().join("Beans/archive");
    // The archived name can still be looked up, so the check passes, and the
    // rewrite's temporary file goes in `Beans/`. Only the rename fails.
    chmod(&folder, 0o555);
    if std::fs::write(folder.join("probe.md"), "").is_ok() {
        return; // Root, or a volume without permission bits, such as NTFS.
    }

    let transport = Transport::Fs(FsWriter::new(root.path().to_path_buf()));
    let result = archive(&transport, &template(), DIR, NAME, "2026-11-30", today()).await;

    chmod(&folder, 0o755);
    assert!(
        matches!(&result, Err(ArchiveError::NotMoved { note, .. }) if note == SHELF),
        "got {result:?}"
    );
    assert_eq!(
        snapshot(root.path()),
        files(&[(SHELF, &marked()), ("Beans/archive", "<folder>")])
    );
}
