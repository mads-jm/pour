//! Archive, restock and the shelf screen's fixes (`src/shelf/`), run over
//! the filesystem transport and over the stand-in Obsidian, which must leave
//! the vault the same.
//!
//! The notes are invented and shaped like the ones Pour will meet.

mod archive;
mod fix;
mod log;
#[path = "../support/obsidian.rs"]
mod obsidian;
mod restock;
mod seed;

use std::collections::{BTreeMap, HashMap};
use std::fmt::Debug;
use std::path::Path;

use chrono::NaiveDate;
use pour::config::{Config, TemplateConfig};
use pour::shelf::{ArchiveError, Refusal, Refused, RestockError};
use pour::transport::Transport;
use pour::transport::fs::FsWriter;

use obsidian::{Obsidian, Reply, Request};

pub const DIR: &str = "Beans";
pub const NAME: &str = "Night Owl - Porchlight";
pub const SHELF: &str = "Beans/Night Owl - Porchlight.md";
pub const ARCHIVED: &str = "Beans/archive/Night Owl - Porchlight.md";

pub fn today() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 12, 9).unwrap()
}

/// A config whose `bean` template has `archive` as its archive table, and
/// whose notes go in `folder`.
pub fn config(folder: &str, archive: &str) -> String {
    format!(
        r#"
[vault]
base_path = "/tmp/vault"

[modules.coffee]
mode = "create"
path = "Coffee/log.md"

[[modules.coffee.fields]]
name = "bean"
field_type = "dynamic_select"
prompt = "Bean"
source = "{folder}"
allow_create = true
create_template = "bean"

[templates.bean]
path = "{folder}/{{{{name}}}}.md"

[[templates.bean.fields]]
name = "roaster"
field_type = "text"
prompt = "Roaster"

[[templates.bean.fields]]
name = "roast_date"
field_type = "text"
prompt = "Roast date"
format = "date"

[[templates.bean.fields]]
name = "bag_weight_g"
field_type = "number"
prompt = "Weight"

[[templates.bean.fields]]
name = "price"
field_type = "number"
prompt = "Price"

[[templates.bean.fields]]
name = "source"
field_type = "text"
prompt = "Bought from"

{archive}
"#
    )
}

/// Labels and a renamed count key, so a test can tell the table's values from
/// the defaults.
pub const LABELLED: &str = r###"
[templates.bean.archive]
folder = "archive"
restock = ["roast_date", "bag_weight_g", "price", "source"]
heading = "## Bags"
labels = { roast_date = "roast", bag_weight_g = "g", price = "$" }

[templates.bean.archive.keys]
count = "bags"
"###;

/// Every default: `## Log`, `stocked`, `status`, `shelf`, `archived`.
pub const DEFAULTS: &str = r#"
[templates.bean.archive]
folder = "archive"
restock = ["price"]
"#;

pub fn template_from(toml: &str) -> TemplateConfig {
    let config = Config::from_toml(toml).expect("fixture config should load");
    config.templates.unwrap().remove("bean").unwrap()
}

/// The `bean` template with [`LABELLED`].
pub fn template() -> TemplateConfig {
    template_from(&config(DIR, LABELLED))
}

/// Restock values by field name.
pub fn values(pairs: &[(&str, &str)]) -> HashMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

// ─── Vaults ──────────────────────────────────────────────────────────────────

/// Every path under a vault, relative and with `/`: a file's text, a link's
/// target, or `<folder>`.
pub type Files = BTreeMap<String, String>;

pub fn files(entries: &[(&str, &str)]) -> Files {
    let mut files = Files::new();
    for (path, content) in entries {
        let mut folder = String::new();
        for part in path.split('/').collect::<Vec<_>>().split_last().unwrap().1 {
            folder = if folder.is_empty() {
                part.to_string()
            } else {
                format!("{folder}/{part}")
            };
            files.insert(folder.clone(), "<folder>".to_string());
        }
        files.insert(path.to_string(), content.to_string());
    }
    files
}

fn vault(files: &Files) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (path, content) in files {
        let full = dir.path().join(path);
        if content == "<folder>" {
            std::fs::create_dir_all(full).unwrap();
        } else if let Some(target) = content.strip_prefix("-> ") {
            std::fs::create_dir_all(full.parent().unwrap()).unwrap();
            #[cfg(unix)]
            std::os::unix::fs::symlink(target, full).unwrap();
            #[cfg(not(unix))]
            panic!("no symlinks here: {target}");
        } else {
            std::fs::create_dir_all(full.parent().unwrap()).unwrap();
            std::fs::write(full, content).unwrap();
        }
    }
    dir
}

pub fn snapshot(root: &Path) -> Files {
    let mut found = Files::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            let relative = path.strip_prefix(root).unwrap().to_string_lossy();
            let relative = relative.replace('\\', "/");
            let kind = std::fs::symlink_metadata(&path).unwrap().file_type();
            let content = if kind.is_symlink() {
                format!("-> {}", std::fs::read_link(&path).unwrap().display())
            } else if kind.is_dir() {
                pending.push(path.clone());
                "<folder>".to_string()
            } else {
                String::from_utf8(std::fs::read(&path).unwrap()).unwrap()
            };
            found.insert(relative, content);
        }
    }
    found
}

// ─── Running an operation ────────────────────────────────────────────────────

/// One operation, run on two copies of a vault.
pub struct Run<T> {
    pub fs: T,
    pub api: T,
    pub before: Files,
    /// The vault afterwards, the same for both.
    pub after: Files,
    /// What the stand-in Obsidian was sent.
    pub requests: Vec<Request>,
}

impl<T> Run<T> {
    pub fn results(&self) -> [&T; 2] {
        [&self.fs, &self.api]
    }

    pub fn puts(&self) -> usize {
        self.requests.iter().filter(|r| r.method == "PUT").count()
    }
}

/// Run `op` on a vault of `before`, over each backend.
pub async fn on_both<T>(before: &Files, op: impl AsyncFn(&Transport) -> T) -> Run<T> {
    let fs_vault = vault(before);
    let fs = op(&Transport::Fs(FsWriter::new(fs_vault.path().to_path_buf()))).await;

    let api_vault = vault(before);
    let obsidian = Obsidian::over(api_vault.path(), |_| None);
    let api = op(&obsidian.transport(api_vault.path())).await;

    let after = snapshot(fs_vault.path());
    assert_eq!(after, snapshot(api_vault.path()), "the backends disagree");
    Run {
        fs,
        api,
        before: before.clone(),
        after,
        requests: obsidian.requests(),
    }
}

/// Run `op` over the stand-in Obsidian only, which hands each request to
/// `first` before serving it. `first` is built from the vault's root.
pub async fn on_api<T, F>(
    before: &Files,
    first: impl FnOnce(&Path) -> F,
    op: impl AsyncFn(&Transport) -> T,
) -> (T, Files, Vec<Request>)
where
    F: Fn(&Request) -> Option<Reply> + Send + 'static,
{
    let root = vault(before);
    let obsidian = Obsidian::over(root.path(), first(root.path()));
    let result = op(&obsidian.transport(root.path())).await;
    (result, snapshot(root.path()), obsidian.requests())
}

/// The refusal inside an operation's result, if it was refused.
pub trait Outcome: Debug {
    fn refused(&self) -> Option<&Refused>;
}

impl Outcome for Result<(), ArchiveError> {
    fn refused(&self) -> Option<&Refused> {
        match self {
            Err(ArchiveError::Refused(refused)) => Some(refused),
            _ => None,
        }
    }
}

impl Outcome for Result<(), RestockError> {
    fn refused(&self) -> Option<&Refused> {
        match self {
            Err(RestockError::Refused(refused)) => Some(refused),
            _ => None,
        }
    }
}

/// Both backends refused for a reason `is`, naming the note, and nothing in
/// the vault changed or was sent to be written.
pub fn assert_refused<T: Outcome>(run: &Run<T>, is: impl Fn(&Refusal) -> bool) {
    for result in run.results() {
        let refused = result
            .refused()
            .unwrap_or_else(|| panic!("expected a refusal, got {result:?}"));
        assert!(is(&refused.reason), "wrong refusal: {refused:?}");
        assert!(refused.note.contains(NAME), "{refused:?}");
        assert!(refused.to_string().starts_with(&refused.note), "{refused}");
    }
    assert_eq!(run.after, run.before, "a refusal must change nothing");
    assert_eq!(run.puts(), 0, "a refusal must send no write");
}

/// Both backends succeeded.
pub fn assert_ok<T: Debug, E: Debug>(run: &Run<Result<T, E>>) {
    for result in run.results() {
        assert!(result.is_ok(), "expected success, got {result:?}");
    }
}

// ─── Notes ───────────────────────────────────────────────────────────────────

/// A note with a two-row log whose last row is open, and a count key that
/// says 5.
pub const LOGGED: &str = "\
---
date: 2026-04-14
name: Night Owl - Porchlight
roaster: \"[[Night Owl]]\"
status: shelf
roast_date: 2026-08-20
bag_weight_g: \"340\"
price: \"19\"
source: market
bags: 5
last_added: 2026-08-25
last_removed: 2026-05-03
---

## Bags

| added      | roast      | g   | $  | source | removed    |
|------------|------------|-----|----|--------|------------|
| 2026-04-14 |            | 340 |    |        | 2026-05-03 |
| 2026-08-25 | 2026-08-20 | 340 | 19 | market |            |

Text after the table.

## Notes

Bought on Fridays.
";

/// The open row of [`LOGGED`].
pub const OPEN_ROW: &str = "| 2026-08-25 | 2026-08-20 | 340 | 19 | market |            |\n";

/// [`LOGGED`] with its last row closed on 2026-11-02.
pub fn closed() -> String {
    LOGGED.replace(
        OPEN_ROW,
        "| 2026-08-25 | 2026-08-20 | 340 | 19 | market | 2026-11-02 |\n",
    )
}

/// [`LOGGED`] with its table cut down to the header.
pub fn header_only() -> String {
    LOGGED
        .replace(
            "| 2026-04-14 |            | 340 |    |        | 2026-05-03 |\n",
            "",
        )
        .replace(OPEN_ROW, "")
}

/// Ends at the closing `---`, has no `price` or `source`, and a `roast_date`
/// that isn't `YYYY-MM-DD`.
pub const NO_BODY: &str = "---\ndate: 2026-02-11\nname: Harbour - El Faro\nroaster: Harbour\nroast_date: 01.28.2026\norigin: Peru\nprocess: Washed\nbag_weight_g: \"300\"\n---\n";

/// Every restock key, and a one-line body with no newline at the end.
pub const ONE_LINE_BODY: &str = "---\ndate: 2026-04-02\nname: Tall Grass\nroaster: MMXI\nroast_date: 2026-03-20\nbag_weight_g: \"250\"\nprice: \"18\"\nsource: corner shop\n---\nthe house blend, bought again whenever it is cheap";

/// No `date` key.
pub const NO_DATE: &str =
    "---\nname: OO - Dos Rios\norigin: Guatemala\nbag_weight_g: \"250\"\n---\n";

/// The log [`LABELLED`] seeds, ending with `rows`.
pub fn seeded(rows: &[&str]) -> String {
    let mut table = "## Bags\n\n| added | roast | g | $ | source | removed |\n| --- | --- | --- | --- | --- | --- |".to_string();
    for row in rows {
        table.push('\n');
        table.push_str(row);
    }
    table
}
