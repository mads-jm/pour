//! `data::find_archived`: whether a value names a note in its field's archive
//! folder, over the filesystem and over the stand-in Obsidian.
//!
//! None of these tests binds a `StateHome`, so if the helper touched the
//! `state.json` cache, `paths::pour_home()` would panic (the `test-guard`
//! feature).

use std::path::Path;

use pour::config::{Config, FieldConfig};
use pour::data::find_archived;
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
name = "brewer"
field_type = "dynamic_select"
prompt = "Brewer"
source = "Brewers"
allow_create = true
create_template = "brewer"

[[modules.brew.fields]]
name = "grinder"
field_type = "dynamic_select"
prompt = "Grinder"
source = "Grinders"
allow_create = true
create_template = "grinder"

[[modules.brew.fields]]
name = "kettle"
field_type = "dynamic_select"
prompt = "Kettle"
source = "Kettles"
allow_create = true

[templates.bean]
path = "Beans/{{name}}.md"

[[templates.bean.fields]]
name = "price"
field_type = "number"
prompt = "Price"

[templates.bean.archive]
folder = "archive"
restock = ["price"]

[templates.brewer]
path = "Brewers/{{category}}/{{name}}.md"

[[templates.brewer.fields]]
name = "category"
field_type = "text"
prompt = "Category"

[templates.brewer.archive]
folder = "archive"
restock = []

[templates.grinder]
path = "Grinders/{{name}}.md"

[[templates.grinder.fields]]
name = "brand"
field_type = "text"
prompt = "Brand"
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

/// A vault holding `files`, each with a stub note.
fn vault(files: &[&str]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for file in files {
        let path = dir.path().join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "---\ndate: 2026-03-02\n---\n").unwrap();
    }
    dir
}

fn fs(root: &Path) -> Transport {
    Transport::Fs(FsWriter::new(root.to_path_buf()))
}

/// The same lookup over the filesystem and over the stand-in, which must
/// agree. Returns the answer and the request paths the stand-in saw.
async fn on_both(files: &[&str], field_name: &str, value: &str) -> (Option<String>, Vec<String>) {
    let config = config();
    let field = field(&config, field_name);
    let root = vault(files);
    let over_fs = find_archived(&fs(root.path()), &config, field, value)
        .await
        .unwrap();
    let obsidian = Obsidian::over(root.path(), |_| None);
    let over_api = find_archived(&obsidian.transport(root.path()), &config, field, value)
        .await
        .unwrap();
    assert_eq!(over_fs, over_api, "the backends disagree");
    let paths = obsidian.requests().into_iter().map(|r| r.path).collect();
    (over_fs, paths)
}

const SHELF: &str = "Beans/Night Owl - Porchlight.md";
const ARCHIVED: &str = "Beans/archive/Harbour - El Faro.md";
const SANITIZED: &str = "Beans/archive/Dusk- Washed.md";

#[tokio::test]
async fn a_match_that_differs_only_in_case_and_spaces_names_the_note_as_listed() {
    let (found, paths) = on_both(&[SHELF, ARCHIVED], "bean", "  harbour - EL FARO ").await;
    assert_eq!(found.as_deref(), Some("Harbour - El Faro"));
    assert_eq!(
        paths,
        ["/vault/Beans/archive/"],
        "one listing, nothing else"
    );
}

#[tokio::test]
async fn a_match_after_sanitizing_names_the_note_as_listed() {
    // `:` can't be in a file name, so the note was created as `Dusk- Washed`.
    let (found, _) = on_both(&[SHELF, SANITIZED], "bean", "Dusk: Washed").await;
    assert_eq!(found.as_deref(), Some("Dusk- Washed"));
}

#[tokio::test]
async fn a_name_that_is_not_archived_is_no_match() {
    let (found, _) = on_both(&[SHELF, ARCHIVED], "bean", "Harbour - El Faro 2").await;
    assert_eq!(found, None);
    // A note on the shelf isn't in the archive folder either.
    let (found, _) = on_both(&[SHELF, ARCHIVED], "bean", "Night Owl - Porchlight").await;
    assert_eq!(found, None);
}

#[tokio::test]
async fn a_missing_archive_folder_is_no_match() {
    // No `Beans/archive/` on disk, and a 404 from the stand-in.
    let (found, paths) = on_both(&[SHELF], "bean", "Harbour - El Faro").await;
    assert_eq!(found, None);
    assert_eq!(paths, ["/vault/Beans/archive/"]);
}

#[tokio::test]
async fn an_archive_folder_with_no_files_is_no_match() {
    // On disk an empty listing; over the API the 404 the Local REST API gives
    // a folder with no files under it.
    let root = vault(&[SHELF]);
    std::fs::create_dir_all(root.path().join("Beans/archive/empty")).unwrap();
    let config = config();
    let field = field(&config, "bean");
    let found = find_archived(&fs(root.path()), &config, field, "Harbour - El Faro").await;
    assert_eq!(found.unwrap(), None);
    let obsidian = Obsidian::over(root.path(), |_| None);
    let transport = obsidian.transport(root.path());
    let found = find_archived(&transport, &config, field, "Harbour - El Faro").await;
    assert_eq!(found.unwrap(), None);
}

#[tokio::test]
async fn a_500_on_the_archive_listing_is_an_error() {
    let root = vault(&[SHELF, ARCHIVED]);
    let obsidian = Obsidian::over(root.path(), |r| {
        (r.path == "/vault/Beans/archive/").then_some(Reply::Status(500))
    });
    let config = config();
    let found = find_archived(
        &obsidian.transport(root.path()),
        &config,
        field(&config, "bean"),
        "Harbour - El Faro",
    )
    .await;
    let error = found.expect_err("a 500 can't rule out a duplicate");
    assert!(format!("{error:#}").contains("500"), "{error:#}");
}

#[cfg(unix)]
#[tokio::test]
async fn an_unreadable_archive_folder_is_an_error() {
    use std::os::unix::fs::PermissionsExt;

    let root = vault(&[SHELF, ARCHIVED]);
    let archive = root.path().join("Beans/archive");
    std::fs::set_permissions(&archive, std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::read_dir(&archive).is_ok() {
        // Running as root, which reads it anyway.
        std::fs::set_permissions(&archive, std::fs::Permissions::from_mode(0o755)).unwrap();
        eprintln!("skipped: an 0000 folder is still readable here");
        return;
    }
    let config = config();
    let found = find_archived(
        &fs(root.path()),
        &config,
        field(&config, "bean"),
        "Harbour - El Faro",
    )
    .await;
    std::fs::set_permissions(&archive, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(found.is_err(), "got {found:?}");
}

#[tokio::test]
async fn a_field_without_an_archive_table_sends_no_request() {
    // `grinder`'s template has no archive table, and `kettle` has no
    // `create_template`. Both have a note in an `archive/` child.
    let files = [
        "Grinders/archive/Burr One.md",
        "Kettles/archive/Burr One.md",
    ];
    for name in ["grinder", "kettle"] {
        let (found, paths) = on_both(&files, name, "Burr One").await;
        assert_eq!(found, None, "{name}");
        assert!(paths.is_empty(), "{name} sent {paths:?}");
    }
}

#[tokio::test]
async fn a_name_archived_in_a_routed_subfolder_counts_as_novel() {
    // Known limit: `brewer` routes notes into `Brewers/<category>/`, each with
    // its own archive. Only `Brewers/archive/` is read.
    let (found, paths) = on_both(
        &["Brewers/Pour Over/archive/Copper Cone.md"],
        "brewer",
        "Copper Cone",
    )
    .await;
    assert_eq!(found, None);
    assert_eq!(paths, ["/vault/Brewers/archive/"]);

    let (found, _) = on_both(&["Brewers/archive/Copper Cone.md"], "brewer", "Copper Cone").await;
    assert_eq!(found.as_deref(), Some("Copper Cone"));
}

// ── Names that exist today, under the #71 sanitizer ──────────────────────────

/// `find_archived` for `bean` over the stand-in, whose `Beans/archive/`
/// listing is `files`. The listing is invented, so no name here touches disk.
async fn over_listing(files: &[&str], value: &str) -> Option<String> {
    let root = tempfile::tempdir().unwrap();
    let body = serde_json::json!({ "files": files })
        .to_string()
        .into_bytes();
    let obsidian = Obsidian::over(root.path(), move |r| {
        (r.path == "/vault/Beans/archive/").then(|| Reply::Ok(body.clone()))
    });
    let config = config();
    find_archived(
        &obsidian.transport(root.path()),
        &config,
        field(&config, "bean"),
        value,
    )
    .await
    .unwrap()
}

#[tokio::test]
async fn an_archived_name_with_a_trailing_dot_still_matches_as_typed() {
    // `Foo..md`, which the old sanitizer created for `Foo.`.
    let found = over_listing(&["Foo..md", "Harbour - El Faro.md"], "Foo.").await;
    assert_eq!(found.as_deref(), Some("Foo."));
}

#[tokio::test]
async fn a_trailing_dot_matches_the_archived_plain_name() {
    let found = over_listing(&["Foo.md"], "foo.").await;
    assert_eq!(found.as_deref(), Some("Foo"));
}

#[tokio::test]
async fn an_archived_name_found_only_through_the_old_stem_no_longer_matches() {
    // The old sanitizer turned `Foo:.` into `Foo-.`. The new one gives `Foo`,
    // and matching never tries the old stem.
    assert_eq!(over_listing(&["Foo-..md"], "Foo:.").await, None);
}
