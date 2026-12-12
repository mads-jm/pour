//! Central resolver for every user-data path Pour writes.
//!
//! All files live under a single root (`POUR_HOME`, defaulting to `~/.pour/`):
//!
//! ```text
//! ~/.pour/
//!   config.toml
//!   secrets.toml
//!   presets.json
//!   cache/
//!     state.json
//!     recent_options.json
//!     history.jsonl
//!     history-summary.json
//! ```
//!
//! `POUR_CONFIG` still overrides the `config.toml` location (tests rely on
//! this), in which case `secrets.toml` sits beside the overridden config.

use std::path::PathBuf;

/// Root directory for all Pour state. Respects `POUR_HOME`, otherwise
/// `~/.pour/`. Falls back to `./.pour` if the home directory cannot be
/// resolved.
///
/// # Panics
///
/// Under `cargo test`, if `POUR_HOME` is unset or empty. A test that forgot to
/// isolate itself fails here instead of writing to the developer's `~/.pour/`.
/// The check is the `test-guard` feature, which only the crate's dev-dependency
/// on itself enables, so `cargo build`, `cargo run` and `cargo install` leave it
/// out. An environment check can't do this job: Cargo sets
/// `CARGO_TARGET_TMPDIR` while compiling tests, not while running them.
pub fn pour_home() -> PathBuf {
    if let Ok(env_path) = std::env::var("POUR_HOME")
        && !env_path.is_empty()
    {
        return PathBuf::from(env_path);
    }
    if cfg!(feature = "test-guard") {
        panic!(
            "POUR_HOME is unset in a build with the `test-guard` feature — \
             refusing to fall through to ~/.pour/. A test that touches state \
             must bind a `StateHome` (tests/common/mod.rs)."
        );
    }
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".pour")
}

/// Path to `config.toml`. `POUR_CONFIG` takes precedence over `POUR_HOME`.
pub fn config_path() -> PathBuf {
    if let Ok(env_path) = std::env::var("POUR_CONFIG")
        && !env_path.is_empty()
    {
        return PathBuf::from(env_path);
    }
    pour_home().join("config.toml")
}

/// Path to `secrets.toml` (always sibling of `config.toml`).
pub fn secrets_path() -> PathBuf {
    config_path()
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."))
        .join("secrets.toml")
}

/// Path to `presets.json`. Lives at the root of `pour_home()` — user-curated,
/// not ephemeral.
pub fn presets_path() -> PathBuf {
    pour_home().join("presets.json")
}

/// Path to `field_presets.json`. Stores per-field presets for
/// `composite_array` fields, keyed by `"<module>.<field>"`. User-curated,
/// not ephemeral.
pub fn field_presets_path() -> PathBuf {
    pour_home().join("field_presets.json")
}

/// Directory for ephemeral/regenerable cache files.
pub fn cache_dir() -> PathBuf {
    pour_home().join("cache")
}

/// Path to `state.json` (dynamic-select cache).
pub fn state_path() -> PathBuf {
    cache_dir().join("state.json")
}

/// Path to `recent_options.json`: when each `order = "recent"` field last
/// picked each option, keyed `"<module>.<field>"`.
pub fn recent_options_path() -> PathBuf {
    cache_dir().join("recent_options.json")
}

/// Path to `history.jsonl` (capture log).
pub fn history_path() -> PathBuf {
    cache_dir().join("history.jsonl")
}

/// Path to `history-summary.json` (precomputed dashboard stats).
pub fn history_summary_path() -> PathBuf {
    cache_dir().join("history-summary.json")
}
