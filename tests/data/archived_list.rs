//! `data::list_archived`: a field's archived options with their `last_removed`
//! dates, for `Ctrl+E`, over the filesystem and over the stand-in Obsidian.
//!
//! None of these tests binds a `StateHome`, so if the helper touched the
//! `state.json` cache, `paths::pour_home()` would panic (the `test-guard`
//! feature). Names and dates are invented.

use std::path::Path;
use std::time::{Duration, Instant};

use pour::config::{Config, FieldConfig};
use pour::data::{ArchivedOption, MAX_ARCHIVED_READS, list_archived, sort_archived};
use pour::transport::Transport;
use pour::transport::fs::FsWriter;

use crate::obsidian::{Obsidian, Reply};

const CONFIG: &str = r#"
[vault]
base_path = "/tmp/vault"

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
name = "tea"
field_type = "dynamic_select"
prompt = "Tea"
source = "Teas"
allow_create = true
create_template = "tea"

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
restock = []

[templates.tea]
path = "Teas/{{name}}.md"

[[templates.tea.fields]]
name = "price"
field_type = "number"
prompt = "Price"

[templates.tea.archive]
folder = "gone"
restock = []
keys = { last_removed = "finished_on" }

[templates.grinder]
path = "Grinders/{{name}}.md"

[[templates.grinder.fields]]
name = "price"
field_type = "number"
prompt = "Price"
"#;

fn config() -> Config {
    Config::from_toml(CONFIG).expect("fixture config should load")
}

fn field<'a>(config: &'a Config, name: &str) -> &'a FieldConfig {
    config.modules["brew"]
        .fields
        .iter()
        .find(|f| f.name == name)
        .unwrap()
}

/// A note whose frontmatter holds `lines`.
fn note(lines: &str) -> String {
    format!("---\ndate: 2026-01-05\n{lines}---\n\nBody.\n")
}

fn vault(files: &[(&str, String)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (file, content) in files {
        let path = dir.path().join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }
    dir
}

fn fs(root: &Path) -> Transport {
    Transport::Fs(FsWriter::new(root.to_path_buf()))
}

fn option(name: &str, removed: Option<&str>) -> ArchivedOption {
    ArchivedOption {
        name: name.to_string(),
        removed: removed.map(str::to_string),
    }
}

/// Five archived beans and one on the shelf: two dated, one with a quoted
/// date, one with a date in another format, and one with no date.
fn beans() -> Vec<(&'static str, String)> {
    vec![
        ("Beans/Night Owl.md", note("status: shelf\n")),
        (
            "Beans/archive/Amber Hill.md",
            note("last_removed: 2026-02-10\n"),
        ),
        ("Beans/archive/Blue Door.md", note("status: archived\n")),
        (
            "Beans/archive/Cedar Row.md",
            note("last_removed: \"2026-04-22\"\n"),
        ),
        (
            "Beans/archive/Dusk Washed.md",
            note("last_removed: 03/05/26\n"),
        ),
        (
            "Beans/archive/Elm Street.md",
            note("last_removed: 2026-03-01\n"),
        ),
    ]
}

/// What the listing gives for [`beans`], newest first, then the undated in
/// listing order.
fn beans_listed() -> Vec<ArchivedOption> {
    vec![
        option("Cedar Row", Some("2026-04-22")),
        option("Elm Street", Some("2026-03-01")),
        option("Amber Hill", Some("2026-02-10")),
        option("Blue Door", None),
        option("Dusk Washed", None),
    ]
}

#[tokio::test]
async fn archived_options_sort_newest_first_and_undated_last_on_both_transports() {
    let root = vault(&beans());
    let config = config();
    let bean = field(&config, "bean");

    let over_fs = list_archived(&fs(root.path()), &config, bean)
        .await
        .unwrap();
    assert_eq!(over_fs, beans_listed());

    let obsidian = Obsidian::over(root.path(), |_| None);
    let over_api = list_archived(&obsidian.transport(root.path()), &config, bean)
        .await
        .unwrap();
    assert_eq!(over_api, beans_listed());

    // One listing, then one GET per archived note, and nothing written.
    let requests = obsidian.requests();
    assert_eq!(requests.len(), 6, "{requests:?}");
    assert_eq!(requests[0].path, "/vault/Beans/archive/");
    assert!(requests.iter().all(|r| r.method == "GET"), "{requests:?}");
}

#[tokio::test]
async fn the_date_key_comes_from_the_archive_keys() {
    // `tea` names its key `finished_on`, and its folder `gone`.
    let root = vault(&[
        (
            "Teas/gone/Green Hill.md",
            note("last_removed: 2026-05-01\nfinished_on: 2026-02-02\n"),
        ),
        ("Teas/gone/Iron Gate.md", note("last_removed: 2026-05-02\n")),
    ]);
    let config = config();
    let found = list_archived(&fs(root.path()), &config, field(&config, "tea"))
        .await
        .unwrap();
    assert_eq!(
        found,
        [
            option("Green Hill", Some("2026-02-02")),
            option("Iron Gate", None)
        ]
    );
}

#[tokio::test]
async fn a_missing_or_empty_archive_folder_lists_nothing() {
    let root = vault(&[("Beans/Night Owl.md", note(""))]);
    let config = config();
    let bean = field(&config, "bean");
    let found = list_archived(&fs(root.path()), &config, bean)
        .await
        .unwrap();
    assert!(found.is_empty());
    let obsidian = Obsidian::over(root.path(), |_| None);
    let found = list_archived(&obsidian.transport(root.path()), &config, bean)
        .await
        .unwrap();
    assert!(found.is_empty(), "a 404 is nothing archived");
}

#[tokio::test]
async fn a_500_on_the_archive_listing_is_an_error() {
    let root = vault(&beans());
    let obsidian = Obsidian::over(root.path(), |r| {
        (r.path == "/vault/Beans/archive/").then_some(Reply::Status(500))
    });
    let config = config();
    let found = list_archived(
        &obsidian.transport(root.path()),
        &config,
        field(&config, "bean"),
    )
    .await;
    let error = found.expect_err("a 500 is not an empty archive");
    assert!(format!("{error:#}").contains("500"), "{error:#}");
}

#[tokio::test]
async fn a_failed_read_leaves_that_option_undated_and_the_rest_listed() {
    let root = vault(&beans());
    let obsidian = Obsidian::over(root.path(), |r| {
        r.path.contains("Cedar%20Row").then_some(Reply::Status(500))
    });
    let config = config();
    let found = list_archived(
        &obsidian.transport(root.path()),
        &config,
        field(&config, "bean"),
    )
    .await
    .unwrap();
    assert_eq!(
        found,
        [
            option("Elm Street", Some("2026-03-01")),
            option("Amber Hill", Some("2026-02-10")),
            option("Blue Door", None),
            option("Cedar Row", None),
            option("Dusk Washed", None),
        ]
    );
}

#[tokio::test]
async fn an_unreachable_api_stops_the_reads_after_one_timeout() {
    // The first note read hangs until the client's 5-second timeout. Reading
    // on would cost one timeout per note.
    let root = vault(&beans());
    let obsidian = Obsidian::over(root.path(), |r| {
        (r.path != "/vault/Beans/archive/").then_some(Reply::Hang)
    });
    let config = config();
    let started = Instant::now();
    let found = list_archived(
        &obsidian.transport(root.path()),
        &config,
        field(&config, "bean"),
    )
    .await
    .unwrap();
    assert!(started.elapsed() < Duration::from_secs(9));
    assert_eq!(obsidian.requests().len(), 2, "the listing and one read");
    let names: Vec<_> = found.iter().map(|o| o.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "Amber Hill",
            "Blue Door",
            "Cedar Row",
            "Dusk Washed",
            "Elm Street"
        ]
    );
    assert!(found.iter().all(|o| o.removed.is_none()));
}

#[tokio::test]
async fn only_the_first_500_notes_are_read() {
    // Every note has the same date, so the sort keeps listing order and the
    // one past the cap comes last, undated.
    let files: Vec<(String, String)> = (0..=MAX_ARCHIVED_READS)
        .map(|i| {
            (
                format!("Beans/archive/Bean {i:03}.md"),
                note("last_removed: 2026-02-10\n"),
            )
        })
        .collect();
    let files: Vec<(&str, String)> = files.iter().map(|(f, c)| (f.as_str(), c.clone())).collect();
    let root = vault(&files);
    let config = config();
    let found = list_archived(&fs(root.path()), &config, field(&config, "bean"))
        .await
        .unwrap();
    assert_eq!(MAX_ARCHIVED_READS, 500);
    assert_eq!(found.len(), 501);
    assert!(found[..500].iter().all(|o| o.removed.is_some()));
    assert_eq!(found[500], option("Bean 500", None));
}

#[tokio::test]
async fn a_field_without_an_archive_table_sends_no_request() {
    let root = vault(&[("Grinders/archive/Burr One.md", note(""))]);
    let obsidian = Obsidian::over(root.path(), |_| None);
    let config = config();
    let found = list_archived(
        &obsidian.transport(root.path()),
        &config,
        field(&config, "grinder"),
    )
    .await
    .unwrap();
    assert!(found.is_empty());
    assert!(obsidian.requests().is_empty());
}

#[test]
fn sorting_keeps_listing_order_within_a_date_and_among_the_undated() {
    let mut options = vec![
        option("A", None),
        option("B", Some("2026-01-01")),
        option("C", None),
        option("D", Some("2026-03-01")),
        option("E", Some("2026-01-01")),
    ];
    sort_archived(&mut options);
    let names: Vec<_> = options.iter().map(|o| o.name.as_str()).collect();
    assert_eq!(names, ["D", "B", "E", "A", "C"]);
}

#[tokio::test]
async fn a_last_removed_with_a_trailing_comment_still_counts() {
    let root = vault(&[(
        "Beans/archive/Amber Hill.md",
        note("last_removed: 2026-02-10  # finished early\n"),
    )]);
    let config = config();
    let found = list_archived(&fs(root.path()), &config, field(&config, "bean"))
        .await
        .unwrap();
    assert_eq!(found, [option("Amber Hill", Some("2026-02-10"))]);
}
