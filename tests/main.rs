use std::path::Path;
use std::process::{Command, Output};

use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyEventState, KeyModifiers};

#[test]
fn handles_press_events_only() {
    let press = KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE);
    assert!(pour::should_handle_key_event(press));

    let repeat = KeyEvent {
        code: KeyCode::Enter,
        modifiers: KeyModifiers::NONE,
        kind: KeyEventKind::Repeat,
        state: KeyEventState::empty(),
    };
    assert!(!pour::should_handle_key_event(repeat));

    let release = KeyEvent {
        code: KeyCode::Enter,
        modifiers: KeyModifiers::NONE,
        kind: KeyEventKind::Release,
        state: KeyEventState::empty(),
    };
    assert!(!pour::should_handle_key_event(release));
}

// ── Ctrl+J read as Enter ────────────────────────────────────────────────────
//
// A terminal that sends Shift+Enter as a line feed reaches crossterm as
// `Char('j')` with CONTROL. `run_loop` passes every real key event through
// `ctrl_j_as_enter` before dispatching it.

fn key_with(code: KeyCode, modifiers: KeyModifiers) -> KeyEvent {
    KeyEvent::new(code, modifiers)
}

#[test]
fn ctrl_j_becomes_a_plain_enter_whatever_shift_says() {
    let ctrl = KeyModifiers::CONTROL;
    let ctrl_shift = KeyModifiers::CONTROL | KeyModifiers::SHIFT;
    for (code, modifiers) in [
        (KeyCode::Char('j'), ctrl),
        (KeyCode::Char('j'), ctrl_shift),
        (KeyCode::Char('J'), ctrl),
        (KeyCode::Char('J'), ctrl_shift),
    ] {
        let out = pour::ctrl_j_as_enter(key_with(code, modifiers));
        assert_eq!(
            out,
            key_with(KeyCode::Enter, KeyModifiers::NONE),
            "{code:?} with {modifiers:?}"
        );
        assert_eq!(out.kind, KeyEventKind::Press);
    }
}

#[test]
fn ctrl_j_keeps_its_kind_so_a_release_is_still_dropped() {
    let release = KeyEvent {
        code: KeyCode::Char('j'),
        modifiers: KeyModifiers::CONTROL,
        kind: KeyEventKind::Release,
        state: KeyEventState::empty(),
    };
    let out = pour::ctrl_j_as_enter(release);
    assert_eq!(out.code, KeyCode::Enter);
    assert_eq!(out.modifiers, KeyModifiers::NONE);
    assert_eq!(out.kind, KeyEventKind::Release);
    assert!(!pour::should_handle_key_event(out));
}

/// Plain `j` is also what a paste expands to: `run_loop` builds each pasted
/// char with no modifiers, so a pasted `j` stays a `j`.
#[test]
fn other_j_keys_pass_through_unchanged() {
    for (code, modifiers) in [
        (KeyCode::Char('j'), KeyModifiers::NONE),
        (KeyCode::Char('J'), KeyModifiers::SHIFT),
        (KeyCode::Char('j'), KeyModifiers::ALT),
        (
            KeyCode::Char('j'),
            KeyModifiers::CONTROL | KeyModifiers::ALT,
        ),
        (
            KeyCode::Char('J'),
            KeyModifiers::CONTROL | KeyModifiers::ALT | KeyModifiers::SHIFT,
        ),
        (KeyCode::Char('k'), KeyModifiers::CONTROL),
        (KeyCode::Enter, KeyModifiers::SHIFT),
    ] {
        let ev = key_with(code, modifiers);
        assert_eq!(pour::ctrl_j_as_enter(ev), ev, "{code:?} with {modifiers:?}");
    }
}

// ── The binary's first-argument flags ───────────────────────────────────────
//
// These run the built `pour` binary. Each child gets its own empty `POUR_HOME`
// and a `POUR_CONFIG` the test controls, so nothing reads the user's state. The
// binary carries the `test-guard` feature, so a child that reached
// `paths::pour_home()` without `POUR_HOME` would panic.

/// Run `pour <args>` with `POUR_HOME` at `home` and `POUR_CONFIG` at `config`.
fn pour(args: &[&str], home: &Path, config: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_pour"))
        .args(args)
        .env("POUR_HOME", home)
        .env("POUR_CONFIG", config)
        .env_remove("POUR_API_KEY")
        .env_remove("POUR_MOBILE_TOKEN")
        .output()
        .expect("spawn pour")
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// A config path that doesn't exist and one that holds invalid TOML.
fn broken_configs(dir: &Path) -> Vec<std::path::PathBuf> {
    let missing = dir.join("missing.toml");
    let garbled = dir.join("garbled.toml");
    std::fs::write(&garbled, "[vault\nthis is not toml = = =\n").unwrap();
    vec![missing, garbled]
}

#[test]
fn version_and_help_flags_succeed_without_a_config() {
    let configs = tempfile::tempdir().unwrap();
    for config in broken_configs(configs.path()) {
        for flag in ["--version", "-V", "--help", "-h"] {
            let home = tempfile::tempdir().unwrap();
            let out = pour(&[flag], home.path(), &config);

            assert!(
                out.status.success(),
                "pour {flag} with config {} exited {:?}, stderr: {}",
                config.display(),
                out.status.code(),
                stderr(&out)
            );
            assert_eq!(stderr(&out), "", "pour {flag} wrote to stderr");

            let text = stdout(&out);
            if flag == "--version" || flag == "-V" {
                assert_eq!(text, format!("pour {}\n", env!("CARGO_PKG_VERSION")));
            } else {
                for form in [
                    "pour <module> <field> [value]",
                    "pour <module>",
                    "pour init",
                    "pour serve",
                    "pour shelf [<template>]",
                    "--version",
                    "--help",
                    "Open the dashboard",
                ] {
                    assert!(text.contains(form), "help lacks {form:?}:\n{text}");
                }
                for line in text.lines() {
                    let width = line.chars().count();
                    assert!(width <= 80, "{width} columns, wraps at 80: {line:?}");
                }
            }

            let written: Vec<_> = std::fs::read_dir(home.path()).unwrap().collect();
            assert!(written.is_empty(), "pour {flag} wrote under POUR_HOME");
        }
    }
}

#[test]
fn an_unknown_first_flag_is_a_usage_error() {
    let configs = tempfile::tempdir().unwrap();
    let config = &broken_configs(configs.path())[0];
    for flag in ["--bogus", "-v", "-"] {
        let home = tempfile::tempdir().unwrap();
        let out = pour(&[flag], home.path(), config);
        let err = stderr(&out);

        assert_eq!(out.status.code(), Some(1), "pour {flag}: {err}");
        assert!(
            err.contains(&format!("'{flag}'")),
            "stderr names no flag: {err}"
        );
        assert!(
            err.contains("pour --help"),
            "stderr lacks the pointer: {err}"
        );
        assert!(!err.contains("unknown module"), "stderr: {err}");
        assert_eq!(stdout(&out), "");
    }
}

#[test]
fn serve_keeps_its_own_flag_error() {
    let configs = tempfile::tempdir().unwrap();
    let config = &broken_configs(configs.path())[0];
    let home = tempfile::tempdir().unwrap();
    let out = pour(&["serve", "--bogus"], home.path(), config);
    let err = stderr(&out);

    assert_eq!(out.status.code(), Some(1), "{err}");
    assert!(err.contains("pour serve: unknown flag '--bogus'"), "{err}");
}

#[test]
fn a_dash_argument_after_a_module_is_a_value_not_a_flag() {
    let vault = tempfile::tempdir().unwrap();
    std::fs::create_dir(vault.path().join("daily")).unwrap();
    let note = vault.path().join("daily").join("today.md");
    std::fs::write(&note, "---\nwater: 10\n---\n\nbody\n").unwrap();

    let base = vault.path().to_str().unwrap().replace('\\', "\\\\");
    let toml = format!(
        "[vault]\nbase_path = \"{base}\"\n\n\
         [modules.habit]\nmode = \"update\"\npath = \"daily/today.md\"\n\n\
         [[modules.habit.fields]]\nname = \"water\"\nfield_type = \"counter\"\nprompt = \"Water\"\n"
    );
    let configs = tempfile::tempdir().unwrap();
    let config = configs.path().join("config.toml");
    std::fs::write(&config, toml).unwrap();

    let home = tempfile::tempdir().unwrap();
    let out = pour(&["habit", "water", "-8"], home.path(), &config);

    assert!(
        out.status.success(),
        "pour habit water -8 exited {:?}, stderr: {}",
        out.status.code(),
        stderr(&out)
    );
    let written = std::fs::read_to_string(&note).unwrap();
    assert!(written.contains("water: 2\n"), "note after -8:\n{written}");
}

// ── `pour shelf` arguments ──────────────────────────────────────────────────
//
// Each case exits 1 before the TUI opens, so the child never needs a
// terminal. The vault path is never reached.

const SHELF_CONFIG: &str = r#"
[vault]
base_path = "/nonexistent/vault"

[modules.brew]
mode = "create"
path = "Brews/brew.md"

[[modules.brew.fields]]
name = "bean"
field_type = "dynamic_select"
prompt = "Bean"
source = "Beans"
allow_create = true
create_template = "bean"

[[modules.brew.fields]]
name = "grinder"
field_type = "dynamic_select"
prompt = "Grinder"
source = "Grinders"
allow_create = true
create_template = "grinder"

[templates.bean]
path = "Beans/{{name}}.md"

[[templates.bean.fields]]
name = "price"
field_type = "number"
prompt = "Price"

[templates.bean.archive]
folder = "archive"
restock = ["price"]

[templates.grinder]
path = "Grinders/{{name}}.md"

[[templates.grinder.fields]]
name = "brand"
field_type = "text"
prompt = "Brand"
"#;

/// Run `pour shelf <args>` against `toml`, expecting exit 1 and nothing on
/// stdout. Returns stderr.
fn shelf_fails(toml: &str, args: &[&str]) -> String {
    let configs = tempfile::tempdir().unwrap();
    let config = configs.path().join("config.toml");
    std::fs::write(&config, toml).unwrap();
    let home = tempfile::tempdir().unwrap();
    let mut all = vec!["shelf"];
    all.extend_from_slice(args);
    let out = pour(&all, home.path(), &config);
    let err = stderr(&out);
    assert_eq!(out.status.code(), Some(1), "pour {all:?}: {err}");
    assert_eq!(stdout(&out), "", "pour {all:?}");
    err
}

#[test]
fn shelf_refuses_a_name_that_is_not_a_template_with_a_shelf() {
    // Not a template at all, and a template with no archive table.
    for name in ["nope", "grinder"] {
        let err = shelf_fails(SHELF_CONFIG, &[name]);
        assert!(err.starts_with("pour shelf: "), "{err}");
        assert!(err.contains(&format!("'{name}'")), "{err}");
        assert!(err.contains("templates with a shelf: bean"), "{err}");
    }
}

#[test]
fn shelf_refuses_a_second_argument() {
    let err = shelf_fails(SHELF_CONFIG, &["bean", "extra"]);
    assert!(err.contains("'extra'"), "{err}");
    assert!(err.contains("pour --help"), "{err}");
}

#[test]
fn shelf_with_no_shelf_in_the_config_says_why() {
    let toml = SHELF_CONFIG.replace("[templates.bean.archive]", "[templates.bean.unused]");
    let err = shelf_fails(&toml, &[]);
    assert!(
        err.contains("no template with an archive table is named by"),
        "{err}"
    );
}

/// A lone `\` is the one `source` that loads and normalizes to the vault
/// root, which `pour shelf` doesn't list. It says so, naming the field.
#[test]
fn shelf_explains_a_source_at_the_vault_root() {
    let toml = SHELF_CONFIG.replace("source = \"Beans\"", "source = '\\'");
    for args in [&[][..], &["bean"][..]] {
        let err = shelf_fails(&toml, args);
        assert!(err.starts_with("pour shelf: no shelf to show: "), "{err}");
        assert!(
            err.contains("field 'bean' in module 'brew' has source = '\\', the vault root"),
            "{err}"
        );
        assert!(!err.contains("no template with an archive table"), "{err}");
    }
}

/// `pour shelf <template>` names the root field when that template has no
/// other, while other templates still have shelves.
#[test]
fn shelf_explains_a_template_whose_only_field_is_at_the_vault_root() {
    let toml = format!(
        "{SHELF_CONFIG}{}",
        r#"
[[modules.brew.fields]]
name = "leaf"
field_type = "dynamic_select"
prompt = "Leaf"
source = '\'
allow_create = true
create_template = "tea"

[templates.tea]
path = "{{name}}.md"

[[templates.tea.fields]]
name = "origin"
field_type = "text"
prompt = "Origin"

[templates.tea.archive]
folder = "archive"
restock = []
"#
    );
    let err = shelf_fails(&toml, &["tea"]);
    assert!(err.starts_with("pour shelf: 'tea' has no shelf: "), "{err}");
    assert!(
        err.contains("field 'leaf' in module 'brew' has source = '\\', the vault root"),
        "{err}"
    );
    assert!(err.contains("templates with a shelf: bean"), "{err}");
}

#[test]
fn shelf_with_a_config_that_fails_to_load_prints_the_load_error() {
    let configs = tempfile::tempdir().unwrap();
    for config in broken_configs(configs.path()) {
        let home = tempfile::tempdir().unwrap();
        let out = pour(&["shelf"], home.path(), &config);
        let err = stderr(&out);
        assert_eq!(out.status.code(), Some(1), "{err}");
        assert!(err.starts_with("pour: "), "{err}");
        assert!(!err.contains("pour shelf:"), "{err}");
    }
}

#[test]
fn shelf_wins_over_a_module_keyed_shelf() {
    // `pour shelf` is the screen, so a module named `shelf` isn't opened,
    // even when the config has no shelf to show.
    let toml = SHELF_CONFIG.replace("[templates.bean.archive]", "[templates.bean.unused]")
        + "\n[modules.shelf]\nmode = \"create\"\npath = \"Shelf/s.md\"\n\n[[modules.shelf.fields]]\nname = \"note\"\nfield_type = \"text\"\nprompt = \"Note\"\n";
    let err = shelf_fails(&toml, &[]);
    assert!(err.contains("pour shelf: no shelf to show"), "{err}");
}
