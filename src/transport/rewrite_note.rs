//! Rewriting a note: several edits, one write.
//!
//! The edits themselves are text in, text out ([`apply_edits`]), so both
//! backends produce the same bytes. This file is the reading, guarding and
//! writing.

use std::time::SystemTime;

use super::api::ApiClient;
use super::fs::{FsWriter, file_mtime};
use super::{TransportPatchError, TransportReadError};
use crate::output::note_edit::{NoteEdits, apply_edits};

/// Typed error for [`Transport::rewrite_note`](super::Transport::rewrite_note).
///
/// Every variant but `MaybeWritten` means the note was not touched.
#[derive(Debug)]
pub enum RewriteError {
    /// The note does not exist. Pour never creates it.
    NotFound(String),
    /// The note isn't shaped the way an edit needs: no such table, a header
    /// that doesn't match, a multi-line frontmatter value, invalid UTF-8.
    Refused(String),
    /// The file changed on disk between the read and the write.
    Conflict(String),
    /// The note was sent to Obsidian, which never confirmed saving it. It may
    /// or may not have been written.
    MaybeWritten(String),
    /// Any other failure (permissions, I/O, Obsidian unreachable).
    Other(String),
}

impl std::fmt::Display for RewriteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RewriteError::NotFound(path) => {
                write!(f, "nothing written: {path} doesn't exist")
            }
            RewriteError::Refused(msg) | RewriteError::Conflict(msg) | RewriteError::Other(msg) => {
                write!(f, "nothing written: {msg}")
            }
            RewriteError::MaybeWritten(msg) => write!(f, "{msg}"),
        }
    }
}

impl std::error::Error for RewriteError {}

impl FsWriter {
    /// Apply `edits` to the note at `relative_path` in one atomic write.
    ///
    /// The order is [`FsWriter::patch_frontmatter`]'s, for its reasons: stat,
    /// read, edit, stat again, replace.
    pub fn rewrite_note(&self, relative_path: &str, edits: &NoteEdits) -> Result<(), RewriteError> {
        let full_path = self
            .resolve_path_validated(relative_path)
            .map_err(|e| RewriteError::Other(e.to_string()))?;
        let baseline = file_mtime(&full_path).map_err(|e| from_patch(relative_path, e))?;
        self.rewrite_note_since(relative_path, baseline, edits)
    }

    /// [`FsWriter::rewrite_note`] with the guard's baseline supplied, so that a
    /// test can land another write after it, as
    /// [`FsWriter::patch_frontmatter_since`] allows.
    pub fn rewrite_note_since(
        &self,
        relative_path: &str,
        baseline_mtime: SystemTime,
        edits: &NoteEdits,
    ) -> Result<(), RewriteError> {
        let full_path = self
            .resolve_path_validated(relative_path)
            .map_err(|e| RewriteError::Other(e.to_string()))?;
        let bytes = std::fs::read(&full_path).map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                RewriteError::NotFound(relative_path.to_string())
            } else {
                RewriteError::Other(format!("failed to read {relative_path}: {e}"))
            }
        })?;
        let edited = edit_bytes(relative_path, bytes, edits)?;
        self.guarded_atomic_write(relative_path, baseline_mtime, &edited)
            .map_err(|e| from_patch(relative_path, e))
    }
}

impl ApiClient {
    /// Apply `edits` to the note at `vault_path` with one GET and one PUT.
    pub async fn rewrite_note(
        &self,
        vault_path: &str,
        edits: &NoteEdits,
    ) -> Result<(), RewriteError> {
        let bytes = self.read_bytes(vault_path).await.map_err(|e| match e {
            TransportReadError::NotFound => RewriteError::NotFound(vault_path.to_string()),
            e => RewriteError::Other(format!("{vault_path}: {e}")),
        })?;
        let edited = edit_bytes(vault_path, bytes, edits)?;

        let maybe_written = |why: String| {
            RewriteError::MaybeWritten(format!(
                "{vault_path} may have been written: Obsidian didn't confirm the save ({why})"
            ))
        };
        let resp = self
            .vault_request(reqwest::Method::PUT, vault_path)
            .header("Content-Type", "text/markdown")
            .body(edited)
            .send()
            .await
            .map_err(|e| {
                // Never connected, so never sent. Any other failure happened
                // with the request on its way.
                if e.is_connect() {
                    RewriteError::Other(format!("{vault_path}: Obsidian is unreachable: {e}"))
                } else {
                    maybe_written(e.to_string())
                }
            })?;

        let status = resp.status();
        if status.is_success() {
            return Ok(());
        }
        let body = resp.text().await.unwrap_or_default();
        // A 4xx is turned away before Obsidian's write call. A 5xx can be that
        // call failing part-way.
        if status.is_client_error() {
            Err(RewriteError::Other(format!(
                "Obsidian refused to save {vault_path} ({status}): {body}"
            )))
        } else {
            Err(maybe_written(format!("{status}: {body}")))
        }
    }
}

/// Apply `edits` to a note's raw bytes, naming the note in any refusal.
fn edit_bytes(path: &str, bytes: Vec<u8>, edits: &NoteEdits) -> Result<String, RewriteError> {
    let content = String::from_utf8(bytes)
        .map_err(|_| RewriteError::Refused(format!("{path} isn't valid UTF-8")))?;
    apply_edits(&content, edits).map_err(|e| RewriteError::Refused(format!("{path}: {e}")))
}

fn from_patch(path: &str, e: TransportPatchError) -> RewriteError {
    match e {
        TransportPatchError::NotFound => RewriteError::NotFound(path.to_string()),
        TransportPatchError::Conflict(msg) => RewriteError::Conflict(msg),
        TransportPatchError::Unsupported(msg) | TransportPatchError::Other(msg) => {
            RewriteError::Other(msg)
        }
    }
}
