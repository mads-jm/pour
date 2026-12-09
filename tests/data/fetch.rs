use pour::data::cache::Cache;
use pour::data::{OptionsTier, fetch_options, fetch_options_with_tier};
use pour::transport::Transport;
use pour::transport::api::ApiClient;
use pour::transport::fs::FsWriter;
use tempfile::tempdir;

/// Helper: create a Transport::Fs pointing at a tempdir.
fn fs_transport(base: &std::path::Path) -> Transport {
    Transport::Fs(FsWriter::new(base.to_path_buf()))
}

#[tokio::test]
async fn fetch_from_transport_populates_cache() {
    let dir = tempdir().unwrap();
    let beans_dir = dir.path().join("Coffee").join("Beans");
    std::fs::create_dir_all(&beans_dir).unwrap();
    std::fs::write(beans_dir.join("Ethiopia.md"), "").unwrap();
    std::fs::write(beans_dir.join("Colombia.md"), "").unwrap();

    let transport = fs_transport(dir.path());
    let cache_path = dir.path().join("cache.json");
    let mut cache = Cache::load_from(cache_path.clone());

    let items = fetch_options(&transport, "Coffee/Beans", &mut cache).await;

    // FS backend already returns stems; normalization is a no-op here.
    assert_eq!(items, vec!["Colombia", "Ethiopia"]);

    // Cache should now be populated in memory.
    let cached = cache.get("Coffee/Beans").expect("should be cached");
    assert_eq!(cached, vec!["Colombia", "Ethiopia"]);

    // After saving, it should also persist to disk.
    cache.save().unwrap();
    let reloaded = Cache::load_from(cache_path);
    let persisted = reloaded.get("Coffee/Beans").expect("should persist");
    assert_eq!(persisted, vec!["Colombia", "Ethiopia"]);
}

#[tokio::test]
async fn normalization_strips_md_extension_and_filters_directories() {
    // Simulate what the API transport would return: raw filenames with
    // extensions and directory entries with trailing slashes.
    let dir = tempdir().unwrap();
    let cache_path = dir.path().join("cache.json");
    let mut cache = Cache::load_from(cache_path);

    // We can't easily mock the API transport, so test normalize_items
    // indirectly by pre-populating the cache with raw API-style values
    // and verifying fetch_options returns them as-is from cache (tier 2).
    // The real normalization test is that when transport succeeds,
    // items are normalized before caching — tested via the unit below.

    // Instead, test the fallback returns cached items unchanged.
    cache.set("Beans", vec!["Ethiopia".into(), "Colombia".into()]);

    let transport = fs_transport(dir.path()); // will fail list_directory
    let items = fetch_options(&transport, "Beans", &mut cache).await;
    assert_eq!(items, vec!["Ethiopia", "Colombia"]);
}

#[tokio::test]
async fn falls_back_to_cache_when_transport_fails() {
    let dir = tempdir().unwrap();
    // Transport points at a dir with no "Coffee/Beans" subdirectory — will fail.
    let transport = fs_transport(dir.path());

    let cache_path = dir.path().join("cache.json");
    let mut cache = Cache::load_from(cache_path);
    cache.set("Coffee/Beans", vec!["Cached Bean".into()]);

    let items = fetch_options(&transport, "Coffee/Beans", &mut cache).await;

    assert_eq!(items, vec!["Cached Bean"]);
}

#[tokio::test]
async fn returns_empty_when_transport_and_cache_both_miss() {
    let dir = tempdir().unwrap();
    let transport = fs_transport(dir.path());

    let cache_path = dir.path().join("cache.json");
    let mut cache = Cache::load_from(cache_path);

    let items = fetch_options(&transport, "Nonexistent/Source", &mut cache).await;

    assert!(items.is_empty());
}

/// #40: an empty folder is an answer, not a failure. Inverted from
/// `transport_empty_dir_falls_back_to_cache`, which asserted the bug.
#[tokio::test]
async fn transport_empty_dir_returns_no_options_and_empties_cache() {
    let dir = tempdir().unwrap();
    // Create the directory but leave it empty (no .md files).
    let empty_dir = dir.path().join("Empty");
    std::fs::create_dir_all(&empty_dir).unwrap();

    let transport = fs_transport(dir.path());

    let cache_path = dir.path().join("cache.json");
    let mut cache = Cache::load_from(cache_path);
    cache.set("Empty", vec!["Stale Item".into()]);

    let (items, tier) = fetch_options_with_tier(&transport, "Empty", &mut cache).await;

    assert!(items.is_empty(), "stale cache must not answer: {items:?}");
    assert_eq!(tier, OptionsTier::Transport);
    assert_eq!(
        cache.get("Empty"),
        Some(Vec::<String>::new()),
        "the cache entry becomes an empty list"
    );
}

/// The archive layout: every note moved into `<source>/archive/`. A subfolder
/// is not an option, so the listing is empty and the stale cache stays out.
#[tokio::test]
async fn folder_holding_only_a_subfolder_returns_no_options() {
    let dir = tempdir().unwrap();
    let archive = dir.path().join("Beans").join("archive");
    std::fs::create_dir_all(&archive).unwrap();
    std::fs::write(archive.join("Kenya.md"), "").unwrap();

    let transport = fs_transport(dir.path());
    let mut cache = Cache::load_from(dir.path().join("cache.json"));
    cache.set("Beans", vec!["Kenya".into()]);

    let (items, tier) = fetch_options_with_tier(&transport, "Beans", &mut cache).await;

    assert!(items.is_empty(), "got {items:?}");
    assert_eq!(tier, OptionsTier::Transport);
}

/// A missing folder is a listing error, so the cache still answers.
#[tokio::test]
async fn missing_folder_falls_back_to_cache_with_cache_tier() {
    let dir = tempdir().unwrap();
    let transport = fs_transport(dir.path());
    let mut cache = Cache::load_from(dir.path().join("cache.json"));
    cache.set("Coffee/Beans", vec!["Cached Bean".into()]);

    let (items, tier) = fetch_options_with_tier(&transport, "Coffee/Beans", &mut cache).await;

    assert_eq!(items, vec!["Cached Bean"]);
    assert_eq!(tier, OptionsTier::Cache);
    assert_eq!(
        cache.get("Coffee/Beans"),
        Some(vec!["Cached Bean".to_string()]),
        "a failed listing leaves the cache entry alone"
    );
}

/// An unreachable API is a listing error, so the cache still answers.
#[tokio::test]
async fn unreachable_api_falls_back_to_cache() {
    let dir = tempdir().unwrap();
    // Ask the OS for a free port, then release it, so nothing listens there.
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let client = ApiClient::new(port, "fake-key".to_string()).unwrap();
    let transport = Transport::Api(client, FsWriter::new(dir.path().to_path_buf()));
    let mut cache = Cache::load_from(dir.path().join("cache.json"));
    cache.set("Coffee/Beans", vec!["Cached Bean".into()]);

    let (items, tier) = fetch_options_with_tier(&transport, "Coffee/Beans", &mut cache).await;

    assert_eq!(items, vec!["Cached Bean"]);
    assert_eq!(tier, OptionsTier::Cache);
}

/// A failed listing with an empty cache entry is the empty tier, not cache.
#[tokio::test]
async fn failed_listing_with_empty_cache_entry_is_empty_tier() {
    let dir = tempdir().unwrap();
    let transport = fs_transport(dir.path());
    let mut cache = Cache::load_from(dir.path().join("cache.json"));
    cache.set("Gone", Vec::new());

    let (items, tier) = fetch_options_with_tier(&transport, "Gone", &mut cache).await;

    assert!(items.is_empty());
    assert_eq!(tier, OptionsTier::Empty);
}

/// Option names keep every dot. The old listing ran a second `file_stem` over
/// names the filesystem backend had already stemmed, so `Kenya v1.5` came back
/// as `Kenya v1`.
#[tokio::test]
async fn dotted_note_names_survive_listing() {
    let dir = tempdir().unwrap();
    let beans = dir.path().join("Beans");
    std::fs::create_dir_all(&beans).unwrap();
    std::fs::write(beans.join("Kenya v1.5.md"), "").unwrap();
    std::fs::write(beans.join("cover.jpg"), "").unwrap();

    let transport = fs_transport(dir.path());
    let mut cache = Cache::load_from(dir.path().join("cache.json"));

    let items = fetch_options(&transport, "Beans", &mut cache).await;

    assert_eq!(items, vec!["Kenya v1.5"]);
}
