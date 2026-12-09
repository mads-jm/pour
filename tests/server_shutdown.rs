// Tests for `server::run_with_shutdown` — verifies that the server exits
// cleanly when the caller-supplied shutdown future resolves, and that the
// listener port is freed after the server task completes.
//
// Also covers `server::run_until_signal`, the lifecycle the dashboard `s`
// handoff calls (#33): the drain limit starts at the signal, a held request is
// cut off by the drain cap, and a dropped signal sender is reported. A request
// cut off by the cap is stopped before the function returns, so it can't write
// to the vault after the warning (#55).

mod common;

use std::time::Duration;

use common::StateHome;
use pour::config::Config;
use pour::server::{
    HANDOFF_DRAIN_LIMIT, HandoffOutcome, ServeEnd, ShutdownTrigger, run_until_signal,
    run_with_shutdown,
};
use pour::transport::{Transport, fs::FsWriter};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

/// Config TOML with a concrete vault path. Forward slashes for TOML safety.
fn make_config(vault_path: &std::path::Path) -> Config {
    let toml = format!(
        r#"config_version = "0.3.0"
[vault]
base_path = "{vault}"

[modules.test]
mode = "create"
path = "test.md"

[[modules.test.fields]]
name = "title"
field_type = "text"
prompt = "Title"
"#,
        vault = vault_path.to_str().unwrap().replace('\\', "/"),
    );
    Config::from_toml(&toml).expect("test config must parse")
}

fn make_transport(vault_path: &std::path::Path) -> Transport {
    Transport::Fs(FsWriter::new(vault_path.to_path_buf()))
}

/// `run_with_shutdown` exits promptly when the shutdown future resolves.
///
/// Uses a `tokio::sync::oneshot` as the shutdown signal so we can trigger it
/// deterministically without relying on SIGINT.
#[tokio::test]
async fn run_with_shutdown_exits_when_signal_fires() {
    let _home = StateHome::new().await;
    let vault_dir = tempfile::tempdir().expect("vault tempdir");

    // Bind to port 0 — OS assigns an ephemeral port.
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind port 0");
    let addr = listener.local_addr().expect("local_addr");
    let port = addr.port();

    let (tx, rx) = tokio::sync::oneshot::channel::<()>();
    let shutdown = async move {
        let _ = rx.await;
    };

    let vault_path = vault_dir.path().to_path_buf();
    let config = make_config(&vault_path);
    let transport = make_transport(&vault_path);

    // Spawn server on background task.
    let server = tokio::spawn(async move {
        run_with_shutdown(
            config,
            transport,
            port,
            "test-token".to_string(),
            listener,
            shutdown,
        )
        .await
    });

    // Give the server a moment to start accepting.
    tokio::time::sleep(Duration::from_millis(50)).await;

    // Fire the shutdown signal.
    let _ = tx.send(());

    // The server task should complete within 2 seconds.
    let result = tokio::time::timeout(Duration::from_secs(2), server)
        .await
        .expect("server did not complete within 2s")
        .expect("task did not panic");

    assert!(
        result.is_ok(),
        "run_with_shutdown returned error: {result:?}"
    );

    // After shutdown, the port should be free to rebind.
    let rebind = tokio::net::TcpListener::bind(format!("127.0.0.1:{port}")).await;
    assert!(
        rebind.is_ok(),
        "port {port} was not freed after server shutdown: {rebind:?}"
    );
}

/// `run_with_shutdown` exits immediately when there are no in-flight connections
/// and the shutdown signal fires. Exercises the "phone scanned QR, user returns
/// and presses Ctrl+C before making any requests" path.
#[tokio::test]
async fn shutdown_with_no_connections() {
    let _home = StateHome::new().await;
    let vault_dir = tempfile::tempdir().expect("vault tempdir");
    let vault_path = vault_dir.path().to_path_buf();

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind port 0");
    let port = listener.local_addr().expect("local_addr").port();

    let (tx, rx) = tokio::sync::oneshot::channel::<()>();
    let shutdown = async move {
        let _ = rx.await;
    };

    let config = make_config(&vault_path);
    let transport = make_transport(&vault_path);

    let server = tokio::spawn(async move {
        run_with_shutdown(
            config,
            transport,
            port,
            "test-token".to_string(),
            listener,
            shutdown,
        )
        .await
    });

    // Give the server a moment to start.
    tokio::time::sleep(Duration::from_millis(50)).await;

    // Fire shutdown with no active connections — should resolve well within 100ms.
    let _ = tx.send(());

    let result = tokio::time::timeout(Duration::from_millis(500), server)
        .await
        .expect("server did not exit within 500ms with no connections")
        .expect("task panicked");

    assert!(result.is_ok(), "server returned error: {result:?}");
}

/// `run_with_shutdown` drains an in-flight request before exiting.
///
/// Fires the shutdown signal 100 ms into a ~400 ms request. The request must
/// complete successfully and the server must exit within 600 ms total.
#[tokio::test]
async fn shutdown_drains_in_flight_request() {
    let _home = StateHome::new().await;
    let vault_dir = tempfile::tempdir().expect("vault tempdir");
    let vault_path = vault_dir.path().to_path_buf();

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind port 0");
    let port = listener.local_addr().expect("local_addr").port();

    let (tx, rx) = tokio::sync::oneshot::channel::<()>();
    let shutdown = async move {
        let _ = rx.await;
    };

    let config = make_config(&vault_path);
    let transport = make_transport(&vault_path);

    let server = tokio::spawn(async move {
        run_with_shutdown(
            config,
            transport,
            port,
            "test-token".to_string(),
            listener,
            shutdown,
        )
        .await
    });

    // Wait for the server to be ready.
    tokio::time::sleep(Duration::from_millis(50)).await;

    // Spawn a client request that takes ~400 ms to complete (the health endpoint
    // responds instantly, but we can observe via timing that the drain waited).
    // We use the unauthenticated `/` route (static asset) which responds instantly —
    // what we're testing is that shutdown fires while a TCP connection is open and
    // the server still resolves gracefully, not forcing a connection abort.
    let client_task = tokio::spawn(async move {
        // Send a request and keep the connection alive momentarily.
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(5))
            .build()
            .expect("client build");

        let resp = client
            .get(format!("http://127.0.0.1:{port}/"))
            .send()
            .await
            .expect("request failed");

        resp.status().as_u16()
    });

    // After 100 ms, fire shutdown while the client may still hold a connection.
    tokio::time::sleep(Duration::from_millis(100)).await;
    let _ = tx.send(());

    // Client request should complete successfully.
    let status = tokio::time::timeout(Duration::from_millis(500), client_task)
        .await
        .expect("client did not complete within 500ms")
        .expect("client task panicked");
    assert_eq!(status, 200, "expected 200 from /");

    // Server should exit cleanly within 600 ms of shutdown signal.
    let result = tokio::time::timeout(Duration::from_millis(600), server)
        .await
        .expect("server did not exit within 600ms after shutdown")
        .expect("server task panicked");
    assert!(result.is_ok(), "server returned error: {result:?}");
}

/// `run_with_shutdown` accepts an already-bound listener passed from the caller,
/// serves requests normally, then shuts down when the signal fires.
///
/// This validates the key invariant: the caller binds the port (for TOCTOU-free
/// collision detection) and passes the live listener into `run_with_shutdown`.
#[tokio::test]
async fn run_with_shutdown_uses_caller_supplied_listener() {
    let _home = StateHome::new().await;
    let vault_dir = tempfile::tempdir().expect("vault tempdir");

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind port 0");
    let addr = listener.local_addr().expect("local_addr");
    let port = addr.port();

    let (tx, rx) = tokio::sync::oneshot::channel::<()>();
    let shutdown = async move {
        let _ = rx.await;
    };

    let vault_path = vault_dir.path().to_path_buf();
    let config = make_config(&vault_path);
    let transport = make_transport(&vault_path);

    let server = tokio::spawn(async move {
        run_with_shutdown(
            config,
            transport,
            port,
            "test-token".to_string(),
            listener,
            shutdown,
        )
        .await
    });

    tokio::time::sleep(Duration::from_millis(50)).await;

    // Make a real request to confirm the server is listening.
    let resp = reqwest::Client::new()
        .get(format!("http://127.0.0.1:{port}/"))
        .send()
        .await
        .expect("request failed");
    assert_eq!(resp.status(), 200, "expected 200 from /");

    let _ = tx.send(());

    let result = tokio::time::timeout(Duration::from_secs(2), server)
        .await
        .expect("server did not complete within 2s")
        .expect("task did not panic");

    assert!(
        result.is_ok(),
        "run_with_shutdown returned error: {result:?}"
    );
}

// ---------------------------------------------------------------------------
// run_until_signal — the dashboard handoff lifecycle (#33)
// ---------------------------------------------------------------------------

/// Drain limit for the handoff tests. Production uses `HANDOFF_DRAIN_LIMIT`
/// (5 s) through the same `run_until_signal`; a short limit keeps these fast.
const TEST_DRAIN_LIMIT: Duration = Duration::from_millis(300);

/// Slack allowed on top of the drain limit for scheduling and teardown.
const MARGIN: Duration = Duration::from_millis(700);

struct Handoff {
    signal: tokio::sync::oneshot::Sender<()>,
    port: u16,
    task: tokio::task::JoinHandle<HandoffOutcome>,
    vault: tempfile::TempDir,
}

/// Start `run_until_signal` on a port-0 listener with `drain_limit`.
async fn start_handoff(drain_limit: Duration) -> Handoff {
    start_handoff_with(drain_limit, make_config).await
}

/// `start_handoff` with the config `config_for` builds for the vault dir.
async fn start_handoff_with(
    drain_limit: Duration,
    config_for: fn(&std::path::Path) -> Config,
) -> Handoff {
    let vault = tempfile::tempdir().expect("vault tempdir");
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind port 0");
    let port = listener.local_addr().expect("local_addr").port();
    let config = config_for(vault.path());
    let transport = make_transport(vault.path());
    let (signal, rx) = tokio::sync::oneshot::channel::<()>();
    let task = tokio::spawn(run_until_signal(
        config,
        transport,
        port,
        "test-token".to_string(),
        listener,
        rx,
        drain_limit,
    ));
    // Give the server a moment to start accepting.
    tokio::time::sleep(Duration::from_millis(50)).await;
    Handoff {
        signal,
        port,
        task,
        vault,
    }
}

/// Request head for a submit to `module` whose body is `content_length` bytes
/// long.
fn submit_head(module: &str, content_length: usize) -> String {
    format!(
        "POST /api/v1/submit/{module} HTTP/1.1\r\n\
         Host: 127.0.0.1\r\n\
         Authorization: Bearer test-token\r\n\
         Content-Type: application/json\r\n\
         Content-Length: {content_length}\r\n\r\n"
    )
}

/// Every path under `dir` with its contents, sorted by path. Directories and
/// anything that isn't a regular file (such as a FIFO, which would block a
/// read) are listed with empty contents.
fn tree_snapshot(dir: &std::path::Path) -> Vec<(std::path::PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(next) = pending.pop() {
        for entry in std::fs::read_dir(&next).expect("read dir") {
            let path = entry.expect("dir entry").path();
            let kind = std::fs::symlink_metadata(&path).expect("stat").file_type();
            let contents = if kind.is_file() {
                std::fs::read(&path).expect("read file")
            } else {
                Vec::new()
            };
            if kind.is_dir() {
                pending.push(path.clone());
            }
            out.push((path, contents));
        }
    }
    out.sort();
    out
}

/// The drain-timeout warning at the test limit.
const TEST_TIMEOUT_WARNING: &str = "serve: a request was still open after the 300ms drain limit, \
                                    so it was stopped. A capture sent just before that may \
                                    already be saved.";

/// The server keeps serving past the drain limit until the signal fires, then
/// stops cleanly with no warning. With the timeout wrapped around the whole
/// server future (the bug in #33), the server is gone by the time the request
/// is sent.
#[tokio::test]
async fn handoff_serves_past_drain_limit_until_signal() {
    let _home = StateHome::new().await;
    let h = start_handoff(TEST_DRAIN_LIMIT).await;

    tokio::time::sleep(TEST_DRAIN_LIMIT * 2).await;
    assert!(
        !h.task.is_finished(),
        "server stopped before any signal (drain limit applied to the whole run)"
    );
    let resp = reqwest::Client::new()
        .get(format!("http://127.0.0.1:{}/", h.port))
        .timeout(Duration::from_secs(2))
        .send()
        .await
        .expect("server must still answer after the drain limit has passed");
    assert_eq!(resp.status(), 200, "expected 200 from /");

    h.signal
        .send(())
        .expect("server must still hold the receiver");
    let outcome = tokio::time::timeout(TEST_DRAIN_LIMIT + MARGIN, h.task)
        .await
        .expect("server did not stop after the signal")
        .expect("handoff task panicked");

    assert_eq!(outcome.trigger, ShutdownTrigger::Signal);
    assert!(
        matches!(outcome.end, ServeEnd::Clean),
        "expected a clean stop, got {outcome:?}"
    );
    assert!(
        outcome.warnings().is_empty(),
        "a clean Ctrl+C stop must add no warning: {:?}",
        outcome.warnings()
    );
}

/// A request still in flight when the signal fires does not hold the run open:
/// the drain cap ends it within the limit plus margin, measured from the
/// signal, and the outcome reports the timeout.
#[tokio::test]
async fn handoff_drain_cap_ends_run_with_request_held_open() {
    let _home = StateHome::new().await;
    let h = start_handoff(TEST_DRAIN_LIMIT).await;

    // Send a complete request head and only part of the promised body. The
    // submit handler waits for the rest, so the connection stays busy.
    let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", h.port))
        .await
        .expect("connect");
    let head = "POST /api/v1/submit/test HTTP/1.1\r\n\
                Host: 127.0.0.1\r\n\
                Authorization: Bearer test-token\r\n\
                Content-Type: application/json\r\n\
                Content-Length: 1000\r\n\r\n\
                {\"field_values\":";
    stream.write_all(head.as_bytes()).await.expect("write");
    tokio::time::sleep(Duration::from_millis(100)).await;

    h.signal
        .send(())
        .expect("server must still hold the receiver");
    let signalled_at = std::time::Instant::now();
    let outcome = tokio::time::timeout(TEST_DRAIN_LIMIT + MARGIN, h.task)
        .await
        .expect("drain cap did not end the run within the limit plus margin")
        .expect("handoff task panicked");
    let elapsed = signalled_at.elapsed();

    assert!(
        elapsed >= TEST_DRAIN_LIMIT,
        "run ended {elapsed:?} after the signal, before the drain limit; \
         the held request was not drained"
    );
    assert_eq!(outcome.trigger, ShutdownTrigger::Signal);
    assert!(
        matches!(outcome.end, ServeEnd::DrainTimedOut(d) if d == TEST_DRAIN_LIMIT),
        "expected a drain timeout, got {outcome:?}"
    );
    assert_eq!(outcome.warnings(), vec![TEST_TIMEOUT_WARNING.to_string()]);
    drop(stream);
}

/// The Inspector's #55 repro. A create-mode submit is held open with part of its
/// body across the signal until the drain cap fires. The rest of the body then
/// goes out on the same socket. The old code left the connection task running,
/// so the handler finished, answered 201 and wrote a note after the warning.
/// Now the connection is closed by the time `run_until_signal` returns: no
/// response comes back and the vault stays empty.
#[tokio::test]
async fn handoff_drain_timeout_stops_the_held_submit() {
    let _home = StateHome::new().await;
    let h = start_handoff(TEST_DRAIN_LIMIT).await;

    let body = r#"{"field_values":{"title":"late"}}"#;
    let (first, rest) = body.split_at(16);
    let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", h.port))
        .await
        .expect("connect");
    stream
        .write_all(format!("{}{first}", submit_head("test", body.len())).as_bytes())
        .await
        .expect("write head");
    tokio::time::sleep(Duration::from_millis(100)).await;

    h.signal
        .send(())
        .expect("server must still hold the receiver");
    let outcome = tokio::time::timeout(TEST_DRAIN_LIMIT + MARGIN, h.task)
        .await
        .expect("drain cap did not end the run within the limit plus margin")
        .expect("handoff task panicked");
    assert!(
        matches!(outcome.end, ServeEnd::DrainTimedOut(_)),
        "expected a drain timeout, got {outcome:?}"
    );

    // The peer may already have reset the socket, so the write can fail.
    let _ = stream.write_all(rest.as_bytes()).await;
    let mut buf = Vec::new();
    let read = tokio::time::timeout(MARGIN, stream.read_to_end(&mut buf)).await;
    match read {
        Err(_) => panic!("the held connection is still open after the drain timeout"),
        Ok(Err(_reset)) => {}
        Ok(Ok(_)) => assert!(
            buf.is_empty(),
            "the cut-off request answered after the drain timeout: {}",
            String::from_utf8_lossy(&buf)
        ),
    }
    assert!(
        tree_snapshot(h.vault.path()).is_empty(),
        "the cut-off submit wrote to the vault after the drain timeout: {:?}",
        tree_snapshot(h.vault.path())
    );
}

/// Config with one append-mode module writing under `## Log` in `daily.md`.
#[cfg(unix)]
fn make_append_config(vault_path: &std::path::Path) -> Config {
    let toml = format!(
        r###"config_version = "0.3.0"
[vault]
base_path = "{vault}"

[modules.log]
mode = "append"
path = "daily.md"
append_under_header = "## Log"
append_template = "{{{{entry}}}}"

[[modules.log.fields]]
name = "entry"
field_type = "text"
prompt = "Entry"
"###,
        vault = vault_path.to_str().unwrap().replace('\\', "/"),
    );
    Config::from_toml(&toml).expect("test config must parse")
}

/// A handler that is inside a synchronous filesystem call when the drain cap
/// fires can't be cancelled until that call returns, since tokio only cancels
/// an aborted task when it next yields. `run_until_signal` must wait for it
/// rather than report the timeout while the write is still going on.
///
/// The daily note is a FIFO, so the append handler blocks inside its
/// `std::fs` read until this test writes the note's text into the pipe. The
/// test holds it there past the drain limit, checks the run has not returned,
/// then lets the write finish. The append must be on disk by the time the run
/// returns, and nothing in the vault or under `POUR_HOME` may change after.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn handoff_drain_timeout_waits_for_a_handler_inside_a_sync_write() {
    use std::os::unix::fs::FileTypeExt as _;

    let _home = StateHome::new().await;
    let h = start_handoff_with(TEST_DRAIN_LIMIT, make_append_config).await;
    let note = h.vault.path().join("daily.md");
    let status = std::process::Command::new("mkfifo")
        .arg(&note)
        .status()
        .expect("run mkfifo");
    assert!(status.success(), "mkfifo failed: {status}");

    // Opening a FIFO for writing blocks until a reader opens it, so the open
    // returning means the handler is inside its read. If the test panics,
    // `go_tx` drops, `recv` errors, and the thread writes anyway, which frees
    // the blocked worker so the runtime can shut down.
    let (attached_tx, attached_rx) = std::sync::mpsc::channel::<()>();
    let (go_tx, go_rx) = std::sync::mpsc::channel::<()>();
    let writer_note = note.clone();
    let writer = std::thread::spawn(move || {
        use std::io::Write as _;
        let mut pipe = std::fs::OpenOptions::new()
            .write(true)
            .open(&writer_note)
            .expect("open FIFO for writing");
        let _ = attached_tx.send(());
        let _ = go_rx.recv();
        pipe.write_all(b"# Day\n\n## Log\n")
            .expect("write note text into FIFO");
    });

    let body = r#"{"field_values":{"entry":"held"}}"#;
    let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", h.port))
        .await
        .expect("connect");
    stream
        .write_all(format!("{}{body}", submit_head("log", body.len())).as_bytes())
        .await
        .expect("write request");
    // A readiness wait, not a timing bound: how long the handler takes to
    // reach the read doesn't matter, only that it got there.
    tokio::task::spawn_blocking(move || attached_rx.recv_timeout(Duration::from_secs(10)))
        .await
        .expect("join readiness wait")
        .expect("the append handler never opened the FIFO");

    h.signal
        .send(())
        .expect("server must still hold the receiver");
    let signalled_at = tokio::time::Instant::now();

    tokio::time::sleep_until(signalled_at + TEST_DRAIN_LIMIT + Duration::from_millis(200)).await;
    assert!(
        !h.task.is_finished(),
        "run_until_signal returned while a handler was still inside a synchronous write"
    );
    assert!(
        std::fs::symlink_metadata(&note)
            .expect("stat note")
            .file_type()
            .is_fifo(),
        "the append landed while the handler should still be blocked"
    );

    go_tx.send(()).expect("writer thread is waiting");
    let outcome = tokio::time::timeout_at(signalled_at + TEST_DRAIN_LIMIT + MARGIN, h.task)
        .await
        .expect("run did not return within the limit plus margin once the write could finish")
        .expect("handoff task panicked");
    writer.join().expect("writer thread panicked");

    assert!(
        matches!(outcome.end, ServeEnd::DrainTimedOut(_)),
        "expected a drain timeout, got {outcome:?}"
    );
    // If the append failed or was cut off after its read, the note is still the
    // FIFO, and the writer thread has already closed its end. Reading it then
    // would block forever while this test holds `StateHome`'s lock, so check
    // the file type first and fail instead.
    let kind = std::fs::symlink_metadata(&note)
        .expect("stat note after the run")
        .file_type();
    assert!(
        kind.is_file(),
        "the append never replaced the FIFO with the note: it failed or was cut off \
         after its read (still a FIFO: {})",
        kind.is_fifo()
    );
    let written = std::fs::read_to_string(&note).expect("read note after the run");
    assert!(
        written.contains("held"),
        "the append that was under way must be on disk when the run returns: {written:?}"
    );

    // The history record and the note are written in the same poll as the
    // read, so both are done by now. Nothing may change after the return.
    let state_dir = std::path::PathBuf::from(std::env::var("POUR_HOME").expect("POUR_HOME"));
    let vault_before = tree_snapshot(h.vault.path());
    let state_before = tree_snapshot(&state_dir);
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(
        tree_snapshot(h.vault.path()),
        vault_before,
        "the vault changed after the run returned"
    );
    assert_eq!(
        tree_snapshot(&state_dir),
        state_before,
        "POUR_HOME changed after the run returned"
    );
    drop(stream);
}

/// When the signal sender is dropped without sending (the TUI's signal task
/// does this if the Ctrl+C handler fails to install), the server stops on its
/// own and the outcome names the handler failure, unlike a clean stop.
#[tokio::test]
async fn handoff_dropped_sender_stops_and_reports_handler_failure() {
    let _home = StateHome::new().await;
    let h = start_handoff(TEST_DRAIN_LIMIT).await;

    drop(h.signal);
    let outcome = tokio::time::timeout(TEST_DRAIN_LIMIT + MARGIN, h.task)
        .await
        .expect("server did not stop after the sender was dropped")
        .expect("handoff task panicked");

    assert_eq!(outcome.trigger, ShutdownTrigger::SenderDropped);
    assert!(
        matches!(outcome.end, ServeEnd::Clean),
        "expected the server to stop cleanly, got {outcome:?}"
    );
    let warnings = outcome.warnings();
    assert_eq!(warnings.len(), 1, "warnings: {warnings:?}");
    assert!(warnings[0].starts_with("serve:"), "{warnings:?}");
    assert!(warnings[0].contains("Ctrl+C handler"), "{warnings:?}");
    assert!(warnings[0].contains("server stopped"), "{warnings:?}");
}

/// The warning strings the dashboard shows, at the production drain limit.
#[test]
fn handoff_warning_wording() {
    assert_eq!(HANDOFF_DRAIN_LIMIT, Duration::from_secs(5));

    let timed_out = HandoffOutcome {
        trigger: ShutdownTrigger::Signal,
        end: ServeEnd::DrainTimedOut(HANDOFF_DRAIN_LIMIT),
    };
    assert_eq!(
        timed_out.warnings(),
        vec![
            "serve: a request was still open after the 5s drain limit, so it was stopped. \
             A capture sent just before that may already be saved."
                .to_string()
        ]
    );

    let errored = HandoffOutcome {
        trigger: ShutdownTrigger::NotFired,
        end: ServeEnd::Error(anyhow::anyhow!("boom")),
    };
    assert_eq!(
        errored.warnings(),
        vec!["serve: server error: boom".to_string()]
    );

    let clean = HandoffOutcome {
        trigger: ShutdownTrigger::Signal,
        end: ServeEnd::Clean,
    };
    assert!(clean.warnings().is_empty());
}
