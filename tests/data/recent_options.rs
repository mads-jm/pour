//! `recent_options.json` and recent order (option-archive spec §8.2): the
//! sort, recording at save time, pruning, and `data::fetch_field_options`
//! on a field in recent order. Every timestamp is fixed; names are invented.

use std::collections::BTreeMap;
use std::path::Path;

use chrono::{DateTime, TimeZone, Utc};
use pour::config::{Config, FieldConfig};
use pour::data::cache::Cache;
use pour::data::recent_options::{
    RecentEntries, RecentOptions, RecentPick, apply_picks, load_recent, note_stem, recent_key,
    record_recent, sort_recent,
};
use pour::data::{OptionsTier, fetch_field_options};
use pour::transport::Transport;
use pour::transport::fs::FsWriter;

use crate::common::StateHome;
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
order = "recent"

[[modules.brew.fields]]
name = "kettle"
field_type = "dynamic_select"
prompt = "Kettle"
source = "Beans"

[templates.bean]
path = "Beans/{{name}}.md"

[[templates.bean.fields]]
name = "roasted"
field_type = "text"
prompt = "Roasted"

[templates.bean.archive]
folder = "archive"
restock = []
"#;

fn at(h: u32, m: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 10, h, m, 0).unwrap()
}

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

fn entries(list: &[(&str, &str)]) -> RecentEntries {
    list.iter()
        .map(|(n, t)| (n.to_string(), t.to_string()))
        .collect()
}

fn pick(key: &str, name: &str, keep: Option<&[&str]>) -> RecentPick {
    RecentPick {
        key: key.to_string(),
        name: name.to_string(),
        keep: keep.map(names),
    }
}

// --- the sort ----------------------------------------------------------------

#[test]
fn picked_options_go_first_newest_first_compared_as_instants() {
    let mut options = names(&["Amber Hill", "Blue Door", "Cedar Row", "Dune Lot"]);
    // 09:00+02:00 is 07:00Z, earlier than 08:00Z, though it sorts later as a
    // string.
    let entries = entries(&[
        ("Cedar Row", "2026-12-10T09:00:00+02:00"),
        ("Blue Door", "2026-12-10T08:00:00Z"),
    ]);
    sort_recent(&mut options, Some(&entries));
    assert_eq!(
        options,
        names(&["Blue Door", "Cedar Row", "Amber Hill", "Dune Lot"])
    );
}

#[test]
fn unparseable_timestamps_and_ties_keep_the_order_they_came_in() {
    let mut options = names(&[
        "Amber Hill",
        "Blue Door",
        "Cedar Row",
        "Dune Lot",
        "Elm Street",
    ]);
    let entries = entries(&[
        ("Amber Hill", "yesterday"),
        ("Dune Lot", "2026-12-10T08:00:00Z"),
        ("Blue Door", "2026-12-10T08:00:00Z"),
        ("Gone Note", "2026-12-10T10:00:00Z"),
    ]);
    sort_recent(&mut options, Some(&entries));
    assert_eq!(
        options,
        names(&[
            "Blue Door",
            "Dune Lot",
            "Amber Hill",
            "Cedar Row",
            "Elm Street"
        ])
    );
}

#[test]
fn no_entries_leaves_the_order_alone() {
    let mut options = names(&["Cedar Row", "Amber Hill"]);
    sort_recent(&mut options, None);
    assert_eq!(options, names(&["Cedar Row", "Amber Hill"]));
}

// --- recording ---------------------------------------------------------------

#[test]
fn a_pick_stores_its_time_and_a_later_stored_time_stays() {
    let mut recent = RecentOptions::new();
    recent.insert(
        "brew.bean".into(),
        entries(&[
            ("Amber Hill", "2026-12-10T09:30:00Z"),
            ("Blue Door", "2026-12-10T07:00:00Z"),
            ("Cedar Row", "not a time"),
        ]),
    );
    let picks = [
        pick("brew.bean", "Amber Hill", None),
        pick("brew.bean", "Blue Door", None),
        pick("brew.bean", "Cedar Row", None),
    ];
    apply_picks(&mut recent, &picks, at(8, 15));
    assert_eq!(
        recent["brew.bean"],
        entries(&[
            // A late-synced capture doesn't push it down.
            ("Amber Hill", "2026-12-10T09:30:00Z"),
            ("Blue Door", "2026-12-10T08:15:00Z"),
            ("Cedar Row", "2026-12-10T08:15:00Z"),
        ])
    );
}

#[test]
fn keep_prunes_only_the_picked_field_and_the_pick_always_stays() {
    let mut recent = RecentOptions::new();
    recent.insert(
        "brew.bean".into(),
        entries(&[
            ("Amber Hill", "2026-12-01T08:00:00Z"),
            ("Old Lot", "2026-11-01T08:00:00Z"),
        ]),
    );
    recent.insert(
        "brew.kettle".into(),
        entries(&[("Old Lot", "2026-11-01T08:00:00Z")]),
    );
    recent.insert(
        "gone.field".into(),
        entries(&[("Old Lot", "2026-11-01T08:00:00Z")]),
    );
    apply_picks(
        &mut recent,
        &[pick("brew.bean", "New Lot", Some(&["Amber Hill"]))],
        at(8, 0),
    );
    assert_eq!(
        recent["brew.bean"],
        entries(&[
            ("Amber Hill", "2026-12-01T08:00:00Z"),
            ("New Lot", "2026-12-10T08:00:00Z"),
        ])
    );
    assert_eq!(recent["brew.kettle"].len(), 1);
    assert_eq!(recent["gone.field"].len(), 1);
}

#[test]
fn without_keep_nothing_is_pruned() {
    let mut recent = RecentOptions::new();
    recent.insert(
        "brew.bean".into(),
        entries(&[("Old Lot", "2026-11-01T08:00:00Z")]),
    );
    apply_picks(&mut recent, &[pick("brew.bean", "New Lot", None)], at(8, 0));
    assert_eq!(recent["brew.bean"].len(), 2);
}

#[tokio::test]
async fn no_picks_reads_and_writes_nothing() {
    let _home = StateHome::new().await;
    record_recent(&[], at(8, 0)).unwrap();
    assert!(!pour::paths::recent_options_path().exists());
}

#[tokio::test]
async fn the_file_sits_in_the_cache_dir_and_is_read_at_save_time() {
    let _home = StateHome::new().await;
    let path = pour::paths::recent_options_path();
    assert_eq!(path, pour::paths::cache_dir().join("recent_options.json"));

    record_recent(&[pick("brew.bean", "Amber Hill", None)], at(8, 0)).unwrap();
    // Another writer adds an entry after the first save.
    let mut on_disk: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    on_disk["brew.kettle"] = serde_json::json!({ "Steel Pour": "2026-12-10T08:05:00Z" });
    std::fs::write(&path, on_disk.to_string()).unwrap();

    record_recent(&[pick("brew.bean", "Blue Door", None)], at(8, 10)).unwrap();
    let mut expected = RecentOptions::new();
    expected.insert(
        "brew.bean".into(),
        entries(&[
            ("Amber Hill", "2026-12-10T08:00:00Z"),
            ("Blue Door", "2026-12-10T08:10:00Z"),
        ]),
    );
    expected.insert(
        "brew.kettle".into(),
        entries(&[("Steel Pour", "2026-12-10T08:05:00Z")]),
    );
    assert_eq!(load_recent(), expected);
}

#[tokio::test]
async fn an_unparseable_file_reads_as_empty_and_the_next_save_replaces_it() {
    let _home = StateHome::new().await;
    let path = pour::paths::recent_options_path();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "{ not json").unwrap();
    assert!(load_recent().is_empty());

    record_recent(&[pick("brew.bean", "Amber Hill", None)], at(8, 0)).unwrap();
    let mut expected = RecentOptions::new();
    expected.insert(
        "brew.bean".into(),
        entries(&[("Amber Hill", "2026-12-10T08:00:00Z")]),
    );
    assert_eq!(load_recent(), expected);
}

#[tokio::test]
async fn a_directory_in_the_files_place_fails_the_write() {
    let _home = StateHome::new().await;
    std::fs::create_dir_all(pour::paths::recent_options_path()).unwrap();
    assert!(record_recent(&[pick("brew.bean", "Amber Hill", None)], at(8, 0)).is_err());
}

#[test]
fn a_created_notes_name_is_its_file_stem() {
    assert_eq!(note_stem("Beans/Amber Hill.md"), "Amber Hill");
    assert_eq!(note_stem("Beans/St. Kilda.md"), "St. Kilda");
    assert_eq!(note_stem("Top.md"), "Top");
    assert_eq!(recent_key("brew", "bean"), "brew.bean");
}

// --- fetch_field_options -------------------------------------------------------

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

fn vault() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for name in ["Amber Hill", "Blue Door", "Cedar Row", "archive/Fir Lane"] {
        let path = dir.path().join(format!("Beans/{name}.md"));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "---\nroasted: 2026-04-02\n---\n").unwrap();
    }
    dir
}

fn fs(root: &Path) -> Transport {
    Transport::Fs(FsWriter::new(root.to_path_buf()))
}

fn seed_recent() {
    let mut recent = BTreeMap::new();
    recent.insert(
        "brew.bean".to_string(),
        entries(&[
            ("Cedar Row", "2026-12-09T08:00:00Z"),
            ("Blue Door", "2026-12-10T08:00:00Z"),
        ]),
    );
    let path = pour::paths::recent_options_path();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, serde_json::to_string(&recent).unwrap()).unwrap();
}

#[tokio::test]
async fn a_recent_field_sorts_its_listing_with_one_request_and_no_dates() {
    let _home = StateHome::new().await;
    seed_recent();
    let root = vault();
    let config = config();
    let mut cache = Cache::load_from(root.path().join("cache.json"));

    let over_fs = fetch_field_options(
        &fs(root.path()),
        &config,
        "brew",
        field(&config, "bean"),
        "Beans",
        &mut cache,
    )
    .await;
    assert_eq!(
        over_fs.options,
        names(&["Blue Door", "Cedar Row", "Amber Hill"])
    );
    assert_eq!(over_fs.tier, OptionsTier::Transport);
    assert!(over_fs.dates.is_empty());

    // Archive-enabled template, but no note read and no archive listing.
    let obsidian = Obsidian::over(root.path(), |_| None);
    let over_api = fetch_field_options(
        &obsidian.transport(root.path()),
        &config,
        "brew",
        field(&config, "bean"),
        "Beans",
        &mut cache,
    )
    .await;
    assert_eq!(over_api, over_fs);
    let requests = obsidian.requests();
    assert_eq!(requests.len(), 1, "{requests:?}");
    assert_eq!(requests[0].path, "/vault/Beans/");

    // The cache keeps listing order.
    assert_eq!(
        cache.get("Beans").unwrap(),
        names(&["Amber Hill", "Blue Door", "Cedar Row"])
    );
}

#[tokio::test]
async fn the_cache_tier_is_sorted_too() {
    let _home = StateHome::new().await;
    seed_recent();
    let root = vault();
    let config = config();
    let mut cache = Cache::load_from(root.path().join("cache.json"));
    cache.set("Beans", names(&["Amber Hill", "Blue Door", "Cedar Row"]));

    let obsidian = Obsidian::over(root.path(), |_| Some(Reply::Status(500)));
    let found = fetch_field_options(
        &obsidian.transport(root.path()),
        &config,
        "brew",
        field(&config, "bean"),
        "Beans",
        &mut cache,
    )
    .await;
    assert_eq!(found.tier, OptionsTier::Cache);
    assert_eq!(
        found.options,
        names(&["Blue Door", "Cedar Row", "Amber Hill"])
    );
}

#[tokio::test]
async fn a_field_not_in_recent_order_ignores_the_file() {
    let _home = StateHome::new().await;
    // The kettle field shares the folder and has entries of its own.
    let mut recent = BTreeMap::new();
    recent.insert(
        "brew.kettle".to_string(),
        entries(&[("Cedar Row", "2026-12-10T08:00:00Z")]),
    );
    let path = pour::paths::recent_options_path();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, serde_json::to_string(&recent).unwrap()).unwrap();

    let root = vault();
    let config = config();
    let mut cache = Cache::load_from(root.path().join("cache.json"));
    let found = fetch_field_options(
        &fs(root.path()),
        &config,
        "brew",
        field(&config, "kettle"),
        "Beans",
        &mut cache,
    )
    .await;
    assert_eq!(
        found.options,
        names(&["Amber Hill", "Blue Door", "Cedar Row"])
    );
}
