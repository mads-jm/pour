//! Flags (§8.3, §10): which notes are flagged, the mark in the lists, the
//! words in the pane, the fix in the footer, and drawing them at every size.

use crossterm::event::KeyCode;
use pour::shelf::Location;
use pour::tui::shelf_screen::flags::{Fix, Flag, fix, flags_at};
use pour::tui::shelf_screen::{Origin, ScreenAction};

use crate::common::StateHome;
use crate::{Fixture, archive_path, char, config, key, note, shelf_path};

/// Archived by hand: still marked `shelf`, its last row open.
pub const FERN: &str = "Fern Ridge";
/// Marked archived with its last row closed, still on the shelf: a failed
/// archive's move.
pub const GALE: &str = "Gale Point";
/// Marked archived, with a comment, its last row open, on the shelf.
pub const HERON: &str = "Heron Bay";
/// On the shelf, marked `shelf`, its last row closed.
pub const IRIS: &str = "Iris Lane";
/// Marked archived on the shelf, with the log heading twice.
pub const LARK: &str = "Lark Hill";
/// In both folders.
pub const MOSS: &str = "Moss Gate";
/// Archived: row 1 ends before it starts, and `last_removed` is a day off.
pub const NETTLE: &str = "Nettle Rise";
/// Archived, its last row closed, still marked `shelf`.
pub const OAK: &str = "Oak Hollow";

/// A shelf with every flag.
pub fn flagged() -> Vec<(String, String)> {
    vec![
        (
            archive_path(FERN),
            note(
                "date: 2026-11-01\nstatus: shelf\nbags: 1\nlast_added: 2026-11-01\n",
                Some("| 2026-11-01 |  | 250 | 20 | web |  |\n"),
            ),
        ),
        (
            shelf_path(GALE),
            note(
                "date: 2026-09-01\nstatus: archived\nbags: 1\nlast_added: 2026-09-01\nlast_removed: 2026-11-20\n",
                Some("| 2026-09-01 |  | 250 | 20 | web | 2026-11-20 |\n"),
            ),
        ),
        (
            shelf_path(HERON),
            note(
                "date: 2026-10-01\nstatus: archived  # mirror\nbags: 1\nlast_added: 2026-10-01\n",
                Some("| 2026-10-01 |  | 250 | 20 | web |  |\n"),
            ),
        ),
        (
            shelf_path(IRIS),
            note(
                "date: 2026-08-01\nstatus: shelf\nbags: 1\nlast_added: 2026-08-01\nlast_removed: 2026-09-01\n",
                Some("| 2026-08-01 |  | 250 | 20 | web | 2026-09-01 |\n"),
            ),
        ),
        (
            shelf_path(LARK),
            note(
                "date: 2026-11-01\nstatus: archived\n",
                Some("| 2026-11-01 |  |  |  |  |  |\n\n## Bags\n"),
            ),
        ),
        (
            shelf_path(MOSS),
            note(
                "date: 2026-10-05\nstatus: shelf\n",
                Some("| 2026-10-05 |  | 250 | 20 | web |  |\n"),
            ),
        ),
        (
            archive_path(MOSS),
            note(
                "date: 2026-10-05\nstatus: shelf\n",
                Some("| 2026-10-05 |  | 250 | 20 | web |  |\n"),
            ),
        ),
        (
            archive_path(NETTLE),
            note(
                "date: 2026-03-10\nstatus: archived\nbags: 2\nlast_added: 2026-04-01\nlast_removed: 2026-04-20\n",
                Some(
                    "| 2026-03-10 |  | 250 | 10 | web | 2026-03-01 |\n| 2026-04-01 |  | 250 | 10 | web | 2026-04-21 |\n",
                ),
            ),
        ),
        (
            archive_path(OAK),
            note(
                "date: 2026-05-01\nstatus: shelf\nbags: 1\nlast_added: 2026-05-01\nlast_removed: 2026-06-01\n",
                Some("| 2026-05-01 |  | 250 | 20 | web | 2026-06-01 |\n"),
            ),
        ),
    ]
}

/// Move the highlight onto `name` in the list for `location`.
pub fn select_in(f: &mut Fixture, name: &str, location: Location) {
    let at = (0..f.lists().len())
        .find(|&i| {
            f.lists()
                .get(i)
                .is_some_and(|(n, l)| n.name == name && l == location)
        })
        .unwrap_or_else(|| panic!("{name} isn't listed there"));
    while f.open().selected > at {
        f.press(key(KeyCode::Up));
    }
    while f.open().selected < at {
        f.press(key(KeyCode::Down));
    }
}

/// The highlighted note's flags.
pub fn highlighted_flags(f: &Fixture) -> Vec<Flag> {
    let config = config();
    let archive = config.templates.as_ref().unwrap()["bean"]
        .archive
        .clone()
        .unwrap();
    flags_at(f.lists(), f.open().selected, &archive)
}

fn highlighted_fix(f: &Fixture) -> Option<Fix> {
    let config = config();
    let archive = config.templates.as_ref().unwrap()["bean"]
        .archive
        .clone()
        .unwrap();
    let (note, location) = f.lists().get(f.open().selected).unwrap();
    fix(note, location, &highlighted_flags(f), &archive)
}

#[tokio::test]
async fn each_state_gets_its_flags_and_its_one_fix() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&flagged());
    f.open_beans().await;
    use Location::{Archive, Shelf};
    let status = |found: &str, expected: &str| Flag::Status {
        found: found.to_string(),
        expected: expected.to_string(),
    };
    let date = |d: &str| d.parse().unwrap();
    let cases = [
        (
            FERN,
            Archive,
            vec![status("shelf", "archived"), Flag::OpenInArchive],
            Some(Fix::CloseRow),
        ),
        (
            GALE,
            Shelf,
            vec![status("archived", "shelf"), Flag::NoneOpen],
            Some(Fix::FinishMove),
        ),
        (
            HERON,
            Shelf,
            vec![status("archived", "shelf")],
            Some(Fix::SetStatus("shelf".into())),
        ),
        (IRIS, Shelf, vec![Flag::NoneOpen], None),
        (
            LARK,
            Shelf,
            vec![status("archived", "shelf"), Flag::UnreadableLog],
            None,
        ),
        (MOSS, Shelf, vec![Flag::BothFolders], None),
        (
            MOSS,
            Archive,
            vec![
                status("shelf", "archived"),
                Flag::OpenInArchive,
                Flag::BothFolders,
            ],
            None,
        ),
        (
            NETTLE,
            Archive,
            vec![
                Flag::EndsBeforeStarts(vec![0]),
                Flag::LastRemoved {
                    found: Some(date("2026-04-20")),
                    log: date("2026-04-21"),
                },
            ],
            None,
        ),
        (
            OAK,
            Archive,
            vec![status("shelf", "archived")],
            Some(Fix::SetStatus("archived".into())),
        ),
    ];
    for (name, location, flags, fix) in cases {
        select_in(&mut f, name, location);
        assert_eq!(highlighted_flags(&f), flags, "{name} {location:?}");
        assert_eq!(highlighted_fix(&f), fix, "{name} {location:?}");
    }
}

#[tokio::test]
async fn no_log_and_no_status_key_is_no_flag() {
    let _home = StateHome::new().await;
    // Shaped like notes archived before the log existed: a date key, no log,
    // no status key, no `last_removed`.
    let files: Vec<(String, String)> = ["Ash Vale", "Birch Combe", "Cobble End", "Dune Reach"]
        .iter()
        .map(|name| (archive_path(name), note("date: 2026-02-01\n", None)))
        .chain([(shelf_path("Elm Fold"), note("date: 2026-11-01\n", None))])
        .collect();
    let mut f = Fixture::fs(&files);
    f.open_beans().await;
    for i in 0..f.lists().len() {
        while f.open().selected < i {
            f.press(key(KeyCode::Down));
        }
        assert_eq!(highlighted_flags(&f), [], "{}", f.highlighted());
        let text = f.text(80, 24);
        assert!(!text.iter().any(|l| l.starts_with('!')), "{text:#?}");
        assert!(!text.iter().any(|l| l.contains("! ")), "{text:#?}");
    }
    // An empty table on the shelf has no open row.
    let empty = note("date: 2026-11-01\nstatus: shelf\n", Some(""));
    let mut f = Fixture::fs(&[(shelf_path("Elm Fold"), empty)]);
    f.open_beans().await;
    assert_eq!(highlighted_flags(&f), [Flag::NoneOpen]);
}

#[tokio::test]
async fn the_mark_and_the_words_for_every_flag_at_80_by_24() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&flagged());
    f.open_beans().await;
    use Location::{Archive, Shelf};
    let cases: [(&str, Location, &str, &[&str], &str); 9] = [
        (
            FERN,
            Archive,
            "▸ ! Fern Ridge 1 —",
            &[
                "! status is \"shelf\", not \"archived\" as in Beans/archive/",
                "! in Beans/archive/, but the last row has no finished",
                "press f to close the last row",
            ],
            "r restock f close the last row / filter q back",
        ),
        (
            GALE,
            Shelf,
            "▸ ! Gale Point 1 2026-09-01 100d",
            &[
                "! status is \"archived\", not \"shelf\" as in Beans/",
                "! in Beans/, but no row of the log is open",
                "press f to move into archive/",
                // A hand restore looks the same on disk as a failed move.
                "moved it back yourself? press r to keep it on the shelf",
            ],
            "a archive r restock f move into archive/ / filter q back",
        ),
        (
            HERON,
            Shelf,
            "▸ ! Heron Bay 1 2026-10-01 70d",
            &[
                "! status is \"archived\", not \"shelf\" as in Beans/",
                "press f to set status to shelf",
            ],
            "a archive r restock f set status to shelf / filter q back",
        ),
        (
            IRIS,
            Shelf,
            "▸ ! Iris Lane 1 2026-08-01 131d",
            &[
                "! in Beans/, but no row of the log is open",
                "press r to add a row",
            ],
            "a archive r restock / filter q back",
        ),
        (
            LARK,
            Shelf,
            "▸ ! Lark Hill — — 39d~",
            &[
                "! status is \"archived\", not \"shelf\" as in Beans/",
                "! the log can't be read: fix the table under \"## Bags\" by hand",
                "once that's done by hand, f fixes the rest",
            ],
            "a archive r restock / filter q back",
        ),
        (
            MOSS,
            Shelf,
            "▸ ! Moss Gate 1 2026-10-05 66d~",
            &["! in both Beans/ and Beans/archive/: keep one of the two notes by hand"],
            "a archive r restock / filter q back",
        ),
        (
            MOSS,
            Archive,
            "▸ ! Moss Gate 1 —",
            &[
                "! in both Beans/ and Beans/archive/: keep one of the two notes by hand",
                "once that's done by hand, f fixes the rest",
            ],
            "r restock / filter q back",
        ),
        (
            NETTLE,
            Archive,
            "▸ ! Nettle Rise 2 2026-04-20",
            &[
                "! row 1 ends before it starts: fix added or finished by hand",
                "! last_removed is 2026-04-20, not 2026-04-21 as in the last row: set it by hand",
                // The row, marked, with its negative `days`. It is left out
                // of the average.
                "! 2026-03-10 250 10 web 2026-03-01 -9",
                "Nettle Rise · 2 bags · 500 g · 20 $ · avg 20 days",
            ],
            "r restock / filter q back",
        ),
        (
            OAK,
            Archive,
            "▸ ! Oak Hollow 1 2026-06-01",
            &[
                "! status is \"shelf\", not \"archived\" as in Beans/archive/",
                "press f to set status to archived",
            ],
            "r restock f set status to archived / filter q back",
        ),
    ];
    for (name, location, row, words, footer) in cases {
        select_in(&mut f, name, location);
        let text = f.text(80, 24);
        let has = |line: &str| {
            assert!(
                text.iter().any(|l| l == line),
                "{name}: no {line:?} in {text:#?}"
            )
        };
        has(row);
        for line in words {
            has(line);
        }
        // The whole footer, not cut at 80 columns.
        assert_eq!(text.last().unwrap(), footer, "{name}");
    }
}

/// A blocking flag whose note has no other fixable flag gets no "fixes the
/// rest" line, and a missing `last_removed` is named as missing.
#[tokio::test]
async fn a_missing_last_removed_is_named_and_a_lone_blocker_promises_nothing() {
    let _home = StateHome::new().await;
    let files: Vec<(String, String)> = flagged()
        .into_iter()
        .map(|(path, content)| {
            if path == archive_path(NETTLE) {
                (path, content.replace("last_removed: 2026-04-20\n", ""))
            } else {
                (path, content)
            }
        })
        .collect();
    let mut f = Fixture::fs(&files);
    f.open_beans().await;
    select_in(&mut f, NETTLE, Location::Archive);
    let text = f.text(80, 24);
    let line = "! last_removed isn't 2026-04-21, the last row's finished: set it by hand";
    assert!(text.iter().any(|l| l == line), "{text:#?}");

    select_in(&mut f, MOSS, Location::Shelf);
    let text = f.text(80, 24);
    assert!(
        !text.iter().any(|l| l.contains("fixes the rest")),
        "{text:#?}"
    );
}

#[tokio::test]
async fn the_mark_shows_at_40_columns_after_the_columns_drop() {
    let _home = StateHome::new().await;
    // With `beans()`'s longer names beside them, the dates and ages drop.
    let mut f = Fixture::fs(&[crate::beans(), flagged()].concat());
    f.open_beans().await;
    select_in(&mut f, GALE, Location::Shelf);
    let text = f.text(40, 24);
    assert!(text.iter().any(|l| l == "▸ ! Gale Point 1"), "{text:#?}");
    assert!(text.iter().any(|l| l == "Blue Door 1"), "{text:#?}");
    // Unflagged rows keep their names in line with the flagged ones.
    let rows = f.render(40, 24);
    let column = |name: &str| {
        let row = rows.iter().find(|r| r.contains(name)).unwrap();
        row[..row.find(name).unwrap()].chars().count()
    };
    assert_eq!(column(GALE), column(crate::BLUE));
    let text = f.text(20, 24);
    assert!(text.iter().any(|l| l.starts_with("▸ ! Gale")), "{text:#?}");
}

#[tokio::test]
async fn key_hints_with_a_fix_shorten_only_below_30_by_10() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&flagged());
    f.open_beans().await;
    select_in(&mut f, HERON, Location::Shelf);
    let last = |f: &Fixture, w, h| f.text(w, h).last().unwrap().clone();
    assert!(last(&f, 30, 10).starts_with("a archive r restock f set"));
    assert_eq!(last(&f, 29, 10), "a r f / q");
    assert_eq!(last(&f, 30, 9), "a r f / q");
}

#[tokio::test]
async fn flags_send_no_request() {
    let _home = StateHome::new().await;
    let mut f = Fixture::api(&flagged());
    f.open_beans().await;
    for _ in 0..f.lists().len() {
        f.render(80, 24);
        f.press(key(KeyCode::Down));
    }
    // 2 listings, 5 on-shelf reads and 4 archived ones.
    assert_eq!(f.requests().len(), 11, "{:#?}", f.requests());
}

#[tokio::test]
async fn a_shelf_with_every_flag_draws_at_every_size() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&flagged());
    f.open_beans().await;
    for (name, location) in [
        (FERN, Location::Archive),
        (GALE, Location::Shelf),
        (LARK, Location::Shelf),
        (MOSS, Location::Archive),
        (NETTLE, Location::Archive),
    ] {
        select_in(&mut f, name, location);
        crate::render::sweep(&f, name);
    }
    select_in(&mut f, FERN, Location::Archive);
    f.act(char('f')).await;
    assert!(f.prompt().is_some());
    crate::render::sweep(&f, "the close-row prompt");
}

// ─── `q` ─────────────────────────────────────────────────────────────────────

#[tokio::test]
async fn q_quit_where_q_quits_and_q_back_everywhere_else() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&crate::beans());
    // `pour shelf tea`: one shelf, no picker, so `q` leaves Pour.
    f.start(&["tea"], Origin::Cli).await;
    assert_eq!(
        f.text(80, 24).last().unwrap(),
        "a archive r restock / filter q quit"
    );
    // From the dashboard, `q` goes back there.
    f.start(&["tea"], Origin::Dashboard).await;
    assert_eq!(
        f.text(80, 24).last().unwrap(),
        "a archive r restock / filter q back"
    );
    // From the picker, `q` goes back to it.
    f.start(&[], Origin::Cli).await;
    f.run(ScreenAction::Open(2)).await;
    assert_eq!(
        f.text(80, 24).last().unwrap(),
        "a archive r restock / filter q back"
    );
}
