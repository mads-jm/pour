//! `data::fetch_field_options`: shelf order on an archive-enabled field
//! (option-archive spec §8.2), over the filesystem and over the stand-in
//! Obsidian, and what it costs the fields that aren't in shelf order.
//!
//! The cache is a temp file, never `state.json`. Names and dates are
//! invented.

use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};

use chrono::NaiveDate;
use pour::config::{Config, FieldConfig};
use pour::data::cache::Cache;
use pour::data::shelf_order::{shelf_date, sort_shelf};
use pour::data::{FieldOptions, MAX_SHELF_READS, OptionsTier, ShelfDate, fetch_field_options};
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
name = "bean_listed"
field_type = "dynamic_select"
prompt = "Bean, as listed"
source = "Beans"
allow_create = true
create_template = "bean"
order = "listing"

[[modules.brew.fields]]
name = "kettle"
field_type = "dynamic_select"
prompt = "Kettle"
source = "Beans"

[[modules.brew.fields]]
name = "tea"
field_type = "dynamic_select"
prompt = "Tea"
source = "Teas/"
allow_create = true
create_template = "tea"

[templates.bean]
path = "Beans/{{name}}.md"

[[templates.bean.fields]]
name = "roasted"
field_type = "text"
prompt = "Roasted"
format = "date"

[templates.bean.archive]
folder = "archive"
restock = ["roasted"]
order = ["roasted", "last_added", "date"]

[templates.tea]
path = "Teas/{{name}}.md"

[[templates.tea.fields]]
name = "price"
field_type = "number"
prompt = "Price"

[templates.tea.archive]
folder = "archive"
restock = []
keys = { last_added = "in_on" }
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
    format!("---\n{lines}---\n\nBody.\n")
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

fn day(s: &str) -> NaiveDate {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
}

fn first(s: &str) -> Option<ShelfDate> {
    Some(ShelfDate {
        date: day(s),
        fallback: false,
    })
}

fn later(s: &str) -> Option<ShelfDate> {
    Some(ShelfDate {
        date: day(s),
        fallback: true,
    })
}

/// Five beans on the shelf, in listing order, whose dates come from
/// different keys, and one archived bean that is never read.
fn beans() -> Vec<(&'static str, String)> {
    vec![
        // `roasted`, with a comment after it.
        (
            "Beans/Amber Hill.md",
            note("date: 2026-01-01\nroasted: 2026-04-02  # first bag\nlast_added: 2026-04-05\n"),
        ),
        // A legacy `roasted`, so `last_added`.
        (
            "Beans/Blue Door.md",
            note("date: 2026-01-02\nroasted: 03/05/26\nlast_added: 2026-02-01\n"),
        ),
        // Only `date`.
        ("Beans/Cedar Row.md", note("date: 2026-05-01\n")),
        // Nothing usable.
        (
            "Beans/Dusk Washed.md",
            note("date: 07.15.2026\nroasted: 9/11/2026\n"),
        ),
        // A quoted `roasted`.
        (
            "Beans/Elm Street.md",
            note("roasted: \"2026-01-15\"\nlast_added: 2026-01-20\n"),
        ),
        ("Beans/archive/Fir Lane.md", note("roasted: 2025-01-01\n")),
    ]
}

/// What shelf order gives for [`beans`].
fn beans_sorted() -> Vec<String> {
    [
        "Elm Street",
        "Blue Door",
        "Amber Hill",
        "Cedar Row",
        "Dusk Washed",
    ]
    .map(String::from)
    .to_vec()
}

fn beans_dates() -> HashMap<String, Option<ShelfDate>> {
    [
        ("Elm Street", first("2026-01-15")),
        ("Blue Door", later("2026-02-01")),
        ("Amber Hill", first("2026-04-02")),
        ("Cedar Row", later("2026-05-01")),
        ("Dusk Washed", None),
    ]
    .into_iter()
    .map(|(n, d)| (n.to_string(), d))
    .collect()
}

fn names(found: &FieldOptions) -> Vec<&str> {
    found.options.iter().map(String::as_str).collect()
}

async fn fetch(
    transport: &Transport,
    config: &Config,
    name: &str,
    cache: &mut Cache,
) -> FieldOptions {
    let field = field(config, name);
    let source = field.source.clone().unwrap();
    fetch_field_options(transport, config, "brew", field, &source, cache).await
}

#[tokio::test]
async fn shelf_order_sorts_oldest_first_by_the_first_dated_key_on_both_transports() {
    let root = vault(&beans());
    let config = config();
    let mut cache = Cache::load_from(root.path().join("cache.json"));

    let over_fs = fetch(&fs(root.path()), &config, "bean", &mut cache).await;
    assert_eq!(over_fs.options, beans_sorted());
    assert_eq!(over_fs.tier, OptionsTier::Transport);
    assert_eq!(over_fs.dates, beans_dates());

    let obsidian = Obsidian::over(root.path(), |_| None);
    let over_api = fetch(
        &obsidian.transport(root.path()),
        &config,
        "bean",
        &mut cache,
    )
    .await;
    assert_eq!(over_api, over_fs);

    // One listing, then one GET per on-shelf note, one at a time. The
    // archived note isn't read.
    let requests = obsidian.requests();
    assert_eq!(requests.len(), 6, "{requests:?}");
    assert_eq!(requests[0].path, "/vault/Beans/");
    assert!(requests.iter().all(|r| r.method == "GET"), "{requests:?}");
    assert!(
        !requests.iter().any(|r| r.path.contains("Fir")),
        "{requests:?}"
    );
}

#[tokio::test]
async fn the_cache_keeps_the_names_in_listing_order() {
    let root = vault(&beans());
    let config = config();
    let mut cache = Cache::load_from(root.path().join("cache.json"));
    fetch(&fs(root.path()), &config, "bean", &mut cache).await;
    assert_eq!(
        cache.get("Beans").unwrap(),
        [
            "Amber Hill",
            "Blue Door",
            "Cedar Row",
            "Dusk Washed",
            "Elm Street"
        ]
    );
}

#[tokio::test]
async fn fields_not_in_shelf_order_send_only_the_listing() {
    let root = vault(&beans());
    let config = config();
    let mut cache = Cache::load_from(root.path().join("cache.json"));
    let listing_order = [
        "Amber Hill",
        "Blue Door",
        "Cedar Row",
        "Dusk Washed",
        "Elm Street",
    ];
    // `bean_listed` shares bean's template with `order = "listing"`, and
    // `kettle` has no template at all.
    for name in ["bean_listed", "kettle"] {
        let obsidian = Obsidian::over(root.path(), |_| None);
        let found = fetch(&obsidian.transport(root.path()), &config, name, &mut cache).await;
        assert_eq!(names(&found), listing_order, "{name}");
        assert!(found.dates.is_empty(), "{name}");
        let requests = obsidian.requests();
        assert_eq!(requests.len(), 1, "{name}: {requests:?}");
        assert_eq!(requests[0].path, "/vault/Beans/");
    }
}

#[tokio::test]
async fn options_from_the_cache_are_not_read_and_keep_the_cached_order() {
    let root = vault(&beans());
    let config = config();
    let mut cache = Cache::load_from(root.path().join("cache.json"));
    cache.set("Beans", vec!["Elm Street".into(), "Amber Hill".into()]);
    let obsidian = Obsidian::over(root.path(), |r| {
        (r.path == "/vault/Beans/").then_some(Reply::Status(500))
    });
    let found = fetch(
        &obsidian.transport(root.path()),
        &config,
        "bean",
        &mut cache,
    )
    .await;
    assert_eq!(found.tier, OptionsTier::Cache);
    assert_eq!(names(&found), ["Elm Street", "Amber Hill"]);
    assert!(found.dates.is_empty());
    assert_eq!(obsidian.requests().len(), 1, "the listing only");

    // Nothing cached either: the empty tier, still with no read.
    let mut empty = Cache::load_from(root.path().join("empty.json"));
    let found = fetch(
        &obsidian.transport(root.path()),
        &config,
        "bean",
        &mut empty,
    )
    .await;
    assert_eq!(found.tier, OptionsTier::Empty);
    assert!(found.options.is_empty() && found.dates.is_empty());
    assert_eq!(obsidian.requests().len(), 2);
}

#[tokio::test]
async fn the_default_order_reads_the_renamed_last_added_key_then_date() {
    // `tea` has no `order`, and names its `last_added` key `in_on`. Its
    // source ends in a slash.
    let root = vault(&[
        (
            "Teas/Green Hill.md",
            note("date: 2026-03-01\nin_on: 2026-06-01\n"),
        ),
        (
            "Teas/Iron Gate.md",
            note("date: 2026-02-01\nlast_added: 2026-01-01\n"),
        ),
        ("Teas/Jade Cup.md", note("in_on: 2026-05-01\n")),
    ]);
    let config = config();
    let mut cache = Cache::load_from(root.path().join("cache.json"));
    let found = fetch(&fs(root.path()), &config, "tea", &mut cache).await;
    assert_eq!(names(&found), ["Iron Gate", "Jade Cup", "Green Hill"]);
    assert_eq!(found.dates["Iron Gate"], later("2026-02-01"));
    assert_eq!(found.dates["Jade Cup"], first("2026-05-01"));
    assert_eq!(found.dates["Green Hill"], first("2026-06-01"));
}

#[tokio::test]
async fn a_failed_read_leaves_that_option_undated_and_last() {
    let root = vault(&beans());
    let obsidian = Obsidian::over(root.path(), |r| {
        r.path
            .contains("Elm%20Street")
            .then_some(Reply::Status(500))
    });
    let config = config();
    let mut cache = Cache::load_from(root.path().join("cache.json"));
    let found = fetch(
        &obsidian.transport(root.path()),
        &config,
        "bean",
        &mut cache,
    )
    .await;
    assert_eq!(
        names(&found),
        [
            "Blue Door",
            "Amber Hill",
            "Cedar Row",
            "Dusk Washed",
            "Elm Street"
        ]
    );
    assert_eq!(found.dates["Elm Street"], None);
    assert_eq!(found.tier, OptionsTier::Transport);
}

#[tokio::test]
async fn an_unreachable_api_stops_the_reads_after_one_timeout() {
    // The first note read hangs until the client's 5-second timeout.
    let root = vault(&beans());
    let obsidian = Obsidian::over(root.path(), |r| {
        (r.path != "/vault/Beans/").then_some(Reply::Hang)
    });
    let config = config();
    let mut cache = Cache::load_from(root.path().join("cache.json"));
    let started = Instant::now();
    let found = fetch(
        &obsidian.transport(root.path()),
        &config,
        "bean",
        &mut cache,
    )
    .await;
    assert!(started.elapsed() < Duration::from_secs(9));
    assert_eq!(obsidian.requests().len(), 2, "the listing and one read");
    // Nothing is dated, so the listing order stands.
    assert_eq!(
        names(&found),
        [
            "Amber Hill",
            "Blue Door",
            "Cedar Row",
            "Dusk Washed",
            "Elm Street"
        ]
    );
    assert!(found.dates.values().all(Option::is_none));
}

#[tokio::test]
async fn only_the_first_500_notes_are_read() {
    // Note 0 is the newest, so it sorts last among the dated, and the one
    // past the cap comes after it, undated.
    let files: Vec<(String, String)> = (0..=MAX_SHELF_READS)
        .map(|i| {
            let date = if i == 0 { "2026-03-01" } else { "2026-02-10" };
            (
                format!("Beans/Bean {i:03}.md"),
                note(&format!("roasted: {date}\n")),
            )
        })
        .collect();
    let files: Vec<(&str, String)> = files.iter().map(|(f, c)| (f.as_str(), c.clone())).collect();
    let root = vault(&files);
    let config = config();
    let mut cache = Cache::load_from(root.path().join("cache.json"));
    let found = fetch(&fs(root.path()), &config, "bean", &mut cache).await;
    assert_eq!(MAX_SHELF_READS, 500);
    assert_eq!(found.options.len(), 501);
    assert_eq!(found.options[0], "Bean 001");
    assert_eq!(found.options[499], "Bean 000");
    assert_eq!(found.options[500], "Bean 500");
    assert_eq!(found.dates["Bean 500"], None);
}

#[test]
fn ties_and_the_undated_keep_listing_order() {
    let mut options = vec![
        ("a".to_string(), None),
        ("b".to_string(), first("2026-02-01")),
        ("c".to_string(), later("2026-01-01")),
        ("d".to_string(), None),
        ("e".to_string(), later("2026-02-01")),
    ];
    sort_shelf(&mut options);
    let order: Vec<&str> = options.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(order, ["c", "b", "e", "a", "d"]);
}

#[test]
fn shelf_date_takes_the_first_key_holding_a_date() {
    let keys = ["roasted", "last_added", "date"];
    let n = note("roasted: \nlast_added: 2026-13-01\ndate: 2026-02-03\n");
    assert_eq!(shelf_date(&n, &keys), later("2026-02-03"));
    let n = note("date: 2026-02-03\nroasted: '2026-01-09'\n");
    assert_eq!(shelf_date(&n, &keys), first("2026-01-09"));
    assert_eq!(shelf_date("no frontmatter", &keys), None);
}
