//! Moving a note, by renaming it on disk.
//!
//! The Local REST API has no move endpoint, and copy, verify, delete would risk
//! the note at every step, so both backends rename. Over the API that leaves
//! one thing to establish first: that `base_path` is the vault Obsidian has
//! open. [`Transport::check_same_vault`](super::Transport::check_same_vault)
//! does that.

use std::io::ErrorKind;
use std::path::PathBuf;

use super::TransportReadError;
use super::api::ApiClient;
use super::fs::FsWriter;

/// Typed error for [`Transport::move_note`](super::Transport::move_note).
///
/// Whatever the variant, the note is still where it was and no file changed.
#[derive(Debug)]
pub enum MoveError {
    /// There is no note to move. In API mode this is also what a wrong
    /// `base_path` usually gives, because the disk is checked before Obsidian
    /// is asked. Treat it like [`SameVaultCheckFailed`](Self::SameVaultCheckFailed)
    /// and stop before editing the note.
    SourceMissing(String),
    /// Something already has the destination's name. Pour never overwrites it.
    DestinationExists(String),
    /// Pour couldn't confirm that the note on disk is the one Obsidian has.
    /// Usually `base_path` is wrong or Obsidian has closed.
    SameVaultCheckFailed(String),
    /// Any other failure: a path outside the vault, a source that isn't a
    /// regular file, permissions, or a rename across volumes.
    Other(String),
}

impl std::fmt::Display for MoveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MoveError::SourceMissing(path) => write!(f, "not moved: {path} doesn't exist"),
            MoveError::DestinationExists(path) => write!(f, "not moved: {path} already exists"),
            MoveError::SameVaultCheckFailed(msg) => write!(
                f,
                "not moved: couldn't confirm that base_path is the vault Obsidian has open: {msg}"
            ),
            MoveError::Other(msg) => write!(f, "not moved: {msg}"),
        }
    }
}

impl std::error::Error for MoveError {}

impl FsWriter {
    /// Rename the note at `from` to `to`, creating `to`'s folder if needed.
    ///
    /// `std::fs::rename` replaces whatever is at `to`, so that check comes last.
    /// A file that appears there between the check and the rename is lost.
    /// Linux can close that gap with `RENAME_NOREPLACE`, but ntfs-3g answers it
    /// with `EINVAL`, and std doesn't expose it.
    pub fn move_note(&self, from: &str, to: &str) -> Result<(), MoveError> {
        let (source, target) = self.check_move(from, to)?;
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|e| {
                MoveError::Other(format!("failed to create {}: {e}", parent.display()))
            })?;
        }
        std::fs::rename(&source, &target).map_err(|e| {
            MoveError::Other(format!(
                "failed to rename {} to {}: {e}",
                source.display(),
                target.display()
            ))
        })
    }

    /// Every refusal [`FsWriter::move_note`] can give before it touches the
    /// disk, as (source, destination) on success. Changes nothing.
    pub(super) fn check_move(&self, from: &str, to: &str) -> Result<(PathBuf, PathBuf), MoveError> {
        let target = self.resolve_path_validated(to).map_err(other)?;
        let source = self.movable_source(from)?;

        // Not `Path::exists`, which says `false` both for a dangling symlink
        // and when it isn't allowed to look.
        match std::fs::symlink_metadata(&target) {
            Ok(_) => Err(MoveError::DestinationExists(target.display().to_string())),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok((source, target)),
            Err(e) => Err(MoveError::Other(format!(
                "can't tell whether {} exists: {e}",
                target.display()
            ))),
        }
    }

    /// The path of a note that can be moved: a regular file inside the vault.
    ///
    /// A symlink is refused because moving one with a relative target breaks
    /// it. Links among the folders above the note are followed as usual.
    fn movable_source(&self, from: &str) -> Result<PathBuf, MoveError> {
        let source = self.resolve_path_validated(from).map_err(other)?;
        match std::fs::symlink_metadata(&source) {
            Ok(meta) if meta.is_file() => Ok(source),
            Ok(_) => Err(MoveError::Other(format!(
                "{} is not a regular file",
                source.display()
            ))),
            Err(e) if e.kind() == ErrorKind::NotFound => {
                Err(MoveError::SourceMissing(source.display().to_string()))
            }
            Err(e) => Err(MoveError::Other(format!(
                "failed to read {}: {e}",
                source.display()
            ))),
        }
    }
}

/// See [`Transport::check_same_vault`](super::Transport::check_same_vault).
pub(super) async fn check_same_vault(
    client: &ApiClient,
    vault: &FsWriter,
    vault_path: &str,
) -> Result<(), MoveError> {
    let source = vault.movable_source(vault_path)?;

    // The network comes first, so the disk is read as late as it can be.
    let in_obsidian = client.read_bytes(vault_path).await.map_err(|e| {
        MoveError::SameVaultCheckFailed(match e {
            TransportReadError::NotFound => format!("Obsidian has no note at {vault_path}"),
            TransportReadError::Unreachable(msg) => format!("Obsidian didn't answer: {msg}"),
            TransportReadError::Other(msg) => msg,
        })
    })?;
    let on_disk = std::fs::read(&source)
        .map_err(|e| MoveError::Other(format!("failed to read {}: {e}", source.display())))?;

    if on_disk != in_obsidian {
        return Err(MoveError::SameVaultCheckFailed(format!(
            "{} differs from the {vault_path} in Obsidian",
            source.display()
        )));
    }
    Ok(())
}

fn other(e: anyhow::Error) -> MoveError {
    MoveError::Other(e.to_string())
}
