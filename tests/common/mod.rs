//! Shared helpers for tests that reach Pour's state directory.

// Each test binary compiles this module and uses its own subset.
#![allow(dead_code)]

use tokio::sync::{Mutex, MutexGuard};

/// Serializes every test in a binary that depends on `POUR_HOME`. The variable
/// is process-global, so a test that skips the lock reads whichever home
/// another test has set.
pub static ENV_LOCK: Mutex<()> = Mutex::const_new(());

/// Sets an environment variable and restores its prior value on drop. Hold
/// [`ENV_LOCK`] for the guard's whole life.
pub struct EnvGuard {
    key: &'static str,
    prior: Option<String>,
}

impl EnvGuard {
    pub fn set(key: &'static str, value: &str) -> Self {
        let prior = std::env::var(key).ok();
        // SAFETY: process-global; callers hold ENV_LOCK.
        unsafe { std::env::set_var(key, value) };
        EnvGuard { key, prior }
    }
}

impl Drop for EnvGuard {
    fn drop(&mut self) {
        // SAFETY: as in `set`, serialized by ENV_LOCK.
        unsafe {
            match &self.prior {
                Some(v) => std::env::set_var(self.key, v),
                None => std::env::remove_var(self.key),
            }
        }
    }
}

/// Holds [`ENV_LOCK`] with `POUR_HOME` pointed at an empty temp dir.
///
/// Bind it for the whole test: `let _home = StateHome::new().await;`. Fields
/// drop in order, so the variable is restored before the lock is released.
pub struct StateHome {
    _env: EnvGuard,
    _dir: tempfile::TempDir,
    _lock: MutexGuard<'static, ()>,
}

impl StateHome {
    pub async fn new() -> Self {
        Self::with_lock(ENV_LOCK.lock().await)
    }

    /// For plain `#[test]` functions. Panics inside an async runtime.
    pub fn new_blocking() -> Self {
        Self::with_lock(ENV_LOCK.blocking_lock())
    }

    fn with_lock(lock: MutexGuard<'static, ()>) -> Self {
        let dir = tempfile::tempdir().expect("POUR_HOME tempdir");
        let env = EnvGuard::set("POUR_HOME", dir.path().to_str().unwrap());
        StateHome {
            _env: env,
            _dir: dir,
            _lock: lock,
        }
    }
}
