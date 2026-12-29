//! The served sw.js registers Background Sync from one place only, a fresh
//! queued submit (#78). A register from inside a drain made the browser fire
//! the sync event again as soon as it resolved, so a server answering 5xx got
//! requests back to back. There is no JS runner, so this reads what
//! `pour serve` sends. The drain's behavior was checked in a Node harness (see
//! the cycle's notes).

use axum::Router;
use axum::body::to_bytes;
use axum::http::{Request, StatusCode};
use axum::routing::get;
use tower::ServiceExt as _;

use pour::server::sw_js_handler;

async fn served_sw_js() -> String {
    let router: Router = Router::new().route("/sw.js", get(sw_js_handler));
    let request = Request::builder()
        .uri("/sw.js")
        .body(axum::body::Body::empty())
        .unwrap();
    let response = router.oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
    String::from_utf8(bytes.to_vec()).unwrap()
}

#[tokio::test]
async fn only_a_fresh_queued_submit_registers_sync() {
    let sw = served_sw_js().await;
    let calls: Vec<usize> = sw.match_indices("sync.register(").map(|(i, _)| i).collect();
    assert_eq!(
        calls.len(),
        1,
        "sync.register is called {} times",
        calls.len()
    );

    let start = sw
        .find("async function handleSubmitRequest(")
        .expect("sw.js defines handleSubmitRequest");
    let end = sw[start..]
        .find("\n}\n")
        .map(|i| start + i)
        .expect("handleSubmitRequest ends");
    assert!(
        (start..end).contains(&calls[0]),
        "the one sync.register is in handleSubmitRequest"
    );
}
