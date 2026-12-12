/// Handler for `GET /api/v1/options/{module}/{field}` (§6.3).
///
/// Resolves options for a `dynamic_select` field using a 3-tier fallback:
/// transport → cache → empty, in the order the TUI dropdown shows them
/// (`data::fetch_field_options`, which the TUI calls too). Exposes the
/// tier that served the result so the PWA can show "live" vs "cached" badges.
/// An empty source folder is a `transport` answer with no options. A field
/// in shelf order gets its notes read to sort them; the age hints the TUI
/// draws aren't sent. A field in recent order sorts by this host's
/// `recent_options.json`, as the TUI on this host does.
///
/// Cache strategy: per-request load+save rather than a global Mutex. This
/// works correctly for low-traffic LAN use but races on concurrent requests
/// (last-write-wins) and incurs per-request disk I/O.
/// TODO(step-d-or-later): move to Arc<tokio::sync::Mutex<Cache>> in AppState,
/// constructed once in `pour::server::run`. The options handler would lock,
/// call fetch_options, and persist on shutdown (or in a background task)
/// rather than on every request.
use axum::Json;
use axum::extract::{Path, State};
use axum::response::{IntoResponse, Response};
use serde::Serialize;

use super::super::{
    AppState,
    dto::{error_codes, error_response},
};
use crate::config::FieldType;
use crate::data::OptionsTier;
use crate::data::cache::Cache;

#[derive(Serialize)]
pub struct OptionsResponse {
    pub options: Vec<String>,
    pub source_path: String,
    pub tier: &'static str,
}

pub async fn handler(
    State(state): State<AppState>,
    Path((module_key, field_name)): Path<(String, String)>,
) -> Response {
    // Module lookup — 404 if unknown or mobile-invisible (same rule as config).
    let module = match state.config.modules.get(&module_key) {
        Some(m) if m.is_mobile_visible() => m,
        _ => {
            return error_response(
                axum::http::StatusCode::NOT_FOUND,
                error_codes::NOT_FOUND,
                "Unknown module.",
            );
        }
    };

    // Field lookup — 404 if unknown.
    let field = match module.fields.iter().find(|f| f.name == field_name) {
        Some(f) => f,
        None => {
            return error_response(
                axum::http::StatusCode::NOT_FOUND,
                error_codes::NOT_FOUND,
                "Unknown field.",
            );
        }
    };

    // 400 if not a dynamic_select.
    if field.field_type != FieldType::DynamicSelect {
        return error_response(
            axum::http::StatusCode::BAD_REQUEST,
            error_codes::VALIDATION_FAILED,
            "Field is not a dynamic_select.",
        );
    }

    // No source configured → empty tier.
    let source_path = match field.source.as_deref().filter(|s| !s.is_empty()) {
        Some(s) => s,
        None => {
            return Json(OptionsResponse {
                options: vec![],
                source_path: String::new(),
                tier: "empty",
            })
            .into_response();
        }
    };

    // 3-tier fetch with tier tracking. Per-request load+save (see the TODO
    // above); the cache is only written when the listing answered.
    let mut cache = Cache::load();
    let found = crate::data::fetch_field_options(
        &state.transport,
        &state.config,
        &module_key,
        field,
        source_path,
        &mut cache,
    )
    .await;
    if found.tier == OptionsTier::Transport {
        let _ = cache.save();
    }

    Json(OptionsResponse {
        options: found.options,
        source_path: source_path.to_string(),
        tier: found.tier.as_str(),
    })
    .into_response()
}
