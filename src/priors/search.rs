//! Transport wrapper that collects a module's prior captures with their
//! frontmatter, mirroring the ADR-001 API→FS fallback.
//!
//! # Two paths, one corpus shape
//!
//! Both paths produce the same `Vec<Capture>` so the resolver (which owns the
//! hard filter, scoring, rank, and summary) behaves identically regardless of
//! transport. This is the "search path + FS-scan fallback parity" the brief
//! requires.
//!
//! - **API up:** list the module's folders, then fetch each note as
//!   `application/vnd.olrapi.note+json` to obtain pre-parsed frontmatter and
//!   `stat.mtime`. Obsidian's parser handles the frontmatter, so Pour's own
//!   reader is not exercised here.
//! - **API down:** filesystem scan of the module's folders; read each `.md`
//!   file and parse its frontmatter with [`parse_frontmatter`], using the file
//!   mtime as the recency key.
//!
//! # Why corpus-fetch rather than `/search/` filtering
//!
//! The resolver drops priors that fail the `show_when` gate filter, then
//! scores the rest by how many `match_on` fields agree with the form (§4.1).
//! A server-side `/search/` query can express the exact-match filter but not
//! the scoring, so the client would still have to fetch and rank everything
//! that passes. Fetching the module's corpus once and resolving in-process
//! keeps the two transport paths equivalent and keeps all match and rank logic
//! in one unit-testable place. The injection-safe JsonLogic builder
//! (`super::jsonlogic`) is kept and tested as the query a future server-side
//! filter would send (see [`build_tier_predicate`]), so pushing the gate
//! filter to the server stays a local change.
//!
//! A conservative bound is applied: the corpus fetch stops after
//! `MAX_CORPUS` notes so a large module directory cannot stall form-open.
//!
//! # Which folders, in which order
//!
//! The folder part of the module's `path` can hold tokens (`Coffee/%Y`,
//! `Brewers/{{category}}`). [`fetch_corpus`] walks it one segment at a time:
//! a literal segment is appended without a listing, and a token segment lists
//! its parent and descends into every child folder the token could have
//! produced ([`super::folder`]). Notes are read only from folders at the full
//! depth of the template, so `Coffee/2026/old/x.md` stays out, as a subfolder
//! of a flat folder always has. A folder or note whose name starts with `.`
//! (`.trash/`, `.draft.md`) is never read, on either transport
//! ([`pick_entries`]).
//!
//! Every level is walked Z to A by name, re-sorted here rather than trusting
//! either transport's listing order, so both transports build the same corpus
//! in the same order. `2026/` is read before `2025/`, and `2026-12-09` before
//! `2026-12-08`, so the cap keeps the newest names and `rank_by = "none"` lists
//! the newest name first.

use std::collections::HashMap;

use serde_json::Value;

use crate::data::frontmatter_read::{Frontmatter, FrontmatterValue, parse_frontmatter};
use crate::transport::{Transport, TransportReadError, VaultEntry};

use super::folder::{FolderTemplate, Segment};
use super::jsonlogic::build_predicate;
use super::plan::{MatchKey, PriorsPlan};
use super::resolver::Capture;

/// Upper bound on how many notes the corpus fetch reads per resolve, counted
/// across every matched folder. Keeps form-open responsive on large module
/// directories; the resolver only shows `limit` columns anyway (default 3).
const MAX_CORPUS: usize = 500;

/// Fetch the module's prior captures from every vault folder the folder
/// template `module_dir` (the folder part of the module's `path`, tokens and
/// all) could have produced. See the module docs for the walk and its order.
/// `date_format` is `[vault].date_format`, which shapes a `{{date}}` folder.
///
/// Returns an empty vec (never an error) when no folder exists or the
/// transport is unavailable — the panel then shows its empty state rather than
/// surfacing an error mid-capture. A folder that fails to list is skipped.
pub async fn fetch_corpus(
    transport: &Transport,
    module_dir: &str,
    date_format: Option<&str>,
) -> Vec<Capture> {
    let segments = FolderTemplate::parse(module_dir, date_format).segments;
    let mut captures = Vec::new();

    // Depth-first: (folder, index of the next segment). Children are pushed
    // A to Z so they pop Z to A.
    let mut stack = vec![(String::new(), 0usize)];
    while let Some((mut folder, mut depth)) = stack.pop() {
        if captures.len() >= MAX_CORPUS {
            break;
        }
        while let Some(Segment::Literal(name)) = segments.get(depth) {
            folder = join_folder(&folder, name);
            depth += 1;
        }

        let Ok(entries) = transport.list_directory_entries(&folder).await else {
            continue;
        };
        let segment = segments.get(depth);
        let picked = pick_entries(&entries, segment);

        if segment.is_none() {
            for name in picked {
                if captures.len() >= MAX_CORPUS {
                    break;
                }
                let vault_path = join_vault_path(&folder, name);
                if let Some(cap) = fetch_one(transport, &vault_path).await {
                    captures.push(cap);
                }
            }
            continue;
        }
        for name in picked.into_iter().rev() {
            stack.push((join_folder(&folder, name), depth + 1));
        }
    }

    captures
}

/// What the corpus walk takes from one folder's listing, Z to A by name.
///
/// With `segment` as `None` the folder sits at the template's full depth, and
/// the walk takes its notes. Otherwise it takes the child folders `segment`
/// could have produced. A name starting with `.` is never taken: `.trash/`
/// and `.obsidian/` hold no captures, and a `.draft.md` is hidden from
/// Obsidian. The filesystem listing already skips such names, but the API
/// listing keeps them for autocreate's existing-note check, so the skip
/// lives here to cover both transports.
pub fn pick_entries<'a>(entries: &'a [VaultEntry], segment: Option<&Segment>) -> Vec<&'a str> {
    let mut names: Vec<&str> = entries
        .iter()
        .filter(|e| !e.name.starts_with('.'))
        .filter(|e| match segment {
            None => !e.is_dir,
            Some(segment) => e.is_dir && segment.matches(&e.name),
        })
        .map(|e| e.name.as_str())
        .collect();
    names.sort_by(|a, b| b.cmp(a));
    names
}

/// Fetch a single capture. On the API path this uses note+json (Obsidian parses
/// the frontmatter); on the FS path it reads the file and parses frontmatter
/// via Pour's reader.
async fn fetch_one(transport: &Transport, vault_path: &str) -> Option<Capture> {
    match transport {
        Transport::Api(client, _) => {
            let note = client.read_note_json(vault_path).await.ok()?;
            Some(Capture {
                frontmatter: frontmatter_from_json(&note.frontmatter),
                recency: note.stat.mtime,
                path: vault_path.to_string(),
            })
        }
        Transport::Fs(writer) => match writer.read_file_with_mtime(vault_path) {
            Ok((content, mtime)) => Some(Capture {
                frontmatter: parse_frontmatter(&content),
                recency: mtime,
                path: vault_path.to_string(),
            }),
            Err(TransportReadError::NotFound) => None,
            Err(_) => None,
        },
    }
}

/// Convert an Obsidian note+json frontmatter object into Pour's `Frontmatter`
/// shape, so both transport paths hand the resolver the same value type.
///
/// Scalars (string/number/bool) become `Scalar`; arrays become `List`; nested
/// objects/nulls are skipped (out of L1's frontmatter subset).
fn frontmatter_from_json(map: &serde_json::Map<String, Value>) -> Frontmatter {
    let mut fm = Frontmatter::new();
    for (key, value) in map {
        match value {
            Value::String(s) => {
                fm.insert(key.clone(), FrontmatterValue::Scalar(s.clone()));
            }
            Value::Number(n) => {
                fm.insert(key.clone(), FrontmatterValue::Scalar(n.to_string()));
            }
            Value::Bool(b) => {
                fm.insert(key.clone(), FrontmatterValue::Scalar(b.to_string()));
            }
            Value::Array(items) => {
                let strs: Vec<String> = items
                    .iter()
                    .filter_map(|v| match v {
                        Value::String(s) => Some(s.clone()),
                        Value::Number(n) => Some(n.to_string()),
                        Value::Bool(b) => Some(b.to_string()),
                        _ => None,
                    })
                    .collect();
                fm.insert(key.clone(), FrontmatterValue::List(strs));
            }
            // null / object → not part of the L1 subset; skip.
            _ => {}
        }
    }
    fm
}

/// Build the JsonLogic predicate that requires the first `tier_len` match
/// keys to equal the current form values.
///
/// No caller uses it at runtime. The resolver filters and scores in-process
/// (see module docs). It is the tested, injection-safe `/search/` query a
/// future server-side filter would send. Returns `None` when any of those keys
/// lacks a value, since the query can't be built.
pub fn build_tier_predicate(
    plan: &PriorsPlan,
    tier_len: usize,
    match_values: &HashMap<String, String>,
) -> Option<Value> {
    let keys = plan.match_keys.get(..tier_len)?;
    if keys.is_empty() {
        return None;
    }

    let mut pairs: Vec<(&MatchKey, &str)> = Vec::with_capacity(keys.len());
    for key in keys {
        let raw = match_values.get(&key.field)?;
        let value = raw.trim();
        if value.is_empty() {
            return None;
        }
        // For wikilink keys, the target is the stripped form; the builder emits
        // both bare and `[[wrapped]]` comparisons.
        pairs.push((key, value));
    }

    Some(build_predicate(&pairs))
}

/// Join a vault directory and a note stem into a vault-relative `.md` path.
fn join_vault_path(dir: &str, stem: &str) -> String {
    format!("{}.md", join_folder(dir, stem))
}

/// Join a vault directory and a child name into a vault-relative path.
fn join_folder(dir: &str, name: &str) -> String {
    let dir = dir.trim_end_matches('/');
    if dir.is_empty() {
        name.to_string()
    } else {
        format!("{dir}/{name}")
    }
}
