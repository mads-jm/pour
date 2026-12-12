use crate::output::frontmatter::FrontmatterValue;
use crate::transport::{TransportPatchError, TransportReadError, classify_patch_status};
use anyhow::{Context, Result};
use percent_encoding::{AsciiSet, CONTROLS, utf8_percent_encode};
use reqwest::Client;
use serde::Deserialize;

/// Characters that must be percent-encoded inside a URL path segment.
///
/// This is the "path segment" set from RFC 3986: everything except unreserved
/// characters and the sub-delimiters that are safe inside a segment.
/// Forward slash is intentionally excluded so that the helper below can split
/// on it and encode each component individually.
const PATH_SEGMENT: &AsciiSet = &CONTROLS
    .add(b' ')
    .add(b'"')
    .add(b'<')
    .add(b'>')
    .add(b'`')
    .add(b'#')
    .add(b'%')
    .add(b'?')
    .add(b'{')
    .add(b'}');

use super::VaultEntry;

/// HTTP client for the Obsidian Local REST API.
///
/// Communicates over HTTPS with a self-signed certificate.
/// All methods require a valid API key for Bearer authentication.
pub struct ApiClient {
    client: Client,
    base_url: String,
    api_key: String,
}

/// JSON shape returned by `GET /vault/{dir}/`.
///
/// The Obsidian REST API may return either an array of plain strings
/// or an array of objects with a `path` field. Both are normalised
/// into `Vec<String>` via `DirectoryEntry`.
#[derive(Deserialize)]
struct DirectoryListing {
    files: Vec<DirectoryEntry>,
}

/// A single entry in a directory listing.
///
/// Handles both `"filename.md"` (plain string) and `{"path": "filename.md"}`
/// (object with path field) response shapes.
#[derive(Deserialize)]
#[serde(untagged)]
enum DirectoryEntry {
    Plain(String),
    Object { path: String },
}

impl DirectoryEntry {
    fn into_path(self) -> String {
        match self {
            DirectoryEntry::Plain(s) => s,
            DirectoryEntry::Object { path } => path,
        }
    }
}

/// A single hit from `POST /search/`. `result` is the JsonLogic evaluation
/// output and is ignored — only the filename is used.
#[derive(Deserialize)]
struct SearchHit {
    filename: String,
}

/// A note returned with `Accept: application/vnd.olrapi.note+json`.
///
/// Only the fields the priors path needs are modelled; extra fields (content,
/// tags, path) are ignored by serde.
#[derive(Deserialize)]
pub struct NoteJson {
    /// Parsed frontmatter as a JSON object.
    #[serde(default)]
    pub frontmatter: serde_json::Map<String, serde_json::Value>,
    #[serde(default)]
    pub stat: NoteStat,
}

/// Filesystem metadata for a note. `mtime` is in milliseconds.
#[derive(Deserialize, Default)]
pub struct NoteStat {
    #[serde(default)]
    pub mtime: i64,
}

impl ApiClient {
    /// Create a new API client targeting the given port with the given key.
    ///
    /// The underlying `reqwest::Client` accepts self-signed certificates
    /// and enforces a 5-second timeout on every request.
    ///
    /// # Errors
    ///
    /// Returns an error if the `reqwest` client cannot be built. In practice
    /// this configuration (TLS override + timeout only) is infallible on all
    /// supported platforms, but returning `Result` avoids a silent panic if
    /// a future platform or configuration change makes it fallible.
    pub fn new(port: u16, api_key: String) -> Result<Self> {
        let client = Client::builder()
            .danger_accept_invalid_certs(true)
            .timeout(std::time::Duration::from_secs(5))
            .build()
            .context("failed to build reqwest client for Obsidian API")?;

        Ok(Self {
            client,
            base_url: format!("https://127.0.0.1:{port}"),
            api_key,
        })
    }

    /// Return the base URL this client targets (e.g. `"https://127.0.0.1:27124"`).
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// Check whether the Obsidian REST API is reachable.
    ///
    /// Returns `true` if a GET to `/` succeeds with a 2xx status.
    /// Returns `false` on any network or HTTP error (never propagates).
    pub async fn check_connection(&self) -> bool {
        let result = self
            .client
            .get(format!("{}/", self.base_url))
            .bearer_auth(&self.api_key)
            .send()
            .await;

        match result {
            Ok(resp) => resp.status().is_success(),
            Err(_) => false,
        }
    }

    /// Create (or overwrite) a file at `vault_path` with the given content.
    ///
    /// Sends a PUT to `/vault/{vault_path}` with `Content-Type: text/markdown`.
    pub async fn create_file(&self, vault_path: &str, content: &str) -> Result<()> {
        let url = format!("{}/vault/{}", self.base_url, encode_vault_path(vault_path));

        let resp = self
            .client
            .put(&url)
            .bearer_auth(&self.api_key)
            .header("Content-Type", "text/markdown")
            .body(content.to_owned())
            .send()
            .await
            .context("API: failed to send create_file request")?;

        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            anyhow::bail!("API create_file failed ({}): {}", status, body);
        }

        Ok(())
    }

    /// Append content under a heading in an existing note.
    ///
    /// Reads the file via API, splices the content under the target heading
    /// (using the same logic as the FS transport), then writes the modified
    /// file back. This avoids the `***` thematic break that the Obsidian REST
    /// API inserts when using heading-targeted PATCH appends.
    pub async fn append_under_heading(
        &self,
        vault_path: &str,
        heading: &str,
        content: &str,
        shallow: bool,
    ) -> Result<()> {
        let url = format!("{}/vault/{}", self.base_url, encode_vault_path(vault_path));

        // 1. Read current file content.
        let resp = self
            .client
            .get(&url)
            .bearer_auth(&self.api_key)
            .header("Accept", "text/markdown")
            .send()
            .await
            .context("API: failed to read file for append")?;

        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            anyhow::bail!("API: failed to read file for append ({}): {}", status, body);
        }

        let raw = resp
            .text()
            .await
            .context("API: failed to read response body")?;

        // 2. Splice content under the heading.
        let modified = splice_under_heading(&raw, heading, content, shallow)?;

        // 3. Write modified content back.
        let resp = self
            .client
            .put(&url)
            .bearer_auth(&self.api_key)
            .header("Content-Type", "text/markdown")
            .body(modified)
            .send()
            .await
            .context("API: failed to write file after append")?;

        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            anyhow::bail!(
                "API: failed to write file after append ({}): {}",
                status,
                body
            );
        }

        Ok(())
    }

    /// List files in a vault directory.
    ///
    /// Sends a GET to `/vault/{vault_dir_path}/` (trailing slash required), or
    /// to `/vault/` when `vault_dir_path` is empty, the vault root. Returns the
    /// raw file list from the API (includes `.md` files and subdirectory names
    /// ending in `/`).
    pub async fn list_directory(&self, vault_dir_path: &str) -> Result<Vec<String>> {
        let listing = self.fetch_directory_listing(vault_dir_path).await?;
        Ok(listing
            .files
            .into_iter()
            .map(DirectoryEntry::into_path)
            .collect())
    }

    /// List directory entries with type information.
    ///
    /// Sends a GET to `/vault/{vault_dir_path}/` (`/vault/` for the root, as
    /// [`ApiClient::list_directory`] does) and shapes the listing with
    /// [`entries_from_listing`].
    pub async fn list_directory_entries(&self, vault_dir_path: &str) -> Result<Vec<VaultEntry>> {
        let listing = self.fetch_directory_listing(vault_dir_path).await?;
        Ok(entries_from_listing(
            listing.files.into_iter().map(DirectoryEntry::into_path),
        ))
    }

    /// Shared helper: fetch and deserialise a directory listing from the API.
    async fn fetch_directory_listing(&self, vault_dir_path: &str) -> Result<DirectoryListing> {
        // The vault root is `/vault/`. Formatting an empty path into
        // `/vault/{}/` would give `/vault//`, which the plugin refuses as path
        // traversal (#88).
        let url = match encode_vault_path(vault_dir_path) {
            dir if dir.is_empty() => format!("{}/vault/", self.base_url),
            dir => format!("{}/vault/{dir}/", self.base_url),
        };

        let resp = self
            .client
            .get(&url)
            .bearer_auth(&self.api_key)
            .send()
            .await
            .context("API: failed to send list_directory request")?;

        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            let message = format!("API list_directory failed ({status}): {body}");
            // A 404 carries `NotFound` underneath, for
            // `Transport::list_directory_entries_if_present`.
            if status == reqwest::StatusCode::NOT_FOUND {
                return Err(anyhow::Error::new(TransportReadError::NotFound).context(message));
            }
            anyhow::bail!(message);
        }

        resp.json()
            .await
            .context("API: failed to parse directory listing JSON")
    }

    /// Read a single file at `vault_path` and return its UTF-8 content.
    ///
    /// Sends a GET to `/vault/{percent-encoded-path}`.
    ///
    /// Error mapping (typed, no substring matching):
    /// - HTTP 404 → `TransportReadError::NotFound`
    /// - Connect / timeout errors → `TransportReadError::Unreachable`
    /// - Other HTTP errors → `TransportReadError::Other`
    pub async fn read_file(
        &self,
        vault_path: &str,
    ) -> std::result::Result<String, TransportReadError> {
        let url = format!("{}/vault/{}", self.base_url, encode_vault_path(vault_path));

        let resp = self
            .client
            .get(&url)
            .bearer_auth(&self.api_key)
            .header("Accept", "text/markdown")
            .send()
            .await
            .map_err(|e| {
                // reqwest connect/timeout errors carry `is_connect()` or `is_timeout()`.
                if e.is_connect() || e.is_timeout() {
                    TransportReadError::Unreachable(e.to_string())
                } else {
                    TransportReadError::Other(e.to_string())
                }
            })?;

        let status = resp.status();
        if status == reqwest::StatusCode::NOT_FOUND {
            return Err(TransportReadError::NotFound);
        }
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(TransportReadError::Other(format!(
                "API read_file failed ({status}): {body}"
            )));
        }

        resp.text()
            .await
            .map_err(|e| TransportReadError::Other(e.to_string()))
    }

    /// An authenticated request for the note at `vault_path`, not yet sent.
    pub(super) fn vault_request(
        &self,
        method: reqwest::Method,
        vault_path: &str,
    ) -> reqwest::RequestBuilder {
        let url = format!("{}/vault/{}", self.base_url, encode_vault_path(vault_path));
        self.client.request(method, url).bearer_auth(&self.api_key)
    }

    /// Read a note's bytes exactly as Obsidian sends them.
    ///
    /// [`read_file`](Self::read_file) decodes the body and silently replaces
    /// bytes that aren't UTF-8, so it can't be used to compare a note or to
    /// write one back.
    pub(super) async fn read_bytes(
        &self,
        vault_path: &str,
    ) -> std::result::Result<Vec<u8>, TransportReadError> {
        let failed = |e: reqwest::Error| {
            if e.is_connect() || e.is_timeout() {
                TransportReadError::Unreachable(e.to_string())
            } else {
                TransportReadError::Other(e.to_string())
            }
        };
        let resp = self
            .vault_request(reqwest::Method::GET, vault_path)
            .send()
            .await
            .map_err(failed)?;

        let status = resp.status();
        if status == reqwest::StatusCode::NOT_FOUND {
            return Err(TransportReadError::NotFound);
        }
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(TransportReadError::Other(format!(
                "API read failed ({status}): {body}"
            )));
        }
        Ok(resp.bytes().await.map_err(failed)?.to_vec())
    }

    /// Replace (or insert) a single frontmatter key via the Local REST API.
    ///
    /// This is pour's **first** PATCH request — every other API write is a
    /// read-splice-write PUT (see ADR-004). It is safe here for the reason
    /// ADR-004 was not: the mutation is a single named property handled by
    /// Obsidian's own metadata layer, not a positional splice into markdown
    /// whose result pour cannot predict.
    ///
    /// `Create-Target-If-Missing: true` covers spec §2.4 — a note whose
    /// template predates the key still accepts the capture, matching what the
    /// filesystem path does by appending the line.
    ///
    /// Never returns `Unsupported` for a reason the filesystem path could not
    /// also hit; that is the contract callers rely on to degrade (§2.1).
    pub async fn patch_frontmatter(
        &self,
        vault_path: &str,
        key: &str,
        value: &FrontmatterValue,
    ) -> std::result::Result<(), TransportPatchError> {
        // The frontmatter key travels as an HTTP header value, so this check is
        // load-bearing twice over. It keeps CR/LF (and every other control
        // byte) out of the request — header injection from a config key is not
        // a hole worth leaving open — and it catches non-ASCII keys the header
        // cannot carry at all. Both cases *degrade* rather than fail: the
        // filesystem patcher handles any key the note can hold.
        if !key.bytes().all(|b| (0x20..0x7f).contains(&b)) {
            return Err(TransportPatchError::Unsupported(format!(
                "frontmatter key {key:?} cannot be carried in the API's Target header"
            )));
        }

        let url = format!("{}/vault/{}", self.base_url, encode_vault_path(vault_path));

        let resp = self
            .client
            .patch(&url)
            .bearer_auth(&self.api_key)
            .header("Operation", "replace")
            .header("Target-Type", "frontmatter")
            .header("Target", key)
            .header("Create-Target-If-Missing", "true")
            .header("Content-Type", "application/json")
            .body(value.to_json())
            .send()
            .await
            .map_err(|e| {
                // An API that has gone away mid-capture is indistinguishable,
                // from here, from one that was never there — and the answer is
                // the same either way: write it to disk.
                if e.is_connect() || e.is_timeout() {
                    TransportPatchError::Unsupported(format!("API unreachable: {e}"))
                } else {
                    TransportPatchError::Other(e.to_string())
                }
            })?;

        let status = resp.status();
        if status.is_success() {
            return Ok(());
        }
        let body = resp.text().await.unwrap_or_default();
        Err(classify_patch_status(status.as_u16(), &body))
    }

    /// Run a JsonLogic structured search via `POST /search/`.
    ///
    /// The predicate rides as a JSON body with
    /// `Content-Type: application/vnd.olrapi.jsonlogic+json`. Returns the
    /// vault-relative filenames of matching notes. The API responds with
    /// `[{filename, result}]`; only `filename` is used here (the frontmatter is
    /// fetched separately via [`read_note_json`](Self::read_note_json), since
    /// `/search/`'s `result` reflects the JsonLogic evaluation, not the note's
    /// frontmatter).
    pub async fn search_jsonlogic(&self, predicate: &serde_json::Value) -> Result<Vec<String>> {
        let url = format!("{}/search/", self.base_url);

        let resp = self
            .client
            .post(&url)
            .bearer_auth(&self.api_key)
            .header("Content-Type", "application/vnd.olrapi.jsonlogic+json")
            .json(predicate)
            .send()
            .await
            .context("API: failed to send search request")?;

        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            anyhow::bail!("API search failed ({}): {}", status, body);
        }

        let results: Vec<SearchHit> = resp
            .json()
            .await
            .context("API: failed to parse search results JSON")?;

        Ok(results.into_iter().map(|h| h.filename).collect())
    }

    /// Read a note as parsed JSON (`Accept: application/vnd.olrapi.note+json`).
    ///
    /// Returns the note's frontmatter object and modified time (`stat.mtime`,
    /// milliseconds). Used by the priors `/search/` fast path to obtain
    /// pre-parsed frontmatter without running Pour's own frontmatter reader.
    pub async fn read_note_json(&self, vault_path: &str) -> Result<NoteJson> {
        let url = format!("{}/vault/{}", self.base_url, encode_vault_path(vault_path));

        let resp = self
            .client
            .get(&url)
            .bearer_auth(&self.api_key)
            .header("Accept", "application/vnd.olrapi.note+json")
            .send()
            .await
            .context("API: failed to send read_note_json request")?;

        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            anyhow::bail!("API read_note_json failed ({}): {}", status, body);
        }

        resp.json().await.context("API: failed to parse note+json")
    }

    /// Execute an Obsidian command by its ID.
    ///
    /// Sends a POST to `/commands/{command_id}/`. This can trigger plugin
    /// commands like Templater's template processing.
    pub async fn execute_command(&self, command_id: &str) -> Result<()> {
        let url = format!("{}/commands/{}/", self.base_url, command_id);

        let resp = self
            .client
            .post(&url)
            .bearer_auth(&self.api_key)
            .send()
            .await
            .context("API: failed to send execute_command request")?;

        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            anyhow::bail!("API execute_command failed ({}): {}", status, body);
        }

        Ok(())
    }
}

/// Shape a raw `GET /vault/{dir}/` listing into [`VaultEntry`]s, the same
/// shape the filesystem listing returns.
///
/// Entries ending in `/` are directories. Files keep only `.md` notes, named
/// without the extension. Entries come back directories first, then by name
/// within each group.
///
/// Dot-named entries (`.obsidian/`, `.draft.md`) are kept. Autocreate checks a
/// value against this list before it creates a note, and over the API
/// `create_file` is a PUT that replaces whatever is there, so dropping
/// `.draft` here would let a submit of `.draft` overwrite `.draft.md`. The
/// priors walk skips dot names itself (`priors::search::pick_entries`).
pub fn entries_from_listing(raw_paths: impl IntoIterator<Item = String>) -> Vec<VaultEntry> {
    let mut entries: Vec<VaultEntry> = raw_paths
        .into_iter()
        .filter_map(|raw| {
            let (name, is_dir) = if raw.ends_with('/') {
                // Directory: strip trailing slash, use bare name component
                let name = raw.trim_end_matches('/').rsplit('/').next().unwrap_or("");
                (name.to_string(), true)
            } else {
                // File: only include .md files, strip extension
                let stem = raw.rsplit('/').next().unwrap_or(&raw);
                (stem.strip_suffix(".md")?.to_string(), false)
            };
            if name.is_empty() {
                return None;
            }
            Some(VaultEntry { name, is_dir })
        })
        .collect();

    entries.sort_by(|a, b| match (a.is_dir, b.is_dir) {
        (true, false) => std::cmp::Ordering::Less,
        (false, true) => std::cmp::Ordering::Greater,
        _ => a.name.cmp(&b.name),
    });

    entries
}

/// Percent-encode a vault path for use in a URL.
///
/// Each `/`-separated path segment is encoded individually so that directory
/// separators are preserved in the final URL while spaces and other special
/// characters within segment names are safely encoded.
///
/// Example: `"Coffee Notes/2024-01-01 latte.md"` →
///          `"Coffee%20Notes/2024-01-01%20latte.md"`
fn encode_vault_path(vault_path: &str) -> String {
    vault_path
        .split('/')
        .map(|segment| utf8_percent_encode(segment, PATH_SEGMENT).to_string())
        .collect::<Vec<_>>()
        .join("/")
}

/// Splice `content` under `heading` in a markdown document, returning the
/// modified document. Mirrors the logic in `FsClient::append_under_heading`.
/// When `shallow` is `true`, any subsequent heading is treated as the section
/// boundary rather than only equal-or-higher level headings.
fn splice_under_heading(raw: &str, heading: &str, content: &str, shallow: bool) -> Result<String> {
    let heading_level = heading.chars().take_while(|&c| c == '#').count();
    if heading_level == 0 {
        anyhow::bail!("not a valid markdown heading: {:?}", heading);
    }

    let lines: Vec<&str> = raw.lines().collect();

    let heading_idx = lines
        .iter()
        .position(|l| l.trim_end() == heading)
        .ok_or_else(|| anyhow::anyhow!("heading {:?} not found in file", heading))?;

    // Find the next heading of equal or higher level, or any heading when shallow.
    let insert_before = lines[heading_idx + 1..]
        .iter()
        .position(|l| {
            let hashes = l.chars().take_while(|&c| c == '#').count();
            hashes > 0 && l.chars().nth(hashes) == Some(' ') && (shallow || hashes <= heading_level)
        })
        .map(|rel| heading_idx + 1 + rel);

    let mut result = String::with_capacity(raw.len() + content.len() + 2);

    match insert_before {
        Some(next_heading_idx) => {
            let before_lines = &lines[..next_heading_idx];
            let section_end = before_lines
                .iter()
                .rposition(|l| !l.trim().is_empty())
                .map(|i| i + 1)
                .unwrap_or(before_lines.len());

            for line in &before_lines[..section_end] {
                result.push_str(line);
                result.push('\n');
            }
            result.push('\n');
            result.push_str(content.trim_end_matches('\n'));
            result.push('\n');
            result.push('\n');

            for line in &lines[next_heading_idx..] {
                result.push_str(line);
                result.push('\n');
            }
        }
        None => {
            let trimmed_end = lines
                .iter()
                .rposition(|l| !l.trim().is_empty())
                .map(|i| i + 1)
                .unwrap_or(lines.len());

            for line in &lines[..trimmed_end] {
                result.push_str(line);
                result.push('\n');
            }
            result.push('\n');
            result.push_str(content.trim_end_matches('\n'));
            result.push('\n');
        }
    }

    Ok(result)
}
