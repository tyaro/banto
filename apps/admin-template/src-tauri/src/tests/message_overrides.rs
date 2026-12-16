//! Issue #1266 (ADR-0044 decision 6): the `message_overrides_*` commands,
//! the Tauri twins of `/api/message-overrides*` - the same floor and the same
//! audit rows, `origin` aside (conventions §1). The REST side is tested in
//! `admin-template-core`'s `rest/tests/message_overrides.rs`.
//!
//! Its own helpers only, and keys picked from the catalog: this file must
//! compile and pass in every `pnpm scaffold` preset.

use super::*;
// Named here too: a preset's import pruning of `lib.rs` must not matter.
use banto_core::ListParams;

/// An `AppState` whose session is a fresh account of `role`.
async fn state_as(role: Role) -> AppState {
    let state = app_state().await;
    let user = state
        .users
        .create_user("someone", "password123", "担当", role)
        .await
        .expect("create_user");
    state.set_session_for_test(Some(DesktopSession::Account(user)));
    state
}

/// A key that can be overridden and takes no placeholder.
fn plain_key(state: &AppState) -> String {
    let catalog = state.message_overrides.catalog();
    catalog
        .keys()
        .find(|key| {
            catalog.placeholders(key).unwrap().is_empty()
                && !admin_template_core::MESSAGE_OVERRIDE_EXCLUDED_PREFIXES
                    .iter()
                    .any(|prefix| key.starts_with(prefix))
        })
        .expect("a key without placeholders")
        .to_string()
}

fn entry(locale: &str, key: &str, text: &str) -> MessageOverrideInput {
    MessageOverrideInput {
        locale: locale.to_string(),
        key: key.to_string(),
        text: text.to_string(),
    }
}

/// `(action, result, entity_id, detail)` of the audit rows of
/// `resource: "message_overrides"`, oldest first.
async fn audit_rows(state: &AppState) -> Vec<(String, String, Option<String>, serde_json::Value)> {
    let mut rows = state
        .audit
        .list(ListParams::default())
        .await
        .expect("audit list")
        .rows;
    rows.retain(|row| row.resource == MESSAGE_OVERRIDES_RESOURCE);
    rows.sort_by_key(|row| row.id);
    rows.into_iter()
        .map(|row| {
            assert_eq!(row.origin, "tauri");
            assert_eq!(row.actor_username.as_deref(), Some("someone"));
            let detail = row
                .detail
                .as_deref()
                .map(|detail| serde_json::from_str(detail).unwrap())
                .unwrap_or(serde_json::Value::Null);
            (row.action, row.result, row.entity_id, detail)
        })
        .collect()
}

#[tokio::test]
async fn the_read_needs_no_session() {
    let state = app_state().await;
    let delivery = state.message_overrides.delivery().await.unwrap();
    assert_eq!(
        delivery.fingerprint,
        state.message_overrides.catalog().fingerprint()
    );
    assert!(delivery.overrides.is_empty());
    // The other four need one.
    let key = plain_key(&state);
    assert!(matches!(
        message_overrides_list_body(&state).await,
        Err(BantoError::Unauthorized)
    ));
    assert!(matches!(
        message_overrides_save_body(&state, &[entry("ja", &key, "x")], None, None).await,
        Err(BantoError::Unauthorized)
    ));
    assert!(matches!(
        message_overrides_reset_body(&state, "ja", &key).await,
        Err(BantoError::Unauthorized)
    ));
    assert!(matches!(
        message_overrides_reset_locale_body(&state, "ja").await,
        Err(BantoError::Unauthorized)
    ));
    // No session is not recorded (conventions §1).
    let rows = state.audit.list(ListParams::default()).await.unwrap().rows;
    assert!(rows
        .iter()
        .all(|row| row.resource != MESSAGE_OVERRIDES_RESOURCE));
}

#[tokio::test]
async fn editors_and_viewers_are_refused_and_recorded_as_denied() {
    for role in [Role::Editor, Role::Viewer] {
        let state = state_as(role).await;
        let key = plain_key(&state);
        assert!(matches!(
            message_overrides_list_body(&state).await,
            Err(BantoError::Forbidden)
        ));
        assert!(matches!(
            message_overrides_save_body(&state, &[entry("ja", &key, "x")], None, None).await,
            Err(BantoError::Forbidden)
        ));
        assert!(matches!(
            message_overrides_reset_body(&state, "ja", &key).await,
            Err(BantoError::Forbidden)
        ));
        assert!(matches!(
            message_overrides_reset_locale_body(&state, "ja").await,
            Err(BantoError::Forbidden)
        ));
        let rows = audit_rows(&state).await;
        assert_eq!(rows.len(), 4, "one denied row per refusal");
        assert!(rows
            .iter()
            .all(|(action, result, ..)| action == "denied" && result == "denied"));
        assert!(state
            .message_overrides
            .list()
            .await
            .unwrap()
            .rows
            .is_empty());
    }
}

#[tokio::test]
async fn an_admin_saves_lists_and_resets_with_the_audit_rows_of_rest() {
    let state = state_as(Role::Admin).await;
    let key = plain_key(&state);

    let saved = message_overrides_save_body(
        &state,
        &[entry("ja", &key, "上書き"), entry("en", &key, "Replaced")],
        Some(state.message_overrides.catalog().fingerprint()),
        None,
    )
    .await
    .expect("save");
    assert_eq!(saved, MessageOverridesSaved { saved: 2 });

    let delivery = state.message_overrides.delivery().await.unwrap();
    assert_eq!(delivery.overrides["ja"][&key], "上書き");
    let list = message_overrides_list_body(&state).await.expect("list");
    assert_eq!(list.rows.len(), 2);
    assert!(list.rows.iter().all(|row| row.updated_by == "someone"));

    // Nor does one from a screen of another version.
    let outdated = message_overrides_save_body(
        &state,
        &[entry("ja", &key, "書かれない")],
        Some(&"0".repeat(64)),
        None,
    )
    .await;
    assert!(matches!(outdated, Err(BantoError::Conflict { .. })));
    let delivery = state.message_overrides.delivery().await.unwrap();
    assert_eq!(delivery.overrides["ja"][&key], "上書き");

    // Nor one that means to replace another text than the stored one.
    let changed = message_overrides_save_body(
        &state,
        &[entry("ja", &key, "書かれない")],
        None,
        Some(&[None]),
    )
    .await;
    assert!(matches!(changed, Err(BantoError::Conflict { .. })));
    let delivery = state.message_overrides.delivery().await.unwrap();
    assert_eq!(delivery.overrides["ja"][&key], "上書き");

    // A refused save writes nothing and is not recorded.
    let refused = message_overrides_save_body(
        &state,
        &[
            entry("ja", &key, "書かれない"),
            entry("ja", "no.such.key.of.this.app", "x"),
        ],
        None,
        None,
    )
    .await;
    assert!(matches!(refused, Err(BantoError::Validation { .. })));

    let removed = message_overrides_reset_body(&state, "en", &key)
        .await
        .expect("reset");
    assert_eq!(removed, MessageOverridesRemoved { removed: 1 });
    let again = message_overrides_reset_body(&state, "en", &key)
        .await
        .expect("reset again");
    assert_eq!(again, MessageOverridesRemoved { removed: 0 });
    let removed = message_overrides_reset_locale_body(&state, "ja")
        .await
        .expect("reset locale");
    assert_eq!(removed, MessageOverridesRemoved { removed: 1 });
    assert!(state
        .message_overrides
        .delivery()
        .await
        .unwrap()
        .overrides
        .is_empty());

    let rows = audit_rows(&state).await;
    assert_eq!(
        rows,
        vec![
            (
                "update".to_string(),
                "ok".to_string(),
                None,
                serde_json::json!({
                    "count": 2,
                    "changes": [
                        { "field": format!("/en/{key}"), "before": null, "after": "Replaced" },
                        { "field": format!("/ja/{key}"), "before": null, "after": "上書き" },
                    ],
                }),
            ),
            (
                "delete".to_string(),
                "ok".to_string(),
                Some(format!("en/{key}")),
                serde_json::json!({
                    "count": 1,
                    "changes": [{ "field": format!("/en/{key}"), "before": "Replaced", "after": null }],
                }),
            ),
            (
                "delete".to_string(),
                "ok".to_string(),
                Some("ja".to_string()),
                serde_json::json!({
                    "count": 1,
                    "changes": [{ "field": format!("/ja/{key}"), "before": "上書き", "after": null }],
                }),
            ),
        ]
    );
}
