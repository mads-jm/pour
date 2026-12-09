//! The accept loop behind [`super::run_with_shutdown`] and
//! [`super::run_until_signal`].
//!
//! This is axum 0.7.9's `serve(..).with_graceful_shutdown(..)` loop with one
//! change: each connection task goes into a `JoinSet` the caller owns instead
//! of a bare `tokio::spawn`. axum keeps its connection tasks to itself, so
//! dropping its serve future left them running. The dashboard handoff needs
//! them back to abort a request still open at its drain limit and to wait until
//! that request has stopped (#55).

use std::future::Future;
use std::net::SocketAddr;
use std::time::Duration;

use axum::Router;
use hyper_util::rt::{TokioExecutor, TokioIo};
use hyper_util::server::conn::auto::Builder;
use hyper_util::service::TowerToHyperService;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;
use tokio::task::JoinSet;

/// Serve `app` on `listener` until `shutdown` resolves, then drain.
///
/// Every accepted connection runs as a task in `connections`. When `shutdown`
/// resolves, the listener closes, each connection is told to finish its
/// current request and close, and this returns once every task has ended.
///
/// Dropping this future before it returns leaves the tasks in `connections`
/// running. The caller decides whether to abort them.
pub(crate) async fn serve<F>(
    listener: TcpListener,
    app: Router,
    shutdown: F,
    connections: &mut JoinSet<()>,
) where
    F: Future<Output = ()>,
{
    tokio::pin!(shutdown);
    // `send` marks the value changed, which wakes every connection task's
    // `changed()`. Tasks only start before the send, so none can miss it.
    let (drain_tx, drain_rx) = watch::channel(());

    loop {
        let (stream, remote_addr) = tokio::select! {
            accepted = accept(&listener) => match accepted {
                Some(conn) => conn,
                None => continue,
            },
            () = &mut shutdown => break,
        };

        // A finished task keeps its result in the set until it is joined.
        // Reap here so `pour serve`, which never drains, holds one entry per
        // open connection rather than one per connection it ever accepted.
        while connections.try_join_next().is_some() {}

        let service = TowerToHyperService::new(app.clone());
        let mut drain = drain_rx.clone();
        connections.spawn(async move {
            let builder = Builder::new(TokioExecutor::new());
            let conn = builder.serve_connection_with_upgrades(TokioIo::new(stream), service);
            tokio::pin!(conn);
            tokio::select! {
                result = conn.as_mut() => {
                    if let Err(e) = result {
                        tracing::trace!("failed to serve connection {remote_addr}: {e:#}");
                    }
                    return;
                }
                // `Err` means the serve future was dropped; shut down either way.
                _ = drain.changed() => conn.as_mut().graceful_shutdown(),
            }
            if let Err(e) = conn.await {
                tracing::trace!("failed to serve connection {remote_addr}: {e:#}");
            }
        });
    }

    drop(listener);
    let _ = drain_tx.send(());
    while connections.join_next().await.is_some() {}
}

/// Accept one connection. `None` means try again: the peer gave up before the
/// accept finished, or the accept failed and we waited a second first (axum's
/// handling, kept so that running out of file descriptors doesn't spin).
async fn accept(listener: &TcpListener) -> Option<(TcpStream, SocketAddr)> {
    match listener.accept().await {
        Ok(conn) => Some(conn),
        Err(e) => {
            if !matches!(
                e.kind(),
                std::io::ErrorKind::ConnectionRefused
                    | std::io::ErrorKind::ConnectionAborted
                    | std::io::ErrorKind::ConnectionReset
            ) {
                tracing::error!("accept error: {e}");
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
            None
        }
    }
}
