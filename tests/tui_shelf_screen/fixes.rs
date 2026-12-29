//! `f` on the shelf screen, over the filesystem and the stand-in: each fix's
//! write, the note shown again with its flags recomputed, the cache, and the
//! fix that finds its state gone, a failed move and an unconfirmed rewrite.

use std::path::Path;

use crossterm::event::KeyCode;
use pour::shelf::Location;
use pour::tui::form::shelf::ShelfPrompt;
use pour::tui::shelf_screen::ShelfKey;

use crate::common::StateHome;
use crate::flags::{
    FERN, GALE, HERON, IRIS, LARK, MOSS, NETTLE, OAK, flagged, highlighted_flags, select_in,
};
use crate::obsidian::{Obsidian, Reply, Request};
use crate::{Fixture, TODAY_ISO, archive_path, char, key, shelf_path};

const ON_SHELF: [&str; 5] = [GALE, HERON, IRIS, LARK, MOSS];

/// The cache as the dropdown left it: every on-shelf name, under both
/// spellings of the folder.
fn seed_cache(f: &mut Fixture) {
    for source in ["Beans", "Beans/"] {
        f.cache
            .set(source, ON_SHELF.iter().map(|n| n.to_string()).collect());
    }
}

fn cached(f: &Fixture, source: &str) -> Vec<String> {
    f.cache.get(source).unwrap_or_default()
}

/// The highlighted note is `name`, in the list for `location`, with no flag.
fn shown_unflagged(f: &Fixture, name: &str, location: Location) {
    let (note, at) = f.lists().get(f.open().selected).unwrap();
    assert_eq!((note.name.as_str(), at), (name, location));
    assert_eq!(highlighted_flags(f), [], "{name}");
    let text = f.text(80, 24);
    assert!(
        text.iter().any(|l| l.starts_with(&format!("▸ {name} "))),
        "{text:#?}"
    );
}

#[tokio::test]
async fn close_the_row_writes_what_archive_writes_and_moves_nothing() {
    let _home = StateHome::new().await;
    for mut f in Fixture::both(&flagged()) {
        seed_cache(&mut f);
        f.open_beans().await;
        select_in(&mut f, FERN, Location::Archive);
        f.act(char('f')).await;
        let Some(ShelfPrompt::ArchiveDate(prompt)) = f.prompt() else {
            panic!("no date prompt");
        };
        assert_eq!(prompt.buffer, TODAY_ISO);
        // Named for what it does, not as an archive: the note is archived.
        let text = f.text(80, 24);
        for words in ["Close the last row of 'Fern Ridge'", "Enter close"] {
            assert!(text.iter().any(|l| l.contains(words)), "{words}: {text:#?}");
        }
        assert!(!text.iter().any(|l| l.contains("Archive '")), "{text:#?}");
        f.act(key(KeyCode::Enter)).await;

        assert!(f.prompt().is_none());
        assert_eq!(f.status(), None);
        assert!(!f.exists(&shelf_path(FERN)));
        let note = f.read(&archive_path(FERN));
        assert!(note.contains("status: archived\n"), "{note}");
        assert!(note.contains("bags: 1\n"), "{note}");
        assert!(
            note.contains(&format!("last_removed: {TODAY_ISO}\n")),
            "{note}"
        );
        assert!(
            note.contains(&format!("| 2026-11-01 |  | 250 | 20 | web | {TODAY_ISO} |")),
            "{note}"
        );
        shown_unflagged(&f, FERN, Location::Archive);
        assert_eq!(cached(&f, "Beans"), ON_SHELF);
    }
}

#[tokio::test]
async fn a_refused_date_keeps_the_close_row_prompt_with_the_reason() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&flagged());
    f.open_beans().await;
    let before = f.snapshot();
    select_in(&mut f, FERN, Location::Archive);
    f.act(char('f')).await;
    for _ in 0..10 {
        f.press(key(KeyCode::Backspace));
    }
    for c in "2026-10-31".chars() {
        f.press(char(c));
    }
    f.act(key(KeyCode::Enter)).await;
    let Some(ShelfPrompt::ArchiveDate(prompt)) = f.prompt() else {
        panic!("the prompt closed");
    };
    let error = prompt.error.clone().unwrap();
    assert!(error.contains("before 2026-11-01"), "{error}");
    assert_eq!(f.snapshot(), before);
    // `Esc` closes it, writing nothing.
    f.press(key(KeyCode::Esc));
    assert!(f.prompt().is_none());
    assert_eq!(f.snapshot(), before);
}

#[tokio::test]
async fn finish_the_move_moves_the_note_and_drops_it_from_the_cache() {
    let _home = StateHome::new().await;
    for mut f in Fixture::both(&flagged()) {
        seed_cache(&mut f);
        f.open_beans().await;
        let before = f.read(&shelf_path(GALE));
        select_in(&mut f, GALE, Location::Shelf);
        f.act(char('f')).await;

        assert!(f.prompt().is_none());
        assert_eq!(f.status(), None);
        assert!(!f.exists(&shelf_path(GALE)));
        assert_eq!(f.read(&archive_path(GALE)), before, "nothing is written");
        shown_unflagged(&f, GALE, Location::Archive);
        assert!(!f.names().0.contains(&GALE.to_string()));
        for source in ["Beans", "Beans/"] {
            assert_eq!(cached(&f, source), [HERON, IRIS, LARK, MOSS], "{source}");
        }
    }
}

#[tokio::test]
async fn set_status_writes_the_folders_value_and_nothing_else() {
    let _home = StateHome::new().await;
    for mut f in Fixture::both(&flagged()) {
        seed_cache(&mut f);
        f.open_beans().await;
        let heron = f.read(&shelf_path(HERON));
        let oak = f.read(&archive_path(OAK));

        select_in(&mut f, HERON, Location::Shelf);
        f.act(char('f')).await;
        assert_eq!(f.status(), None);
        // The key's comment goes with its old value (§10).
        assert_eq!(
            f.read(&shelf_path(HERON)),
            heron.replace("status: archived  # mirror\n", "status: shelf\n")
        );
        shown_unflagged(&f, HERON, Location::Shelf);

        select_in(&mut f, OAK, Location::Archive);
        f.act(char('f')).await;
        assert_eq!(f.status(), None);
        assert_eq!(
            f.read(&archive_path(OAK)),
            oak.replace("status: shelf\n", "status: archived\n")
        );
        shown_unflagged(&f, OAK, Location::Archive);
        assert_eq!(cached(&f, "Beans"), ON_SHELF);
    }
}

/// `r` is the fix for an on-shelf note with no open row: restock appends a
/// row and closes nothing.
#[tokio::test]
async fn r_clears_none_open_on_the_shelf() {
    let _home = StateHome::new().await;
    for mut f in Fixture::both(&flagged()) {
        f.open_beans().await;
        f.restock(IRIS).await;
        assert_eq!(f.status(), None);
        let note = f.read(&shelf_path(IRIS));
        assert!(
            note.contains(&format!(
                "| 2026-08-01 |  | 250 | 20 | web | 2026-09-01 |\n| {TODAY_ISO} |  |  |  |  |  |"
            )),
            "{note}"
        );
        shown_unflagged(&f, IRIS, Location::Shelf);
    }
}

#[tokio::test]
async fn f_does_nothing_where_there_is_no_fix() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&flagged());
    f.open_beans().await;
    let before = f.snapshot();
    for (name, location) in [
        (IRIS, Location::Shelf),
        (LARK, Location::Shelf),
        (MOSS, Location::Shelf),
        (MOSS, Location::Archive),
        (NETTLE, Location::Archive),
    ] {
        select_in(&mut f, name, location);
        assert_eq!(f.press(char('f')), ShelfKey::None, "{name}");
        assert!(f.prompt().is_none(), "{name}");
        let footer = f.text(80, 24).last().unwrap().clone();
        assert!(!footer.contains("f "), "{name}: {footer}");
    }
    assert_eq!(f.snapshot(), before);
    assert_eq!(f.status(), None);
}

/// The note changed in Obsidian after the shelf opened. Each fix reads it
/// again, writes nothing, and says so.
#[tokio::test]
async fn a_fix_whose_state_is_gone_writes_nothing_and_says_so() {
    let _home = StateHome::new().await;
    for mut f in Fixture::both(&flagged()) {
        f.open_beans().await;
        let edit = |f: &Fixture, path: &str, from: &str, to: &str| {
            let full = f.vault.path().join(path);
            let text = std::fs::read_to_string(&full).unwrap();
            assert!(text.contains(from), "{text}");
            std::fs::write(full, text.replace(from, to)).unwrap();
        };
        // Fern's row is closed by hand.
        edit(
            &f,
            &archive_path(FERN),
            "| web |  |",
            "| web | 2026-11-30 |",
        );
        // Gale's status is set back to `shelf`.
        edit(&f, &shelf_path(GALE), "status: archived", "status: shelf");
        // Heron's status is set to `shelf` already.
        edit(
            &f,
            &shelf_path(HERON),
            "status: archived  # mirror",
            "status: shelf",
        );
        let before = f.snapshot();

        select_in(&mut f, FERN, Location::Archive);
        f.act(char('f')).await;
        f.act(key(KeyCode::Enter)).await;
        assert!(f.prompt().is_none());
        for (name, location) in [
            (FERN, Location::Archive),
            (GALE, Location::Shelf),
            (HERON, Location::Shelf),
        ] {
            if name != FERN {
                select_in(&mut f, name, location);
                f.act(char('f')).await;
            }
            let status = f.status().unwrap_or_default();
            assert!(
                status.contains("the note was edited after the shelf was read"),
                "{name}: {status}"
            );
            assert!(status.contains(name), "{name}: {status}");
            f.app.status_message = None;
        }
        assert_eq!(f.snapshot(), before);
    }
}

#[cfg(unix)]
#[tokio::test]
async fn a_failed_move_leaves_the_note_where_it_was() {
    use std::os::unix::fs::PermissionsExt;

    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&flagged());
    seed_cache(&mut f);
    let folder = f.vault.path().join("Beans/archive");
    let chmod = |mode| {
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    chmod(0o555);
    if std::fs::write(folder.join("probe.md"), "").is_ok() {
        chmod(0o755);
        return; // Root, or a volume without permission bits, such as NTFS.
    }
    f.open_beans().await;
    let before = f.snapshot();
    select_in(&mut f, GALE, Location::Shelf);
    f.act(char('f')).await;
    chmod(0o755);

    let status = f.status().unwrap();
    assert!(status.contains(&shelf_path(GALE)), "{status}");
    assert!(status.contains("nothing changed"), "{status}");
    assert_eq!(f.snapshot(), before);
    assert!(f.names().0.contains(&GALE.to_string()));
    assert!(!f.names().1.contains(&GALE.to_string()));
    assert_eq!(cached(&f, "Beans"), ON_SHELF);
}

#[tokio::test]
async fn an_unconfirmed_rewrite_says_it_may_have_been_written() {
    let _home = StateHome::new().await;
    let put_500: fn(&Path) -> Obsidian = |root| {
        Obsidian::over(root, |r: &Request| {
            (r.method == "PUT").then_some(Reply::Status(500))
        })
    };
    let mut f = Fixture::new(&flagged(), Some(put_500));
    f.open_beans().await;
    select_in(&mut f, HERON, Location::Shelf);
    f.act(char('f')).await;
    let status = f.status().unwrap();
    assert!(
        status.contains("may or may not have been written"),
        "{status}"
    );
    // Read again where it is, still on the shelf and highlighted.
    assert_eq!(f.highlighted(), HERON);
    assert!(f.names().0.contains(&HERON.to_string()));
}
