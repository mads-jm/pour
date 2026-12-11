//! Priors' `match_on` compares a `number` field's values as numbers (#83).
//!
//! Create mode now writes `dose: 18` where notes from before held
//! `dose: "18.0"`, so a folder holds both. A form value `18.0` or `18` must
//! agree with either, over the filesystem (which reads the text) and over the
//! API (which gets Obsidian's JSON, a number for a bare value). A `text` field
//! keeps comparing text. Names and values are invented.

#[path = "support/obsidian.rs"]
mod obsidian;

use std::collections::HashMap;
use std::path::Path;

use serde_json::{Value, json};

use obsidian::{Obsidian, Reply};
use pour::config::Config;
use pour::priors::search::fetch_corpus;
use pour::priors::{PriorsPlan, resolve};
use pour::transport::Transport;
use pour::transport::fs::FsWriter;

const CONFIG: &str = r#"
[vault]
base_path = "/tmp/vault"

[modules.brew]
mode = "create"
path = "Brews/brew.md"

[[modules.brew.fields]]
name = "dose"
field_type = "number"
prompt = "Dose"

[[modules.brew.fields]]
name = "grind"
field_type = "text"
prompt = "Grind"

[modules.brew.priors]
match_on = ["dose", "grind"]
show = ["dose", "grind"]
limit = 10
"#;

/// Each note: its file name, its bytes, and the frontmatter Obsidian's API
/// returns for those bytes. A bare number is a JSON number, a quoted one a
/// JSON string.
fn notes() -> Vec<(&'static str, &'static str, Value)> {
    vec![
        (
            "old.md",
            "---\ndose: \"18.0\"\ngrind: \"18.0\"\n---\n",
            json!({ "dose": "18.0", "grind": "18.0" }),
        ),
        (
            "new.md",
            "---\ndose: 18\ngrind: \"18\"\n---\n",
            json!({ "dose": 18, "grind": "18" }),
        ),
        (
            "other.md",
            "---\ndose: 20\ngrind: \"20\"\n---\n",
            json!({ "dose": 20, "grind": "20" }),
        ),
        (
            "odd.md",
            "---\ndose: about 18\ngrind: fine\n---\n",
            json!({ "dose": "about 18", "grind": "fine" }),
        ),
        (
            "inf.md",
            "---\ndose: \"inf\"\ngrind: fine\n---\n",
            json!({ "dose": "inf", "grind": "fine" }),
        ),
    ]
}

fn vault() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("Brews")).unwrap();
    for (name, bytes, _) in notes() {
        std::fs::write(dir.path().join("Brews").join(name), bytes).unwrap();
    }
    dir
}

/// The stand-in Obsidian over `root`, answering each note's GET with its JSON.
fn obsidian(root: &Path) -> Obsidian {
    let replies: HashMap<String, Vec<u8>> = notes()
        .into_iter()
        .map(|(name, _, frontmatter)| {
            let body = json!({ "frontmatter": frontmatter, "stat": { "mtime": 1 } });
            (
                format!("/vault/Brews/{name}"),
                body.to_string().into_bytes(),
            )
        })
        .collect();
    Obsidian::over(root, move |request| {
        (request.method == "GET")
            .then(|| replies.get(&request.path).cloned())
            .flatten()
            .map(Reply::Ok)
    })
}

/// The notes whose `field` agrees with `value`, by name, over `transport`.
async fn agreeing(transport: &Transport, field: &str, value: &str) -> Vec<String> {
    columns(CONFIG, transport, field, value, |score| score == 1).await
}

/// The priors `config`'s `brew` module shows for a form holding only `field`
/// = `value`, by name, keeping the columns whose score passes `keep`.
async fn columns(
    config: &str,
    transport: &Transport,
    field: &str,
    value: &str,
    keep: impl Fn(usize) -> bool,
) -> Vec<String> {
    let config = Config::from_toml(config).expect("fixture config should load");
    let plan = PriorsPlan::build(&config.modules["brew"]);
    let corpus = fetch_corpus(transport, "Brews", None).await;
    assert_eq!(corpus.len(), notes().len());
    let form = HashMap::from([(field.to_string(), value.to_string())]);
    let panel = resolve(&plan, &corpus, &form);
    let mut names: Vec<String> = panel
        .columns
        .iter()
        .filter(|c| keep(c.score))
        .map(|c| c.path.rsplit('/').next().unwrap().to_string())
        .collect();
    names.sort();
    names
}

/// `check` over the filesystem and over the API.
async fn on_both(check: impl AsyncFn(&Transport, &str)) {
    let fs_vault = vault();
    check(
        &Transport::Fs(FsWriter::new(fs_vault.path().to_path_buf())),
        "fs",
    )
    .await;
    let api_vault = vault();
    let stand_in = obsidian(api_vault.path());
    check(&stand_in.transport(api_vault.path()), "api").await;
}

#[tokio::test]
async fn a_number_field_agrees_with_old_quoted_and_new_bare_notes_alike() {
    on_both(async |transport, at| {
        for typed in ["18.0", "18", "18.00", " 18 "] {
            assert_eq!(
                agreeing(transport, "dose", typed).await,
                ["new.md", "old.md"],
                "{at}: {typed:?}"
            );
        }
        assert_eq!(
            agreeing(transport, "dose", "20").await,
            ["other.md"],
            "{at}"
        );
    })
    .await;
}

#[tokio::test]
async fn a_value_that_is_not_a_finite_number_compares_as_text() {
    on_both(async |transport, at| {
        assert_eq!(
            agreeing(transport, "dose", "about 18").await,
            ["odd.md"],
            "{at}"
        );
        assert_eq!(agreeing(transport, "dose", "inf").await, ["inf.md"], "{at}");
        assert!(agreeing(transport, "dose", "Inf").await.is_empty(), "{at}");
    })
    .await;
}

#[tokio::test]
async fn a_text_field_still_compares_text() {
    on_both(async |transport, at| {
        assert_eq!(
            agreeing(transport, "grind", "18.0").await,
            ["old.md"],
            "{at}"
        );
        assert_eq!(agreeing(transport, "grind", "18").await, ["new.md"], "{at}");
    })
    .await;
}

/// `dose` gates `milk` through `show_when`, and only `grind` is scored, so the
/// columns shown are exactly the priors the gate keeps.
const GATED: &str = r#"
[vault]
base_path = "/tmp/vault"

[modules.brew]
mode = "create"
path = "Brews/brew.md"

[[modules.brew.fields]]
name = "dose"
field_type = "number"
prompt = "Dose"

[[modules.brew.fields]]
name = "grind"
field_type = "text"
prompt = "Grind"

[[modules.brew.fields]]
name = "milk"
field_type = "text"
prompt = "Milk"
show_when = { field = "dose", equals = "18" }

[modules.brew.priors]
match_on = ["grind"]
show = ["dose", "grind"]
limit = 10
"#;

/// A `show_when` gate on a `number` field is a hard filter that compares
/// numbers too, so a form's `18.0` keeps old quoted and new bare notes and
/// drops the rest. Landing fix for the round-2 review's Minor 1.
#[tokio::test]
async fn a_number_gate_keeps_old_and_new_notes_alike() {
    on_both(async |transport, at| {
        for typed in ["18.0", "18"] {
            assert_eq!(
                columns(GATED, transport, "dose", typed, |_| true).await,
                ["new.md", "old.md"],
                "{at}: {typed:?}"
            );
        }
        assert_eq!(
            columns(GATED, transport, "dose", "20", |_| true).await,
            ["other.md"],
            "{at}"
        );
    })
    .await;
}

/// `Wikilink` mode on a `number` field compares the link text, not numbers.
#[tokio::test]
async fn wikilink_mode_on_a_number_field_still_compares_text() {
    let config = CONFIG.replace(
        r#"match_on = ["dose", "grind"]"#,
        r#"match_on = [{ field = "dose", mode = "wikilink" }]"#,
    );
    on_both(async |transport, at| {
        assert_eq!(
            columns(&config, transport, "dose", "18.0", |score| score == 1).await,
            ["old.md"],
            "{at}"
        );
    })
    .await;
}
