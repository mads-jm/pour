//! `move_note`: a rename on disk, on both backends, that never loses a note.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use pour::config::Config;
use pour::transport::fs::FsWriter;
use pour::transport::{MoveError, Transport, TransportMode};

use crate::obsidian::{CLOSED_PORT, Obsidian, Reply, transport_on};

const SHELF: &str = "Beans/El Faro.md";
const ARCHIVED: &str = "Beans/archive/El Faro.md";
const NOTE: &[u8] = b"---\r\nname: El Faro\r\n---\r\nno final newline, and one bad byte: \xFF";

/// A vault with `NOTE` on the shelf and no archive folder.
fn vault() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("Beans")).unwrap();
    std::fs::write(dir.path().join(SHELF), NOTE).unwrap();
    dir
}

fn fs_transport(root: &Path) -> Transport {
    Transport::Fs(FsWriter::new(root.to_path_buf()))
}

/// Everything under `root`: each file's bytes, each link's target, each folder.
fn snapshot(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut found = BTreeMap::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        // A folder a test has locked is listed but not entered.
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries {
            let path = entry.unwrap().path();
            let kind = std::fs::symlink_metadata(&path).unwrap().file_type();
            let content = if kind.is_symlink() {
                let target = std::fs::read_link(&path).unwrap();
                format!("-> {}", target.display()).into_bytes()
            } else if kind.is_dir() {
                pending.push(path.clone());
                b"folder".to_vec()
            } else {
                std::fs::read(&path).unwrap()
            };
            found.insert(path, content);
        }
    }
    found
}

/// Move over the filesystem, expecting a refusal that changes nothing.
async fn refused(root: &Path, from: &str, to: &str) -> MoveError {
    let before = snapshot(root);
    let err = fs_transport(root)
        .move_note(from, to)
        .await
        .expect_err("the move must be refused");
    assert_eq!(snapshot(root), before, "a refusal must change nothing");
    err
}

// ─── Filesystem ──────────────────────────────────────────────────────────────

#[tokio::test]
async fn moves_a_note_to_the_archive_and_back() {
    let dir = vault();
    let transport = fs_transport(dir.path());

    transport.move_note(SHELF, ARCHIVED).await.unwrap();
    assert!(!dir.path().join(SHELF).exists());
    assert_eq!(std::fs::read(dir.path().join(ARCHIVED)).unwrap(), NOTE);

    transport.move_note(ARCHIVED, SHELF).await.unwrap();
    assert!(!dir.path().join(ARCHIVED).exists());
    assert_eq!(std::fs::read(dir.path().join(SHELF)).unwrap(), NOTE);
}

#[tokio::test]
async fn refuses_a_missing_source() {
    let dir = vault();
    let err = refused(dir.path(), "Beans/Nope.md", "Beans/archive/Nope.md").await;
    assert!(matches!(err, MoveError::SourceMissing(_)), "got {err:?}");
}

#[tokio::test]
async fn refuses_to_move_a_folder() {
    let dir = vault();
    let err = refused(dir.path(), "Beans", "Archive/Beans").await;
    assert!(matches!(err, MoveError::Other(_)), "got {err:?}");
}

#[tokio::test]
async fn refuses_when_the_destination_exists() {
    for make_destination in [
        |path: &Path| std::fs::write(path, "the note already there").unwrap(),
        |path: &Path| std::fs::create_dir(path).unwrap(),
    ] {
        let dir = vault();
        std::fs::create_dir(dir.path().join("Beans/archive")).unwrap();
        make_destination(&dir.path().join(ARCHIVED));

        let err = refused(dir.path(), SHELF, ARCHIVED).await;
        assert!(
            matches!(err, MoveError::DestinationExists(_)),
            "got {err:?}"
        );
    }
}

#[tokio::test]
async fn refuses_to_move_a_note_onto_itself() {
    let dir = vault();
    let err = refused(dir.path(), SHELF, SHELF).await;
    assert!(
        matches!(err, MoveError::DestinationExists(_)),
        "got {err:?}"
    );
}

#[tokio::test]
async fn refuses_a_path_outside_the_vault() {
    // The vault is a subfolder here, so `..` would land somewhere the snapshot
    // can see.
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("vault");
    std::fs::create_dir_all(root.join("Beans")).unwrap();
    std::fs::write(root.join(SHELF), NOTE).unwrap();
    std::fs::write(dir.path().join("outside.md"), NOTE).unwrap();
    let transport = fs_transport(&root);
    let before = snapshot(dir.path());

    for outside in [
        "../outside.md",
        "Beans/../../x.md",
        "/x.md",
        "C:/x.md",
        "~/x.md",
    ] {
        for (from, to) in [(outside, ARCHIVED), (SHELF, outside)] {
            let err = transport.move_note(from, to).await.unwrap_err();
            assert!(matches!(err, MoveError::Other(_)), "{from} {to}: {err:?}");
            assert_eq!(snapshot(dir.path()), before, "{from} {to}");
        }
    }
}

#[cfg(unix)]
mod unix {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};

    fn chmod(path: &Path, mode: u32) {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
    }

    #[tokio::test]
    async fn refuses_a_symlinked_source() {
        let dir = vault();
        symlink("El Faro.md", dir.path().join("Beans/Link.md")).unwrap();
        let err = refused(dir.path(), "Beans/Link.md", "Beans/archive/Link.md").await;
        assert!(matches!(err, MoveError::Other(_)), "got {err:?}");
    }

    #[tokio::test]
    async fn refuses_a_dangling_symlink_at_the_destination() {
        let dir = vault();
        std::fs::create_dir(dir.path().join("Beans/archive")).unwrap();
        symlink("gone.md", dir.path().join(ARCHIVED)).unwrap();
        let err = refused(dir.path(), SHELF, ARCHIVED).await;
        assert!(
            matches!(err, MoveError::DestinationExists(_)),
            "got {err:?}"
        );
    }

    #[tokio::test]
    async fn refuses_when_it_cannot_tell_whether_the_destination_exists() {
        let dir = vault();
        let archive = dir.path().join("Beans/archive");
        std::fs::create_dir(&archive).unwrap();
        std::fs::write(dir.path().join(ARCHIVED), "already there").unwrap();
        chmod(&archive, 0o000);
        if std::fs::read_dir(&archive).is_ok() {
            return; // Root, or a volume without permission bits, such as NTFS.
        }

        let err = refused(dir.path(), SHELF, ARCHIVED).await;

        chmod(&archive, 0o755);
        assert!(
            matches!(&err, MoveError::Other(msg) if msg.contains("can't tell")),
            "got {err:?}"
        );
        assert_eq!(
            std::fs::read(dir.path().join(ARCHIVED)).unwrap(),
            b"already there"
        );
    }

    #[tokio::test]
    async fn a_failed_rename_leaves_the_note_where_it_was() {
        let dir = vault();
        // Nothing can leave a read-only folder, but its notes can be copied.
        chmod(&dir.path().join("Beans"), 0o555);
        if std::fs::write(dir.path().join("Beans/probe.md"), "").is_ok() {
            return; // Root, or a volume without permission bits, such as NTFS.
        }
        std::fs::create_dir(dir.path().join("archive")).unwrap();

        let err = refused(dir.path(), SHELF, "archive/El Faro.md").await;

        chmod(&dir.path().join("Beans"), 0o755);
        assert!(matches!(err, MoveError::Other(_)), "got {err:?}");
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn refuses_to_copy_a_note_across_volumes() {
        use std::os::unix::fs::MetadataExt;

        let dir = vault();
        let Ok(elsewhere) = tempfile::tempdir_in("/dev/shm") else {
            return;
        };
        let device = |path: &Path| std::fs::metadata(path).unwrap().dev();
        if device(elsewhere.path()) == device(dir.path()) {
            return;
        }
        symlink(elsewhere.path(), dir.path().join("Beans/archive")).unwrap();

        let err = refused(dir.path(), SHELF, ARCHIVED).await;

        assert!(matches!(err, MoveError::Other(_)), "got {err:?}");
        assert_eq!(snapshot(elsewhere.path()), BTreeMap::new());
    }

    #[tokio::test]
    async fn a_symlink_above_the_vault_is_followed() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("mnt/vault/Beans")).unwrap();
        symlink("mnt", dir.path().join("drives")).unwrap();
        let root = dir.path().join("drives/vault");
        std::fs::write(root.join(SHELF), NOTE).unwrap();

        // Over the API, so that the same-vault check goes through it too.
        let obsidian = Obsidian::serving(NOTE);
        obsidian
            .transport(&root)
            .move_note(SHELF, ARCHIVED)
            .await
            .unwrap();

        let moved = dir.path().join("mnt/vault").join(ARCHIVED);
        assert_eq!(std::fs::read(moved).unwrap(), NOTE);
    }
}

// ─── API ─────────────────────────────────────────────────────────────────────

/// A config for a vault served by `obsidian`. `vault_extra` goes after `[vault]`.
fn config(base_path: &Path, port: u16, vault_extra: &str) -> Config {
    let toml = format!(
        r####"
[vault]
base_path = '{}'
api_port = {port}
api_key = "test-key"
{vault_extra}

[modules.test]
mode = "create"
path = "test.md"

[[modules.test.fields]]
name = "title"
field_type = "text"
prompt = "Title"
"####,
        base_path.display()
    );
    Config::from_toml(&toml).expect("test config should parse")
}

async fn connect(config: &Config) -> Transport {
    let transport = Transport::connect(config).await;
    assert_eq!(transport.mode(), TransportMode::Api, "needs the stand-in");
    transport
}

#[tokio::test]
async fn over_the_api_the_note_is_renamed_under_base_path() {
    let dir = vault();
    let obsidian = Obsidian::serving(NOTE);
    let transport = connect(&config(dir.path(), obsidian.port, "")).await;

    transport.move_note(SHELF, ARCHIVED).await.unwrap();

    assert!(!dir.path().join(SHELF).exists());
    assert_eq!(std::fs::read(dir.path().join(ARCHIVED)).unwrap(), NOTE);
    // One read of the note, and no writes.
    let requests = obsidian.requests();
    assert_eq!(requests.len(), 1, "got {requests:?}");
    assert_eq!(requests[0].method, "GET");
    assert_eq!(requests[0].path, "/vault/Beans/El%20Faro.md");
}

#[tokio::test]
async fn over_the_api_a_platform_override_wins() {
    let (default, overridden) = (vault(), vault());
    let obsidian = Obsidian::serving(NOTE);
    let platform = format!(
        "[vault.platform]\n{} = '{}'",
        std::env::consts::OS,
        overridden.path().display()
    );
    let transport = connect(&config(default.path(), obsidian.port, &platform)).await;
    let before = snapshot(default.path());

    transport.move_note(SHELF, ARCHIVED).await.unwrap();

    assert!(overridden.path().join(ARCHIVED).exists());
    assert_eq!(snapshot(default.path()), before);
}

#[tokio::test]
async fn reconnecting_moves_notes_under_the_new_base_path() {
    // What a dashboard refresh does, once the config has changed.
    let (old, new) = (vault(), vault());
    let obsidian = Obsidian::serving(NOTE);
    let mut config = config(old.path(), obsidian.port, "");
    connect(&config).await;

    config.vault.base_path = new.path().display().to_string();
    let before = snapshot(old.path());
    let transport = connect(&config).await;
    transport.move_note(SHELF, ARCHIVED).await.unwrap();

    assert!(new.path().join(ARCHIVED).exists());
    assert_eq!(snapshot(old.path()), before);
}

/// Run the check alone and then the move, expecting both to say the vaults
/// can't be confirmed to match, and neither to change or send anything.
async fn check_fails(transport: &Transport, dir: &Path) {
    let before = snapshot(dir);
    for result in [
        transport.check_same_vault(SHELF).await,
        transport.move_note(SHELF, ARCHIVED).await,
    ] {
        let err = result.expect_err("the check must fail");
        assert!(
            matches!(err, MoveError::SameVaultCheckFailed(_)),
            "got {err:?}"
        );
        assert_eq!(snapshot(dir), before);
    }
}

#[tokio::test]
async fn the_check_fails_when_the_notes_differ() {
    let dir = vault();
    let obsidian = Obsidian::serving("a different note");
    check_fails(&obsidian.transport(dir.path()), dir.path()).await;
    assert_eq!(obsidian.methods(), ["GET", "GET"]);
}

#[tokio::test]
async fn the_check_compares_bytes_and_not_text() {
    let dir = vault();
    // Decoded leniently, these are the same note as the one on disk.
    let decoded = String::from_utf8_lossy(NOTE).into_owned();
    let obsidian = Obsidian::serving(decoded);
    check_fails(&obsidian.transport(dir.path()), dir.path()).await;
}

#[tokio::test]
async fn the_check_fails_on_any_error_status() {
    for status in [404, 401, 500] {
        let dir = vault();
        let obsidian = Obsidian::start(move |_| Reply::Status(status));
        check_fails(&obsidian.transport(dir.path()), dir.path()).await;
        assert_eq!(obsidian.methods(), ["GET", "GET"], "status {status}");
    }
}

#[tokio::test]
async fn the_check_fails_when_obsidian_is_unreachable() {
    let dir = vault();
    check_fails(&transport_on(CLOSED_PORT, dir.path()), dir.path()).await;

    let hangs_up = Obsidian::start(|_| Reply::Drop);
    check_fails(&hangs_up.transport(dir.path()), dir.path()).await;
}

#[tokio::test]
async fn the_check_can_pass_without_moving_anything() {
    let dir = vault();
    let before = snapshot(dir.path());
    let obsidian = Obsidian::serving(NOTE);

    let api = obsidian.transport(dir.path());
    api.check_same_vault(SHELF).await.unwrap();
    fs_transport(dir.path())
        .check_same_vault(SHELF)
        .await
        .unwrap();

    assert_eq!(snapshot(dir.path()), before);
    assert_eq!(obsidian.methods(), ["GET"]);
}

#[tokio::test]
async fn over_the_api_the_other_refusals_still_hold() {
    let dir = vault();
    std::fs::create_dir(dir.path().join("Beans/archive")).unwrap();
    std::fs::write(dir.path().join(ARCHIVED), "already there").unwrap();
    let before = snapshot(dir.path());
    let obsidian = Obsidian::serving(NOTE);
    let transport = obsidian.transport(dir.path());

    let missing = transport.move_note("Beans/Nope.md", ARCHIVED).await;
    assert!(matches!(missing, Err(MoveError::SourceMissing(_))));
    let escapes = transport.move_note(SHELF, "../x.md").await;
    assert!(matches!(escapes, Err(MoveError::Other(_))));
    let taken = transport.move_note(SHELF, ARCHIVED).await;
    assert!(matches!(taken, Err(MoveError::DestinationExists(_))));

    assert_eq!(snapshot(dir.path()), before);
}

#[tokio::test]
async fn a_module_with_its_own_root_skips_the_check() {
    let (vault_dir, module_dir) = (vault(), vault());
    let obsidian = Obsidian::start(|_| Reply::Status(404));
    let mut config = config(vault_dir.path(), obsidian.port, "");
    let module = config.modules.get_mut("test").unwrap();
    module.base_path = Some(module_dir.path().display().to_string());

    let transport = Transport::for_module(module).expect("the module overrides the root");
    transport.move_note(SHELF, ARCHIVED).await.unwrap();

    assert!(module_dir.path().join(ARCHIVED).exists());
    assert_eq!(obsidian.requests(), []);
}

// ─── The check alone ─────────────────────────────────────────────────────────

#[tokio::test]
async fn check_move_refuses_what_the_move_refuses_and_changes_nothing() {
    let dir = vault();
    std::fs::create_dir(dir.path().join("Beans/archive")).unwrap();
    std::fs::write(dir.path().join("Beans/archive/Taken.md"), "taken").unwrap();
    std::fs::write(dir.path().join("Beans/Taken.md"), "mine").unwrap();
    let before = snapshot(dir.path());
    let transport = fs_transport(dir.path());

    for (from, to) in [
        ("Beans/Nope.md", "Beans/archive/Nope.md"),
        ("Beans", "Archive/Beans"),
        ("Beans/Taken.md", "Beans/archive/Taken.md"),
        (SHELF, SHELF),
        (SHELF, "../x.md"),
    ] {
        let checked = transport.check_move(from, to).await.unwrap_err();
        assert_eq!(snapshot(dir.path()), before, "{from} -> {to}");
        let moved = transport.move_note(from, to).await.unwrap_err();
        assert_eq!(
            std::mem::discriminant(&checked),
            std::mem::discriminant(&moved),
            "{from} -> {to}: {checked:?} vs {moved:?}"
        );
    }
    assert_eq!(snapshot(dir.path()), before);
}

#[tokio::test]
async fn check_move_passes_without_moving_or_creating_anything() {
    let dir = vault();
    let before = snapshot(dir.path());
    let obsidian = Obsidian::serving(NOTE);
    for transport in [obsidian.transport(dir.path()), fs_transport(dir.path())] {
        transport.check_move(SHELF, ARCHIVED).await.unwrap();
    }
    assert_eq!(snapshot(dir.path()), before, "no archive folder either");
    assert_eq!(obsidian.methods(), ["GET"]);
}

#[tokio::test]
async fn over_the_api_check_move_runs_the_same_vault_check() {
    let dir = vault();
    let obsidian = Obsidian::serving("a different note");
    let err = obsidian
        .transport(dir.path())
        .check_move(SHELF, ARCHIVED)
        .await
        .unwrap_err();
    assert!(
        matches!(err, MoveError::SameVaultCheckFailed(_)),
        "got {err:?}"
    );
}
