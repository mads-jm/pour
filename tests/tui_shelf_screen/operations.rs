//! Archive and restock from the screen, over the filesystem and the stand-in,
//! with the partial outcomes 6a provoked the same ways, and the prompts
//! checked against the dropdown's.

use std::path::Path;

use crossterm::event::KeyCode;
use pour::app::Screen;
use pour::tui::form::shelf::ShelfPrompt;
use pour::tui::form::{FormAction, handle_key};

use crate::common::StateHome;
use crate::obsidian::{Obsidian, Reply, Request};
use crate::{
    AMBER, BLUE, CEDAR, Fixture, HARBOUR, JUNIPER, KESTREL, TODAY_ISO, archive_path, beans, char,
    key, shelf_path,
};

/// The cache as the dropdown left it: every on-shelf name, under both
/// spellings of the folder.
fn seed_cache(f: &mut Fixture) {
    for source in ["Beans", "Beans/"] {
        f.cache
            .set(source, vec![AMBER.into(), BLUE.into(), CEDAR.into()]);
    }
}

fn cached(f: &Fixture, source: &str) -> Vec<String> {
    f.cache.get(source).unwrap_or_default()
}

fn no_recent_options() {
    let recent = pour::paths::recent_options_path();
    assert!(!recent.exists(), "{} was written", recent.display());
}

/// The pane's rows, as drawn at 80 by 24.
fn screen(f: &Fixture) -> Vec<String> {
    f.text(80, 24)
}

#[tokio::test]
async fn archive_moves_the_note_and_the_screen_follows() {
    let _home = StateHome::new().await;
    for mut f in Fixture::both(&beans()) {
        seed_cache(&mut f);
        f.open_beans().await;
        f.archive(AMBER).await;

        assert!(f.prompt().is_none());
        assert_eq!(f.status(), None, "success shows nothing");
        assert!(!f.exists(&shelf_path(AMBER)));
        let note = f.read(&archive_path(AMBER));
        assert!(note.contains("status: archived\n"), "{note}");
        assert!(note.contains("bags: 2\n"), "{note}");
        assert!(
            note.contains(&format!("last_removed: {TODAY_ISO}\n")),
            "{note}"
        );
        assert!(
            note.contains(&format!(
                "| 2026-10-11 | 2026-10-01 | 250 | 22 | web | {TODAY_ISO} |"
            )),
            "{note}"
        );

        // Newest removal first, highlighted, with the row just written.
        assert_eq!(
            f.names(),
            (
                vec![BLUE.to_string(), CEDAR.to_string()],
                vec![
                    AMBER.to_string(),
                    KESTREL.to_string(),
                    HARBOUR.to_string(),
                    JUNIPER.to_string()
                ],
            )
        );
        assert_eq!(f.highlighted(), AMBER);
        let text = screen(&f);
        assert!(
            text.iter()
                .any(|l| l == &format!("▸ Amber Hill 2 {TODAY_ISO}")),
            "{text:#?}"
        );
        assert!(
            text.iter()
                .any(|l| l == &format!("2026-10-11 2026-10-01 250 22 web {TODAY_ISO} 60")),
            "{text:#?}"
        );

        for source in ["Beans", "Beans/"] {
            assert_eq!(cached(&f, source), [BLUE, CEDAR]);
        }
        no_recent_options();
    }
}

#[tokio::test]
async fn restock_from_the_archive_moves_it_back_with_a_new_row() {
    let _home = StateHome::new().await;
    for mut f in Fixture::both(&beans()) {
        seed_cache(&mut f);
        f.open_beans().await;
        f.restock(HARBOUR).await;

        assert!(f.prompt().is_none());
        assert_eq!(f.status(), None);
        assert!(!f.exists(&archive_path(HARBOUR)));
        let note = f.read(&shelf_path(HARBOUR));
        assert!(note.contains("status: shelf\n"), "{note}");
        assert!(note.contains("bags: 2\n"), "{note}");
        assert!(
            note.contains(&format!("last_added: {TODAY_ISO}\n")),
            "{note}"
        );
        // The defaults: roast date empty, the rest from the last bag.
        assert!(
            note.contains(&format!("| {TODAY_ISO} |  | 340 | 18 | market |  |")),
            "{note}"
        );

        // Shelf order by `last_added`: after Amber, before the undated Cedar.
        assert_eq!(
            f.names(),
            (
                vec![
                    BLUE.to_string(),
                    AMBER.to_string(),
                    HARBOUR.to_string(),
                    CEDAR.to_string()
                ],
                vec![KESTREL.to_string(), JUNIPER.to_string()],
            )
        );
        assert_eq!(f.highlighted(), HARBOUR);
        let text = screen(&f);
        assert!(
            text.iter()
                .any(|l| l == &format!("▸ Harbour - El Faro 2 {TODAY_ISO} 0d")),
            "{text:#?}"
        );
        assert!(
            text.iter()
                .any(|l| l == &format!("{TODAY_ISO} 340 18 market 0")),
            "{text:#?}"
        );

        for source in ["Beans", "Beans/"] {
            assert_eq!(cached(&f, source), [AMBER, BLUE, CEDAR, HARBOUR]);
        }
        no_recent_options();
    }
}

/// The screen can open before any form has listed the folder. A restock then
/// makes no cache entry, because one holding only the restocked name would be
/// offered as the whole shelf when a later listing fails.
#[tokio::test]
async fn restock_from_the_archive_makes_no_cache_entry_from_nothing() {
    let _home = StateHome::new().await;
    for mut f in Fixture::both(&beans()) {
        f.open_beans().await;
        f.restock(HARBOUR).await;

        assert_eq!(f.status(), None);
        assert!(f.exists(&shelf_path(HARBOUR)));
        for source in ["Beans", "Beans/"] {
            assert_eq!(f.cache.get(source), None, "{source}");
        }
    }
}

#[tokio::test]
async fn restock_on_the_shelf_closes_the_open_row_and_moves_nothing() {
    let _home = StateHome::new().await;
    for mut f in Fixture::both(&beans()) {
        seed_cache(&mut f);
        f.open_beans().await;
        f.restock(AMBER).await;

        assert!(f.prompt().is_none());
        assert_eq!(f.status(), None);
        assert!(!f.exists(&archive_path(AMBER)));
        let note = f.read(&shelf_path(AMBER));
        assert!(note.contains("bags: 3\n"), "{note}");
        assert!(
            note.contains(&format!("last_removed: {TODAY_ISO}\n")),
            "{note}"
        );
        assert!(
            note.contains(&format!(
                "| 2026-10-11 | 2026-10-01 | 250 | 22 | web | {TODAY_ISO} |\n| {TODAY_ISO} |  | 250 | 22 | web |  |"
            )),
            "{note}"
        );

        assert_eq!(f.names().0, [BLUE, AMBER, CEDAR]);
        assert_eq!(f.highlighted(), AMBER);
        let text = screen(&f);
        assert!(
            text.iter()
                .any(|l| l == &format!("▸ Amber Hill 3 {TODAY_ISO} 0d")),
            "{text:#?}"
        );
        assert!(
            text.iter()
                .any(|l| l == &format!("2026-10-11 2026-10-01 250 22 web {TODAY_ISO} 60")),
            "{text:#?}"
        );
        // Not from the archive, so the cache is left as it was.
        assert_eq!(cached(&f, "Beans"), [AMBER, BLUE, CEDAR]);
        no_recent_options();
    }
}

#[tokio::test]
async fn a_refused_date_keeps_the_prompt_with_the_reason() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&beans());
    f.open_beans().await;
    let before = f.snapshot();
    f.select(AMBER);
    f.act(char('a')).await;
    for _ in 0..10 {
        f.press(key(KeyCode::Backspace));
    }
    // Before the open row's `added`.
    for c in "2026-10-01".chars() {
        f.press(char(c));
    }
    f.act(key(KeyCode::Enter)).await;
    let Some(ShelfPrompt::ArchiveDate(prompt)) = f.prompt() else {
        panic!("the prompt closed");
    };
    assert_eq!(prompt.buffer, "2026-10-01");
    let error = prompt.error.clone().unwrap();
    assert!(error.contains("before 2026-10-11"), "{error}");
    assert_eq!(f.snapshot(), before);
    assert_eq!(f.status(), None);
}

/// Below the restock overlay's floor, `r` opens nothing and says why, as the
/// dropdown's D7 prompt does.
#[tokio::test]
async fn r_in_a_terminal_too_small_says_why_and_opens_nothing() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&beans());
    f.open_beans().await;
    let before = f.snapshot();
    f.select(AMBER);
    f.run(pour::tui::shelf_screen::ScreenAction::OpenRestock {
        name: AMBER.into(),
        fits: false,
    })
    .await;
    assert!(f.prompt().is_none());
    assert_eq!(f.status(), Some(pour::tui::form::shelf::too_small()));
    assert_eq!(f.snapshot(), before);
}

#[tokio::test]
async fn a_find_refusal_opens_nothing_and_goes_on_the_status_line() {
    let _home = StateHome::new().await;
    let mut files = beans();
    files.push((archive_path(AMBER), beans()[0].1.clone()));
    let mut f = Fixture::fs(&files);
    f.open_beans().await;
    let before = f.snapshot();
    let names = f.names();
    f.select(AMBER);
    f.act(char('r')).await;
    assert!(f.prompt().is_none());
    let status = f.status().unwrap();
    assert!(status.contains("the name is in both folders"), "{status}");
    assert_eq!(f.names(), names);
    assert_eq!(f.snapshot(), before);
}

/// Obsidian can 404 a note it hasn't yet seen moved. The read after an
/// archive is tried again, so the note lands in the archive as read.
#[tokio::test]
async fn the_read_after_an_archive_retries_a_404_from_a_lagging_api() {
    let _home = StateHome::new().await;
    let lagging: fn(&Path) -> Obsidian = |root| {
        let moved = root.join(archive_path(AMBER));
        let lagged = std::sync::atomic::AtomicBool::new(false);
        Obsidian::over(root, move |r: &Request| {
            let path = crate::obsidian::percent_decode(&r.path);
            let first = r.method == "GET"
                && path == format!("/vault/{}", archive_path(AMBER))
                && moved.exists()
                && !lagged.swap(true, std::sync::atomic::Ordering::SeqCst);
            first.then_some(Reply::Status(404))
        })
    };
    let mut f = Fixture::new(&beans(), Some(lagging));
    f.open_beans().await;
    f.archive(AMBER).await;

    assert_eq!(f.status(), None);
    assert!(f.exists(&archive_path(AMBER)));
    let archived = &f.lists().archived;
    let amber = archived.iter().find(|n| n.name == AMBER).unwrap();
    assert!(
        matches!(amber.read, pour::tui::shelf_screen::load::NoteRead::Read(_)),
        "{:?}",
        amber.read
    );
    let gets = f
        .requests()
        .iter()
        .filter(|r| {
            crate::obsidian::percent_decode(r) == format!("GET /vault/{}", archive_path(AMBER))
        })
        .count();
    // `find` looks there before the move, then the read 404s once and the
    // retry reads it.
    assert_eq!(gets, 3);
}

#[tokio::test]
async fn a_partly_written_archive_leaves_the_note_on_the_shelf() {
    let _home = StateHome::new().await;
    let put_500: fn(&Path) -> Obsidian = |root| {
        Obsidian::over(root, |r: &Request| {
            (r.method == "PUT").then_some(Reply::Status(500))
        })
    };
    let mut f = Fixture::new(&beans(), Some(put_500));
    seed_cache(&mut f);
    f.open_beans().await;
    f.archive(AMBER).await;

    assert!(f.prompt().is_none());
    let status = f.status().unwrap();
    assert!(
        status.contains("may be marked archived while still on the shelf"),
        "{status}"
    );
    assert!(f.names().0.contains(&AMBER.to_string()));
    assert!(!f.names().1.contains(&AMBER.to_string()));
    assert_eq!(f.highlighted(), AMBER);
    assert!(f.exists(&shelf_path(AMBER)));
    assert_eq!(cached(&f, "Beans"), [AMBER, BLUE, CEDAR]);
}

#[cfg(unix)]
#[tokio::test]
async fn an_archive_whose_move_fails_leaves_the_note_on_the_shelf() {
    use std::os::unix::fs::PermissionsExt;

    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&beans());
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
    f.archive(AMBER).await;
    chmod(0o755);

    let status = f.status().unwrap();
    assert!(
        status.contains("is marked archived but is still on the shelf"),
        "{status}"
    );
    assert!(f.names().0.contains(&AMBER.to_string()));
    assert!(!f.names().1.contains(&AMBER.to_string()));
    assert!(f.read(&shelf_path(AMBER)).contains("status: archived\n"));
    assert_eq!(cached(&f, "Beans"), [AMBER, BLUE, CEDAR]);
    // The pane shows what the rewrite wrote: the row is closed.
    let text = screen(&f);
    assert!(
        text.iter()
            .any(|l| l == &format!("2026-10-11 2026-10-01 250 22 web {TODAY_ISO} 60")),
        "{text:#?}"
    );
}

#[tokio::test]
async fn a_restock_with_no_row_written_shows_the_note_on_the_shelf() {
    let _home = StateHome::new().await;
    // The move back works on disk; the rewrite's PUT is refused.
    let put_400: fn(&Path) -> Obsidian = |root| {
        Obsidian::over(root, |r: &Request| {
            (r.method == "PUT").then_some(Reply::Status(400))
        })
    };
    let mut f = Fixture::new(&beans(), Some(put_400));
    seed_cache(&mut f);
    f.open_beans().await;
    let archived = f.read(&archive_path(HARBOUR));
    f.restock(HARBOUR).await;

    assert!(f.prompt().is_none());
    let status = f.status().unwrap();
    assert!(
        status.contains("is back on the shelf, without a new row"),
        "{status}"
    );
    assert_eq!(f.read(&shelf_path(HARBOUR)), archived);
    assert!(f.names().0.contains(&HARBOUR.to_string()));
    assert!(!f.names().1.contains(&HARBOUR.to_string()));
    assert_eq!(f.highlighted(), HARBOUR);
    assert_eq!(cached(&f, "Beans"), [AMBER, BLUE, CEDAR, HARBOUR]);
}

#[tokio::test]
async fn a_restock_typed_value_joins_its_options() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&beans());
    f.open_beans().await;
    f.select(HARBOUR);
    f.act(char('r')).await;
    // `added`, roast date, grams, price, then the shop.
    for _ in 0..4 {
        f.press(key(KeyCode::Down));
    }
    for c in "stall".chars() {
        f.press(char(c));
    }
    let Some(ShelfPrompt::Restock(overlay)) = f.prompt() else {
        panic!("no overlay");
    };
    assert_eq!(overlay.form.field_values["shop"], "stall");
    while !matches!(f.prompt(), Some(ShelfPrompt::Restock(o)) if o.form.active_field == o.rows.len())
    {
        f.press(key(KeyCode::Down));
    }
    f.act(key(KeyCode::Enter)).await;
    assert!(
        f.read(&shelf_path(HARBOUR)).contains("| market |"),
        "the old row"
    );
    assert!(
        f.read(&shelf_path(HARBOUR)).contains("| stall |  |"),
        "the new row"
    );
    let shop = &f.app.config.templates.as_ref().unwrap()["bean"].fields[3];
    assert_eq!(shop.options.as_deref().unwrap(), ["market", "web", "stall"]);
}

// ─── The same prompts as the dropdown ───────────────────────────────────────

/// The refusal the form shows for `removed` typed into `Ctrl+D`'s prompt,
/// and for `roast` typed into the restock overlay's roast date.
async fn form_refusals(removed: &str, roast: &str) -> (String, String) {
    let mut f = Fixture::fs(&beans());
    f.app.selected_module = f.app.module_keys.iter().position(|k| k == "brew").unwrap();
    f.app.form_state = f.app.init_form("brew");
    f.app.screen = Screen::Form;
    pour::tui::fetch_dynamic_options(&mut f.app, "brew", &mut f.cache, crate::TODAY).await;
    let form = f.app.form_state.as_mut().unwrap();
    form.active_field = 1;
    form.active_config_idx = Some(0);
    form.dropdown_open = true;
    form.field_values.insert("bean".into(), AMBER.into());

    let press = |f: &mut Fixture, k| handle_key(&mut f.app, k);
    press(
        &mut f,
        crossterm::event::KeyEvent::new(
            KeyCode::Char('d'),
            crossterm::event::KeyModifiers::CONTROL,
        ),
    );
    for _ in 0..10 {
        press(&mut f, key(KeyCode::Backspace));
    }
    for c in removed.chars() {
        press(&mut f, char(c));
    }
    let FormAction::Shelf(action) = press(&mut f, key(KeyCode::Enter)) else {
        panic!("the date prompt sent nothing");
    };
    pour::tui::handle_shelf_action(&mut f.app, &mut f.cache, action).await;
    let Some(ShelfPrompt::ArchiveDate(prompt)) = &f.app.form_state.as_ref().unwrap().shelf_prompt
    else {
        panic!("the date prompt closed");
    };
    let date = prompt.error.clone().unwrap();

    let action = pour::tui::form::shelf::ShelfAction::OpenRestock {
        field_name: "bean".into(),
        name: AMBER.into(),
    };
    f.app.form_state.as_mut().unwrap().shelf_prompt = None;
    pour::tui::handle_shelf_action(&mut f.app, &mut f.cache, action).await;
    press(&mut f, key(KeyCode::Down));
    for c in roast.chars() {
        press(&mut f, char(c));
    }
    let action = loop {
        match press(&mut f, key(KeyCode::Down)) {
            FormAction::None => {}
            other => panic!("{other:?}"),
        }
        let Some(ShelfPrompt::Restock(o)) = &f.app.form_state.as_ref().unwrap().shelf_prompt else {
            panic!("no overlay");
        };
        if o.form.active_field == o.rows.len() {
            let FormAction::Shelf(action) = press(&mut f, key(KeyCode::Enter)) else {
                panic!("the overlay sent nothing");
            };
            break action;
        }
    };
    pour::tui::handle_shelf_action(&mut f.app, &mut f.cache, action).await;
    let Some(ShelfPrompt::Restock(o)) = &f.app.form_state.as_ref().unwrap().shelf_prompt else {
        panic!("the overlay closed");
    };
    (date, o.form.error_message.clone().unwrap())
}

/// The same, on the shelf screen.
async fn screen_refusals(removed: &str, roast: &str) -> (String, String) {
    let mut f = Fixture::fs(&beans());
    f.open_beans().await;
    f.select(AMBER);
    f.act(char('a')).await;
    for _ in 0..10 {
        f.press(key(KeyCode::Backspace));
    }
    for c in removed.chars() {
        f.press(char(c));
    }
    f.act(key(KeyCode::Enter)).await;
    let Some(ShelfPrompt::ArchiveDate(prompt)) = f.prompt() else {
        panic!("the date prompt closed");
    };
    let date = prompt.error.clone().unwrap();

    f.press(key(KeyCode::Esc));
    f.act(char('r')).await;
    f.press(key(KeyCode::Down));
    for c in roast.chars() {
        f.press(char(c));
    }
    while !matches!(f.prompt(), Some(ShelfPrompt::Restock(o)) if o.form.active_field == o.rows.len())
    {
        f.press(key(KeyCode::Down));
    }
    f.act(key(KeyCode::Enter)).await;
    let Some(ShelfPrompt::Restock(o)) = f.prompt() else {
        panic!("the overlay closed");
    };
    (date, o.form.error_message.clone().unwrap())
}

#[tokio::test]
async fn the_screen_and_the_dropdown_refuse_the_same_inputs_the_same_way() {
    let _home = StateHome::new().await;
    // Not dates the operations take: neither message holds today, so the
    // form's wall-clock today and the screen's pinned one give the same.
    let (removed, roast) = ("2026-02-30", "03/05/26");
    let form = form_refusals(removed, roast).await;
    let screen = screen_refusals(removed, roast).await;
    assert_eq!(form, screen);
    assert!(form.0.contains("\"2026-02-30\" is not a date"), "{form:?}");
    assert!(form.1.starts_with("Roast date: "), "{form:?}");
}
