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
                    "--version",
                    "--help",
                    "Open the dashboard",
                ] {
                    assert!(text.contains(form), "help lacks {form:?}:\n{text}");
                }
                assert!(!text.contains("shelf"), "help mentions shelf:\n{text}");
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
