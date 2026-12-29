//! `FsWriter::create_file` writes a temp file beside the note and renames it
//! into place, and never replaces anything at the path (#59). A kill mid-write
//! can't be staged here; what can be checked is that the temp file never
//! outlives a create and never shows up in a listing.

use pour::transport::NoteExists;
use pour::transport::fs::FsWriter;
use std::path::Path;

/// Every name in `dir`, sorted.
fn names(dir: &Path) -> Vec<String> {
    let mut found: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    found.sort();
    found
}

fn note_exists(err: &anyhow::Error) -> &NoteExists {
    err.downcast_ref::<NoteExists>()
        .unwrap_or_else(|| panic!("expected NoteExists, got: {err:#}"))
}

#[test]
fn a_create_leaves_only_the_note() {
    let dir = tempfile::tempdir().unwrap();
    let writer = FsWriter::new(dir.path().to_path_buf());

    writer
        .create_file("Beans/Kenya.md", "---\nroaster: Lantern Hill\n---\n")
        .unwrap();

    assert_eq!(names(&dir.path().join("Beans")), ["Kenya.md"]);
    assert_eq!(
        std::fs::read_to_string(dir.path().join("Beans/Kenya.md")).unwrap(),
        "---\nroaster: Lantern Hill\n---\n"
    );
}

#[test]
fn a_refused_create_is_typed_and_leaves_the_note_alone() {
    let dir = tempfile::tempdir().unwrap();
    let writer = FsWriter::new(dir.path().to_path_buf());
    std::fs::create_dir_all(dir.path().join("Beans")).unwrap();
    std::fs::write(dir.path().join("Beans/Kenya.md"), "mine").unwrap();

    let err = writer.create_file("Beans/Kenya.md", "stub").unwrap_err();

    // The vault-relative path, never the one on disk.
    assert_eq!(note_exists(&err).vault_path, "Beans/Kenya.md");
    assert_eq!(err.to_string(), "a note already exists at Beans/Kenya.md");
    assert_eq!(
        std::fs::read_to_string(dir.path().join("Beans/Kenya.md")).unwrap(),
        "mine"
    );
    assert_eq!(names(&dir.path().join("Beans")), ["Kenya.md"]);
}

#[test]
fn a_folder_at_the_path_refuses_the_create() {
    let dir = tempfile::tempdir().unwrap();
    let writer = FsWriter::new(dir.path().to_path_buf());
    std::fs::create_dir_all(dir.path().join("Beans/Kenya.md")).unwrap();

    let err = writer.create_file("Beans/Kenya.md", "stub").unwrap_err();

    assert_eq!(note_exists(&err).vault_path, "Beans/Kenya.md");
    assert_eq!(names(&dir.path().join("Beans")), ["Kenya.md"]);
}

/// `Path::exists` follows the link and says `false`; a rename would then
/// replace the link with the note.
#[cfg(unix)]
#[test]
fn a_dangling_symlink_at_the_path_refuses_the_create() {
    let dir = tempfile::tempdir().unwrap();
    let writer = FsWriter::new(dir.path().to_path_buf());
    std::fs::create_dir_all(dir.path().join("Beans")).unwrap();
    let link = dir.path().join("Beans/Kenya.md");
    std::os::unix::fs::symlink("Nowhere.md", &link).unwrap();

    let err = writer.create_file("Beans/Kenya.md", "stub").unwrap_err();

    assert_eq!(note_exists(&err).vault_path, "Beans/Kenya.md");
    assert!(
        std::fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(std::fs::read_link(&link).unwrap(), Path::new("Nowhere.md"));
    assert_eq!(names(&dir.path().join("Beans")), ["Kenya.md"]);
}

/// A temp file a killed create left behind has a name neither listing offers.
#[test]
fn a_leftover_temp_file_is_not_an_option() {
    let dir = tempfile::tempdir().unwrap();
    let writer = FsWriter::new(dir.path().to_path_buf());
    writer.create_file("Beans/Kenya.md", "first").unwrap();
    std::fs::write(dir.path().join("Beans/.pour-create-4242-0.tmp"), "half").unwrap();

    assert_eq!(writer.list_directory("Beans").unwrap(), ["Kenya"]);
    let all: Vec<String> = writer
        .list_directory_all("Beans")
        .unwrap()
        .into_iter()
        .map(|e| e.name)
        .collect();
    assert_eq!(all, ["Kenya"]);

    // And it doesn't get in the way of the next create.
    writer.create_file("Beans/Sumatra.md", "second").unwrap();
    assert_eq!(
        writer.list_directory("Beans").unwrap(),
        ["Kenya", "Sumatra"]
    );
}
