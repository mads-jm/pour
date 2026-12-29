//! The typed errors behind the server's final codes (#78), at the engine:
//! `NoteExists` for a folder or a file that isn't UTF-8 at a create path on
//! the filesystem, and `DeviceNamePath` from `render_path`. The TUI shows
//! these errors' text. Names and dates are invented.

use std::collections::HashMap;

use chrono::{Local, TimeZone};
use pour::autocreate::create_new_note;
use pour::output::template::{DeviceNamePath, render_path};
use pour::transport::fs::FsWriter;
use pour::transport::{NoteExists, Transport};

fn fs(vault: &tempfile::TempDir) -> Transport {
    Transport::Fs(FsWriter::new(vault.path().to_path_buf()))
}

fn note_exists(err: &anyhow::Error) -> &NoteExists {
    err.downcast_ref::<NoteExists>()
        .unwrap_or_else(|| panic!("expected NoteExists, got: {err:#}"))
}

#[tokio::test]
async fn a_folder_at_the_path_is_note_exists_named_as_a_folder() {
    let vault = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(vault.path().join("Beans/Kenya.md")).unwrap();
    std::fs::write(vault.path().join("Beans/Kenya.md/inside.md"), "kept\n").unwrap();

    let err = create_new_note(&fs(&vault), "Beans/Kenya.md", "stub")
        .await
        .unwrap_err();

    let exists = note_exists(&err);
    assert_eq!(exists.vault_path, "Beans/Kenya.md");
    assert!(exists.folder);
    assert_eq!(err.to_string(), "a folder already exists at Beans/Kenya.md");
    assert!(vault.path().join("Beans/Kenya.md").is_dir());
    let inside = std::fs::read_to_string(vault.path().join("Beans/Kenya.md/inside.md")).unwrap();
    assert_eq!(inside, "kept\n");
}

/// A symlink at the path isn't followed, and the folder it points at is
/// left alone, but the message calls it a folder.
#[cfg(unix)]
#[tokio::test]
async fn a_symlink_to_a_folder_at_the_path_is_named_as_a_folder() {
    let vault = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(vault.path().join("Beans/Elsewhere")).unwrap();
    std::os::unix::fs::symlink(
        vault.path().join("Beans/Elsewhere"),
        vault.path().join("Beans/Kenya.md"),
    )
    .unwrap();

    let err = create_new_note(&fs(&vault), "Beans/Kenya.md", "stub")
        .await
        .unwrap_err();

    assert!(note_exists(&err).folder);
    assert_eq!(err.to_string(), "a folder already exists at Beans/Kenya.md");
    let link = std::fs::symlink_metadata(vault.path().join("Beans/Kenya.md")).unwrap();
    assert!(link.file_type().is_symlink());
    assert_eq!(
        std::fs::read_dir(vault.path().join("Beans/Elsewhere"))
            .unwrap()
            .count(),
        0
    );
}

#[tokio::test]
async fn a_non_utf8_file_at_the_path_is_note_exists() {
    let vault = tempfile::tempdir().unwrap();
    let bytes: &[u8] = b"caf\xe9 \xff\n";
    std::fs::create_dir_all(vault.path().join("Beans")).unwrap();
    std::fs::write(vault.path().join("Beans/Kenya.md"), bytes).unwrap();

    let err = create_new_note(&fs(&vault), "Beans/Kenya.md", "stub")
        .await
        .unwrap_err();

    let exists = note_exists(&err);
    assert_eq!(exists.vault_path, "Beans/Kenya.md");
    assert!(!exists.folder);
    assert_eq!(err.to_string(), "a note already exists at Beans/Kenya.md");
    assert_eq!(
        std::fs::read(vault.path().join("Beans/Kenya.md")).unwrap(),
        bytes
    );
}

/// The filesystem create still writes when nothing is at the path.
#[tokio::test]
async fn an_empty_path_is_still_created() {
    let vault = tempfile::tempdir().unwrap();

    create_new_note(&fs(&vault), "Beans/Kenya.md", "stub")
        .await
        .unwrap();

    let on_disk = std::fs::read_to_string(vault.path().join("Beans/Kenya.md")).unwrap();
    assert_eq!(on_disk, "stub");
}

#[test]
fn a_device_name_filename_is_a_typed_error_with_the_same_text() {
    let now = Local.with_ymd_and_hms(2026, 3, 4, 9, 30, 0).unwrap();
    let fields = HashMap::from([("title".to_string(), "lpt1".to_string())]);

    let err = render_path("Brews/{{title}}.md", &fields, None, now).unwrap_err();

    let device = err
        .downcast_ref::<DeviceNamePath>()
        .unwrap_or_else(|| panic!("expected DeviceNamePath, got: {err:#}"));
    assert_eq!(device.vault_path, "Brews/lpt1.md");
    assert_eq!(device.filename, "lpt1.md");
    assert_eq!(
        err.to_string(),
        "path \"Brews/lpt1.md\" names its file \"lpt1.md\", a Windows device name that can't be a filename"
    );
}
