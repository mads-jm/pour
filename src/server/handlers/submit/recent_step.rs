/// Step 6 — Recent picks (option-archive spec §8.2, best-effort).
///
/// Runs only after the main write landed. For each visible
/// `order = "recent"` field with a non-empty value:
///
/// - A `static_select` records its value when it is one of the field's
///   config `options`, and its entry is pruned against those options.
/// - A `dynamic_select` records the note the autocreate step created for it,
///   under that note's file stem, or else the submitted value, unless the
///   autocreate step linked it as a use once (an `option_archived` warning
///   for the field). Its entry isn't pruned: submit lists the source only
///   for autocreate.
///
/// Every pick gets `ctx.now_utc`, the resolved `captured_at`. A failed write
/// of `recent_options.json` is logged and nothing else: the 201 and its
/// warnings are what they would have been.
use super::SubmitContext;
use crate::config::{FieldOrder, FieldType};
use crate::data::recent_options::{RecentPick, note_stem, recent_key, record_recent};
use crate::server::AppState;

/// Record the submit's recent picks.
pub(super) fn run(ctx: &SubmitContext, state: &AppState) {
    let Some(module) = state.config.modules.get(&ctx.module_key) else {
        return;
    };

    let mut picks = Vec::new();
    for field in &module.fields {
        if state.config.field_order(field) != FieldOrder::Recent
            || !ctx.visible_names.contains(&field.name)
        {
            continue;
        }
        let Some(value) = ctx
            .field_values
            .get(&field.name)
            .map(|v| v.trim())
            .filter(|v| !v.is_empty())
        else {
            continue;
        };

        let pick = match field.field_type {
            FieldType::StaticSelect => {
                let options = field.options.clone().unwrap_or_default();
                options.iter().any(|o| o == value).then(|| RecentPick {
                    key: recent_key(&ctx.module_key, &field.name),
                    name: value.to_string(),
                    keep: Some(options.clone()),
                })
            }
            FieldType::DynamicSelect if !used_once(ctx, &field.name) => {
                let created = ctx
                    .auto_created
                    .iter()
                    .find(|c| c.field == field.name)
                    .map(|c| note_stem(&c.vault_path).to_string());
                Some(RecentPick {
                    key: recent_key(&ctx.module_key, &field.name),
                    name: created.unwrap_or_else(|| value.to_string()),
                    keep: None,
                })
            }
            _ => None,
        };
        picks.extend(pick);
    }

    if let Err(e) = record_recent(&picks, ctx.now_utc) {
        // No field value here (API contract §14): the module and the error.
        tracing::warn!(
            module = %ctx.module_key,
            error = %e,
            "recent options not recorded"
        );
    }
}

/// Whether the autocreate step linked `field`'s value as a use once.
fn used_once(ctx: &SubmitContext, field: &str) -> bool {
    ctx.warnings
        .iter()
        .any(|w| w.code == "option_archived" && w.field.as_deref() == Some(field))
}
