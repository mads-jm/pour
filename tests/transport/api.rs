use pour::transport::api::ApiClient;

#[test]
fn new_sets_https_base_url() {
    let client = ApiClient::new(27124, "test-key".to_string()).unwrap();
    assert!(
        client.base_url().starts_with("https://"),
        "base_url should use HTTPS scheme, got: {}",
        client.base_url()
    );
}

#[test]
fn new_embeds_port_in_base_url() {
    let client = ApiClient::new(12345, "key".to_string()).unwrap();
    assert_eq!(client.base_url(), "https://127.0.0.1:12345");
}

#[test]
fn new_uses_default_obsidian_port() {
    let client = ApiClient::new(27124, "key".to_string()).unwrap();
    assert_eq!(client.base_url(), "https://127.0.0.1:27124");
}

#[test]
fn new_with_different_ports() {
    for port in [80, 443, 8080, 27124, 65535] {
        let client = ApiClient::new(port, "k".to_string()).unwrap();
        let expected = format!("https://127.0.0.1:{port}");
        assert_eq!(client.base_url(), expected);
    }
}

#[tokio::test]
async fn check_connection_returns_false_when_no_server() {
    // Connect to a port where nothing is listening.
    let client = ApiClient::new(19999, "fake-key".to_string()).unwrap();
    let connected = client.check_connection().await;
    assert!(!connected, "should return false when server is unreachable");
}

#[tokio::test]
async fn patch_frontmatter_refuses_a_key_that_could_inject_a_header() {
    use pour::output::frontmatter::FrontmatterValue;
    use pour::transport::TransportPatchError;

    let client = pour::transport::api::ApiClient::new(19878, "k".to_string()).unwrap();

    // The key becomes the `Target` header value. CR/LF must never reach the
    // wire; a non-ASCII key cannot be carried at all. Both degrade to the
    // filesystem rather than failing the capture.
    for key in ["water\r\nX-Evil: 1", "水"] {
        let err = client
            .patch_frontmatter("note.md", key, &FrontmatterValue::Number(1.0))
            .await
            .expect_err("must not be sent");
        assert!(
            matches!(err, TransportPatchError::Unsupported(_)),
            "key {key:?} gave {err:?}"
        );
    }
}

/// Autocreate checks a value against this listing before it creates a note,
/// and over the API `create_file` is a PUT that replaces an existing note. If
/// the listing dropped `.draft.md`, a submit of `.draft` would overwrite it.
/// The priors walk skips dot names on its own (`tests/priors_transport.rs`).
#[test]
fn the_listing_keeps_dot_names_so_autocreate_sees_them() {
    use pour::transport::VaultEntry;
    use pour::transport::api::entries_from_listing;

    // A `GET /vault/{dir}/` listing with hidden folders and a hidden note.
    let raw = [
        ".obsidian/",
        "Journal/",
        "Journal/.trash/",
        ".draft.md",
        "Journal/.draft.md",
        "note.md",
        "image.png",
    ];
    let entries = entries_from_listing(raw.iter().map(|s| s.to_string()));

    let names: Vec<(&str, bool)> = entries
        .iter()
        .map(|VaultEntry { name, is_dir }| (name.as_str(), *is_dir))
        .collect();
    assert_eq!(
        names,
        vec![
            (".obsidian", true),
            (".trash", true),
            ("Journal", true),
            (".draft", false),
            (".draft", false),
            ("note", false),
        ]
    );
}

// ── Listing the vault root (#88) ────────────────────────────────────────────

/// A vault with one note at the root and one in `Beans/`.
fn rooted_vault() -> tempfile::TempDir {
    let vault = tempfile::tempdir().unwrap();
    std::fs::write(vault.path().join("a.md"), "a").unwrap();
    std::fs::create_dir(vault.path().join("Beans")).unwrap();
    std::fs::write(vault.path().join("Beans/b.md"), "b").unwrap();
    vault
}

/// The stand-in refuses what the plugin refuses: a path after `/vault/` that
/// starts with `/`. Without this, a regression to `/vault//` would pass.
#[tokio::test]
async fn the_stand_in_refuses_a_vault_path_that_starts_with_a_slash() {
    let vault = rooted_vault();
    let obsidian = crate::obsidian::Obsidian::over(vault.path(), |_| None);
    let client = reqwest::Client::builder()
        .danger_accept_invalid_certs(true)
        .build()
        .unwrap();

    for (path, status) in [
        ("/vault//", 400),
        ("/vault//Beans/", 400),
        ("/vault/%2FBeans/", 400),
        ("/vault/", 200),
        ("/vault/Beans/", 200),
        // The plugin collapses an interior `//`, so this is not refused.
        ("/vault/Beans//", 200),
    ] {
        let url = format!("https://127.0.0.1:{}{path}", obsidian.port);
        let resp = client.get(&url).send().await.unwrap();
        assert_eq!(resp.status().as_u16(), status, "GET {path}");
    }
}

#[tokio::test]
async fn listing_the_vault_root_sends_one_slash() {
    let vault = rooted_vault();
    let obsidian = crate::obsidian::Obsidian::over(vault.path(), |_| None);
    let transport = obsidian.transport(vault.path());

    let root = transport.list_directory("").await.unwrap();
    assert_eq!(root, ["Beans/", "a.md"]);
    let entries = transport.list_directory_entries("").await.unwrap();
    let names: Vec<_> = entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["Beans", "a"]);
    let beans = transport.list_directory("Beans").await.unwrap();
    assert_eq!(beans, ["b.md"]);

    let paths: Vec<_> = obsidian.requests().into_iter().map(|r| r.path).collect();
    assert_eq!(paths, ["/vault/", "/vault/", "/vault/Beans/"]);
}
