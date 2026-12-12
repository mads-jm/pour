//! Keys on the picker and the shelf, and the way out.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use pour::app::Screen;
use pour::tui::form::shelf::ShelfPrompt;
use pour::tui::shelf_screen::{Origin, ScreenAction, ShelfKey};

use crate::common::StateHome;
use crate::{AMBER, BLUE, Fixture, HARBOUR, TODAY_ISO, beans, char, key};

#[tokio::test]
async fn the_picker_moves_and_opens_the_highlighted_shelf() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&beans());
    f.start(&[], Origin::Cli).await;
    assert_eq!(f.app.screen, Screen::Shelf);
    let state = f.app.shelf.as_ref().unwrap();
    assert!(state.open.is_none());
    assert_eq!(state.shelves.len(), 3);

    f.press(key(KeyCode::Up));
    assert_eq!(f.app.shelf.as_ref().unwrap().picked, 0);
    for _ in 0..5 {
        f.press(key(KeyCode::Down));
    }
    assert_eq!(f.app.shelf.as_ref().unwrap().picked, 2);
    f.press(key(KeyCode::Up));
    assert_eq!(
        f.press(key(KeyCode::Enter)),
        ShelfKey::Run(ScreenAction::Open(1))
    );
    f.run(ScreenAction::Open(1)).await;
    assert_eq!(f.open().shelf.label(), "bean · Gifts");
    assert_eq!(f.names().0, ["Pine Gap"]);
}

#[tokio::test]
async fn one_shelf_opens_directly_with_no_picker() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&beans());
    f.start(&["tea"], Origin::Cli).await;
    assert_eq!(f.open().shelf.label(), "tea");
    assert_eq!(f.names().0, ["Sencha"]);
}

#[tokio::test]
async fn q_on_a_shelf_goes_back_to_the_picker_then_quits_from_pour_shelf() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&beans());
    f.open_beans().await;
    assert_eq!(f.press(char('q')), ShelfKey::None);
    assert!(
        f.app.shelf.as_ref().unwrap().open.is_none(),
        "back on the picker"
    );
    assert_eq!(f.press(key(KeyCode::Esc)), ShelfKey::Quit);
}

#[tokio::test]
async fn q_on_the_only_shelf_quits_from_pour_shelf() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&beans());
    f.start(&["tea"], Origin::Cli).await;
    assert_eq!(f.press(char('q')), ShelfKey::Quit);
}

#[tokio::test]
async fn from_the_dashboard_q_returns_there() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&beans());
    f.start(&["tea"], Origin::Dashboard).await;
    assert_eq!(f.press(key(KeyCode::Esc)), ShelfKey::Dashboard);
    assert_eq!(f.app.screen, Screen::Dashboard);
    assert!(f.app.shelf.is_none());

    // With several shelves, the picker first.
    f.start(&[], Origin::Dashboard).await;
    f.run(ScreenAction::Open(2)).await;
    assert_eq!(f.press(char('q')), ShelfKey::None);
    assert_eq!(f.press(char('q')), ShelfKey::Dashboard);
    assert_eq!(f.app.screen, Screen::Dashboard);
}

#[tokio::test]
async fn a_on_the_dashboard_opens_the_picker_without_a_request() {
    let _home = StateHome::new().await;
    let mut f = Fixture::api(&beans());
    let action = pour::tui::handle_event(&mut f.app, char('a'));
    assert_eq!(action, pour::tui::Action::ShelfScreen(ScreenAction::Enter));
    f.run(ScreenAction::Enter).await;
    assert_eq!(f.app.screen, Screen::Shelf);
    let state = f.app.shelf.as_ref().unwrap();
    assert_eq!(state.origin, Origin::Dashboard);
    assert_eq!(state.shelves.len(), 3);
    assert!(state.open.is_none());
    assert_eq!(f.requests(), Vec::<String>::new());
}

#[tokio::test]
async fn up_and_down_run_through_the_shelf_then_the_archive() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&beans());
    f.open_beans().await;
    let mut seen = vec![f.highlighted()];
    for _ in 0..8 {
        f.press(key(KeyCode::Down));
        seen.push(f.highlighted());
    }
    seen.dedup();
    let (shelf, archived) = f.names();
    assert_eq!(seen, [shelf, archived].concat());
    for _ in 0..8 {
        f.press(key(KeyCode::Up));
    }
    assert_eq!(f.highlighted(), BLUE);
}

#[tokio::test]
async fn a_opens_the_date_prompt_on_an_on_shelf_note_only() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&beans());
    f.open_beans().await;
    f.select(HARBOUR);
    assert_eq!(f.press(char('a')), ShelfKey::None);
    assert!(
        f.prompt().is_none(),
        "an archived note isn't archived again"
    );

    f.select(AMBER);
    f.press(char('a'));
    let Some(ShelfPrompt::ArchiveDate(prompt)) = f.prompt() else {
        panic!("no date prompt");
    };
    assert_eq!(prompt.name, AMBER);
    assert_eq!(prompt.label, "finished");
    assert_eq!(prompt.buffer, TODAY_ISO);
    assert_eq!(prompt.cursor, TODAY_ISO.len());

    // The prompt takes every key: `Down` and `q` edit it, `Esc` closes it.
    f.press(key(KeyCode::Down));
    assert_eq!(f.press(char('q')), ShelfKey::None);
    assert_eq!(f.highlighted(), AMBER);
    let before = f.snapshot();
    f.press(key(KeyCode::Esc));
    assert!(f.prompt().is_none());
    assert_eq!(f.snapshot(), before);
}

#[tokio::test]
async fn r_on_any_note_asks_to_find_it() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&beans());
    f.open_beans().await;
    for name in [AMBER, HARBOUR] {
        f.select(name);
        assert_eq!(
            f.press(char('r')),
            ShelfKey::Run(ScreenAction::OpenRestock {
                name: name.to_string(),
                fits: true,
            })
        );
    }
}

#[tokio::test]
async fn ctrl_letters_do_nothing() {
    let _home = StateHome::new().await;
    let mut f = Fixture::fs(&beans());
    f.open_beans().await;
    f.select(AMBER);
    for c in ['a', 'r', 'q'] {
        let pressed = f.press(KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL));
        assert_eq!(pressed, ShelfKey::None);
    }
    assert!(f.prompt().is_none());
}
