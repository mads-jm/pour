//! What opening a shelf reads, and the lists it shows.

use std::path::Path;
use std::time::{Duration, Instant};

use pour::tui::shelf_screen::load::{AFTER_UNREACHABLE, NoteRead, PAST_CAP};
use pour::tui::shelf_screen::{Origin, ScreenAction};

use crate::common::StateHome;
use crate::obsidian::{Obsidian, Reply};
use crate::{
    AMBER, BLUE, CEDAR, Fixture, HARBOUR, JUNIPER, KESTREL, archive_path, beans, note, shelf_path,
};

#[tokio::test]
async fn the_lists_are_in_shelf_order_and_newest_removed_first() {
    let _home = StateHome::new().await;
    for mut f in Fixture::both(&beans()) {
        f.open_beans().await;
        // Blue's fallback date is older than Amber's `last_added`. Cedar has
        // no date. Kestrel was archived after Harbour, and Juniper is undated.
        assert_eq!(
            f.names(),
            (
                vec![BLUE.to_string(), AMBER.to_string(), CEDAR.to_string()],
                vec![
                    KESTREL.to_string(),
                    HARBOUR.to_string(),
                    JUNIPER.to_string()
                ],
            )
        );
        assert_eq!(f.highlighted(), BLUE);
    }
}

#[tokio::test]
async fn opening_lists_both_folders_and_reads_each_note_once() {
    let _home = StateHome::new().await;
    let mut f = Fixture::api(&beans());
    f.start(&["bean"], Origin::Cli).await;
    assert_eq!(
        f.requests(),
        Vec::<String>::new(),
        "the picker reads nothing"
    );

    f.run(ScreenAction::Open(0)).await;
    // 2 listings + 3 on-shelf reads + 3 archived reads, one at a time.
    assert_eq!(
        f.requests(),
        [
            "GET /vault/Beans/",
            "GET /vault/Beans/archive/",
            "GET /vault/Beans/Amber%20Hill.md",
            "GET /vault/Beans/Blue%20Door.md",
            "GET /vault/Beans/Cedar%20Row.md",
            "GET /vault/Beans/archive/Harbour%20-%20El%20Faro.md",
            "GET /vault/Beans/archive/Juniper.md",
            "GET /vault/Beans/archive/Kestrel.md",
        ]
    );
}

#[tokio::test]
async fn the_screen_never_reads_the_cache_and_viewing_writes_nothing() {
    let _home = StateHome::new().await;
    for mut f in Fixture::both(&beans()) {
        f.cache.set("Beans", vec!["Cached Only".to_string()]);
        let before = f.snapshot();
        f.open_beans().await;
        for _ in 0..6 {
            f.press(crate::key(crossterm::event::KeyCode::Down));
            f.render(80, 24);
        }
        assert!(!f.names().0.contains(&"Cached Only".to_string()));
        assert_eq!(f.snapshot(), before);
        assert_eq!(f.cache.get("Beans").unwrap(), ["Cached Only"]);
        assert!(f.requests().iter().all(|r| r.starts_with("GET ")));
    }
}

#[tokio::test]
async fn a_missing_folder_is_an_empty_list() {
    let _home = StateHome::new().await;
    // No archive folder on disk, and over the API, the 404 it gets.
    let files: Vec<_> = beans()
        .into_iter()
        .filter(|(p, _)| !p.starts_with("Beans/archive/"))
        .collect();
    for mut f in Fixture::both(&files) {
        f.open_beans().await;
        assert_eq!(f.names().0.len(), 3);
        assert!(f.names().1.is_empty());
        let text = f.text(80, 24).join("\n");
        assert!(text.contains("nothing archived"), "{text}");
        assert!(text.contains("3 on shelf · 0 archived"), "{text}");
    }
}

#[tokio::test]
async fn an_empty_shelf_shows_both_lists_empty() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&[]);
    f.open_beans().await;
    assert!(f.lists().is_empty());
    let text = f.text(80, 24).join("\n");
    assert!(text.contains("nothing on the shelf"), "{text}");
    assert!(text.contains("nothing archived"), "{text}");
    // `a` and `r` have nothing to act on, and say so by their absence.
    assert!(text.contains("q back"), "{text}");
    assert!(
        !text.contains("a archive") && !text.contains("r restock"),
        "{text}"
    );
    assert_eq!(
        f.press(crate::char('a')),
        pour::tui::shelf_screen::ShelfKey::None
    );
    assert_eq!(
        f.press(crate::char('r')),
        pour::tui::shelf_screen::ShelfKey::None
    );
    assert!(f.prompt().is_none());
}

#[tokio::test]
async fn any_other_listing_failure_shows_its_message_in_place_of_the_lists() {
    let _home = StateHome::new().await;
    let mut f = Fixture::new(
        &beans(),
        Some(|root: &Path| {
            Obsidian::over(root, |r| {
                (r.path == "/vault/Beans/").then_some(Reply::Status(500))
            })
        }),
    );
    f.open_beans().await;
    let error = f.open().view.as_ref().unwrap_err().clone();
    assert!(error.contains("couldn't list Beans/"), "{error}");
    assert_eq!(f.requests(), ["GET /vault/Beans/"], "nothing else is read");

    let text = f.text(80, 24).join("\n");
    assert!(text.contains("couldn't list Beans/"), "{text}");
    assert!(!text.contains("ON SHELF"), "{text}");
    assert_eq!(
        f.press(crate::char('r')),
        pour::tui::shelf_screen::ShelfKey::None
    );
}

#[tokio::test]
async fn a_failed_read_shows_the_name_with_dashes_and_says_so() {
    let _home = StateHome::new().await;
    let mut f = Fixture::new(
        &beans(),
        Some(|root: &Path| {
            Obsidian::over(root, |r| {
                (r.path == "/vault/Beans/Amber%20Hill.md").then_some(Reply::Status(500))
            })
        }),
    );
    f.open_beans().await;
    // Undated now, Amber goes after Blue and keeps its listing place before
    // Cedar.
    assert_eq!(f.names().0, [BLUE, AMBER, CEDAR]);
    f.select(AMBER);
    assert!(matches!(f.lists().on_shelf[1].read, NoteRead::Failed(_)));
    let text = f.text(80, 24);
    assert!(text.iter().any(|l| l == "▸ Amber Hill — — —"), "{text:#?}");
    assert!(
        text.iter().any(|l| l.contains("the read failed")),
        "{text:#?}"
    );
    // Nothing to archive from: `a` does nothing and isn't offered.
    assert!(!text.iter().any(|l| l.contains("a archive")), "{text:#?}");
    f.press(crate::char('a'));
    assert!(f.prompt().is_none());
}

#[tokio::test]
async fn an_unparseable_log_shows_its_message_naming_the_note() {
    let _home = StateHome::new().await;
    let twice = note(
        "date: 2026-11-01\n",
        Some("| 2026-11-01 |  |  |  |  |  |\n\n## Bags\n"),
    );
    let mut files = beans();
    files.push((shelf_path("Dusk Field"), twice));
    let mut f = Fixture::fs(&files);
    f.open_beans().await;
    f.select("Dusk Field");
    let text = f.text(80, 24);
    // Flagged, so the mark is before the name.
    assert!(
        text.iter().any(|l| l.starts_with("▸ ! Dusk Field — —")),
        "{text:#?}"
    );
    assert!(
        text.iter().any(|l| l.contains("Beans/Dusk Field.md:")),
        "{text:#?}"
    );
}

#[tokio::test]
async fn a_name_in_both_folders_shows_in_both_lists() {
    let _home = StateHome::new().await;
    let mut files = beans();
    files.push((archive_path(AMBER), beans()[0].1.clone()));
    let mut f = Fixture::fs(&files);
    f.open_beans().await;
    assert!(f.names().0.contains(&AMBER.to_string()));
    assert!(f.names().1.contains(&AMBER.to_string()));
}

#[tokio::test]
async fn an_unreachable_api_stops_the_reads_in_both_folders() {
    let _home = StateHome::new().await;
    // The first on-shelf read hangs until the client's timeout.
    let mut f = Fixture::new(
        &beans(),
        Some(|root: &Path| {
            Obsidian::over(root, |r| {
                (r.path == "/vault/Beans/Amber%20Hill.md").then_some(Reply::Hang)
            })
        }),
    );
    let started = Instant::now();
    f.open_beans().await;
    assert!(started.elapsed() < Duration::from_secs(9));
    let lists = f.lists();
    let rest = lists
        .on_shelf
        .iter()
        .filter(|n| n.name != AMBER)
        .chain(&lists.archived);
    for note in rest {
        assert!(
            matches!(note.read, NoteRead::NotRead(AFTER_UNREACHABLE)),
            "{note:?}"
        );
    }
}

/// Obsidian goes away after answering both listings. The first read finds it
/// gone, and no read is sent after it, in either folder.
#[tokio::test]
async fn an_api_that_dies_after_the_listings_costs_one_failed_read() {
    let _home = StateHome::new().await;
    let mut f = Fixture::new(
        &beans(),
        Some(|root: &Path| {
            let archive = root.join("Beans/archive");
            Obsidian::over(root, move |r| {
                (r.path == "/vault/Beans/archive/").then(|| {
                    match crate::obsidian::listing(&archive) {
                        Reply::Ok(body) => Reply::OkThenGone(body),
                        other => other,
                    }
                })
            })
        }),
    );
    f.open_beans().await;
    let lists = f.lists();
    let all: Vec<_> = lists.on_shelf.iter().chain(&lists.archived).collect();
    assert_eq!(all.len(), 6);
    let failed = all
        .iter()
        .filter(|n| matches!(n.read, NoteRead::Failed(_)))
        .count();
    let after = all
        .iter()
        .filter(|n| matches!(n.read, NoteRead::NotRead(AFTER_UNREACHABLE)))
        .count();
    assert_eq!((failed, after), (1, 5), "{all:#?}");
}

#[tokio::test]
async fn only_the_first_500_notes_in_a_folder_are_read() {
    let _home = StateHome::new().await;
    let files: Vec<(String, String)> = (0..=500)
        .map(|i| {
            (
                shelf_path(&format!("Bean {i:03}")),
                note("date: 2026-11-01\n", None),
            )
        })
        .collect();
    let mut f = Fixture::fs(&files);
    f.open_beans().await;
    let shelf = &f.lists().on_shelf;
    assert_eq!(shelf.len(), 501);
    assert!(shelf[..500].iter().all(|n| n.content().is_some()));
    assert_eq!(shelf[500].name, "Bean 500");
    assert!(matches!(shelf[500].read, NoteRead::NotRead(PAST_CAP)));
    f.select("Bean 500");
    let text = f.text(80, 24);
    // The `▼` marks the archived list's row below.
    assert!(text.iter().any(|l| l == "▸ Bean 500 — — — ▼"), "{text:#?}");
}
