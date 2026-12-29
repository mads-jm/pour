//! The served PWA handles `409 note_exists` (#67): sw.js drops a queued
//! capture that drains into it and tells the page, and the page shows a notice
//! that stays until tapped. There is no JS runner, so this checks that the
//! pieces that have to agree across files are there in what `pour serve`
//! sends. The behavior itself was checked by hand (see the cycle's notes).

use axum::Router;
use axum::body::to_bytes;
use axum::http::{Request, StatusCode};
use axum::routing::get;
use tower::ServiceExt as _;

use pour::server::{app_js_handler, index_handler, styles_css_handler, sw_js_handler};

async fn served(path: &str) -> String {
    let router: Router = Router::new()
        .route("/", get(index_handler))
        .route("/app.js", get(app_js_handler))
        .route("/styles.css", get(styles_css_handler))
        .route("/sw.js", get(sw_js_handler));
    let request = Request::builder()
        .uri(path)
        .body(axum::body::Body::empty())
        .unwrap();
    let response = router.oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK, "{path}");
    let bytes = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
    String::from_utf8(bytes.to_vec()).unwrap()
}

fn names(body: &str, word: &str) -> bool {
    body.contains(&format!("'{word}'")) || body.contains(&format!("\"{word}\""))
}

/// sw.js tells the two 409s apart by code, and posts a message type app.js
/// handles. Renaming either side would leave the record gone with no notice.
#[tokio::test]
async fn sw_js_and_app_js_share_the_note_exists_message() {
    let sw = served("/sw.js").await;
    assert!(
        names(&sw, "note_exists"),
        "sw.js must match the note_exists code"
    );
    for (path, body) in [("/sw.js", &sw), ("/app.js", &served("/app.js").await)] {
        assert!(
            names(body, "DRAIN_NOTE_EXISTS"),
            "{path} must name the DRAIN_NOTE_EXISTS message"
        );
    }
}

/// The notice needs its container in the page and its styles in the sheet.
#[tokio::test]
async fn the_notice_has_its_container_and_styles() {
    let app = served("/app.js").await;
    assert!(app.contains("getElementById(\"notices\")"), "app.js");
    assert!(served("/").await.contains("id=\"notices\""), "index.html");
    let css = served("/styles.css").await;
    assert!(
        css.contains(".notices {") && css.contains(".notice {"),
        "styles.css"
    );
}
