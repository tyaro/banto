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

/// `(action, result, entity_id, detail)` of the audit rows of
/// `resource: "message_languages"`, oldest first.
async fn language_audit_rows(
    state: &AppState,
) -> Vec<(String, String, Option<String>, serde_json::Value)> {
    let mut rows = state
        .audit
        .list(ListParams::default())
        .await
        .expect("audit list")
        .rows;
    rows.retain(|row| row.resource == MESSAGE_LANGUAGES_RESOURCE);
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

fn settings(name: &str, published: bool) -> MessageLanguageSettings {
    MessageLanguageSettings {
        name: name.to_string(),
        fallback_locale: "en".to_string(),
        published,
    }
}

#[tokio::test]
async fn the_language_commands_need_an_admin_and_a_denial_is_recorded_on_message_languages() {
    // No session: Unauthorized, not recorded.
    let state = app_state().await;
    assert!(matches!(
        message_languages_list_body(&state).await,
        Err(BantoError::Unauthorized)
    ));
    assert!(matches!(
        message_languages_add_body(&state, "fr", "Français", "en").await,
        Err(BantoError::Unauthorized)
    ));
    assert!(language_audit_rows_any(&state).await.is_empty());

    for role in [Role::Editor, Role::Viewer] {
        let state = state_as(role).await;
        assert!(matches!(
            message_languages_list_body(&state).await,
            Err(BantoError::Forbidden)
        ));
        assert!(matches!(
            message_languages_add_body(&state, "fr", "Français", "en").await,
            Err(BantoError::Forbidden)
        ));
        assert!(matches!(
            message_languages_update_body(&state, "fr", "r", &settings("x", true)).await,
            Err(BantoError::Forbidden)
        ));
        assert!(matches!(
            message_languages_remove_body(&state, "fr", Some("r"), Some("t")).await,
            Err(BantoError::Forbidden)
        ));
        let rows = language_audit_rows(&state).await;
        assert_eq!(rows.len(), 4, "one denied row per refusal");
        assert!(rows
            .iter()
            .all(|(action, result, ..)| action == "denied" && result == "denied"));
        assert!(state
            .message_overrides
            .list_languages()
            .await
            .unwrap()
            .is_empty());
    }
}

async fn language_audit_rows_any(state: &AppState) -> Vec<String> {
    state
        .audit
        .list(ListParams::default())
        .await
        .unwrap()
        .rows
        .into_iter()
        .filter(|row| row.resource == MESSAGE_LANGUAGES_RESOURCE)
        .map(|row| row.action)
        .collect()
}

#[tokio::test]
async fn an_admin_adds_updates_and_removes_a_language_with_the_audit_rows_of_rest() {
    let state = state_as(Role::Admin).await;
    let key = plain_key(&state);

    let added = message_languages_add_body(&state, "fr-ca", "Français", "en")
        .await
        .expect("add");
    assert_eq!(added.code, "fr-CA");
    assert!(!added.published);
    assert_eq!(added.updated_by, "someone");
    // Not published: not served.
    let served = state
        .message_overrides
        .delivery_with_languages()
        .await
        .unwrap();
    assert_eq!(served.languages, Some(vec![]));

    let updated = message_languages_update_body(
        &state,
        "fr-CA",
        &added.revision,
        &settings("Canadien", true),
    )
    .await
    .expect("update");
    assert_eq!(updated.name, "Canadien");
    let served = state
        .message_overrides
        .delivery_with_languages()
        .await
        .unwrap();
    assert_eq!(served.languages.as_ref().map(Vec::len), Some(1));

    // An update that changes nothing is written too.
    let same = message_languages_update_body(
        &state,
        "fr-CA",
        &updated.revision,
        &settings("Canadien", true),
    )
    .await
    .expect("update, nothing changed");
    assert_ne!(same.revision, updated.revision);

    // An old revision: a conflict, nothing changed, no audit row.
    let conflict =
        message_languages_update_body(&state, "fr-CA", &added.revision, &settings("Autre", false))
            .await;
    assert!(matches!(conflict, Err(BantoError::Conflict { .. })));
    let rows = message_overrides_list_body(&state).await.expect("rows");
    assert!(rows.texts_revisions.is_empty());
    // No texts: the empty string, which the table does not carry.
    let no_texts = String::new();
    let conflict =
        message_languages_remove_body(&state, "fr-CA", Some(&added.revision), Some(&no_texts))
            .await;
    assert!(matches!(conflict, Err(BantoError::Conflict { .. })));
    // No revision, or no texts revision: refused, nothing removed.
    for (revision, texts) in [
        (None, None),
        (None, Some(no_texts.as_str())),
        (Some(same.revision.as_str()), None),
    ] {
        assert!(matches!(
            message_languages_remove_body(&state, "fr-CA", revision, texts).await,
            Err(BantoError::BadRequest(_))
        ));
    }
    let listed = message_languages_list_body(&state).await.expect("list");
    assert_eq!(listed.languages.len(), 1);

    // A text saved after the removal was confirmed: a conflict, nothing
    // removed, no audit row.
    message_overrides_save_body(&state, &[entry("fr-CA", &key, "texte")], None, None)
        .await
        .expect("save a text");
    let conflict =
        message_languages_remove_body(&state, "fr-CA", Some(&same.revision), Some(&no_texts)).await;
    assert!(matches!(conflict, Err(BantoError::Conflict { .. })));
    let rows = message_overrides_list_body(&state).await.expect("rows");
    assert_eq!(rows.texts_revisions.len(), 1);
    // Confirmed with that text: it goes with the language.
    let removed = message_languages_remove_body(
        &state,
        "fr-CA",
        Some(&same.revision),
        Some(&rows.texts_revisions["fr-CA"]),
    )
    .await
    .expect("remove");
    assert_eq!(removed, MessageOverridesRemoved { removed: 1 });

    let rows = language_audit_rows(&state).await;
    assert_eq!(
        rows.iter()
            .map(|(action, result, entity_id, _)| (
                action.as_str(),
                result.as_str(),
                entity_id.as_deref()
            ))
            .collect::<Vec<_>>(),
        [
            ("create", "ok", Some("fr-CA")),
            ("update", "ok", Some("fr-CA")),
            ("update", "ok", Some("fr-CA")),
            ("delete", "ok", Some("fr-CA")),
        ]
    );
    // The same details as REST's.
    assert_eq!(
        rows[0].3,
        serde_json::json!({ "changes": [
            { "field": "/fallbackLocale", "before": null, "after": "en" },
            { "field": "/name", "before": null, "after": "Français" },
            { "field": "/published", "before": null, "after": false },
        ] })
    );
    assert_eq!(
        rows[1].3,
        serde_json::json!({ "changes": [
            { "field": "/name", "before": "Français", "after": "Canadien" },
            { "field": "/published", "before": false, "after": true },
        ] })
    );
    assert_eq!(rows[2].3, serde_json::json!({ "changes": [] }));
    assert_eq!(rows[3].3["removedOverrides"], 1);
}
