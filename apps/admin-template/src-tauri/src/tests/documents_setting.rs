//! Issue #1071 second half: the settings screen's documents folder
//! (`src/documents_setting.rs`). Admin only, a folder that does not exist is
//! refused and not stored, and the audit entry names the key, never the path.

use super::*;
use crate::documents_setting::{get, set};
use crate::local_documents::DOCUMENTS_DIR_KEY;

/// An `AppState` whose session is a fresh account of `role` (its own helper,
/// like `tests/local_documents.rs`: this file must compile in every preset).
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

#[tokio::test]
async fn an_existing_absolute_folder_is_stored_trimmed_and_read_back() {
    let state = state_as(Role::Admin).await;
    let tmp = tempfile::tempdir().expect("tempdir");
    let dir = tmp.path().to_string_lossy().into_owned();

    let saved = set(&state, &format!("  {dir}  ")).await.expect("set");
    assert_eq!((saved.result, saved.dir.as_str()), ("saved", dir.as_str()));
    assert_eq!(
        state.settings.get(DOCUMENTS_DIR_KEY).await.unwrap(),
        Some(dir.clone())
    );
    assert_eq!(get(&state).await.unwrap(), dir);
}

#[tokio::test]
async fn a_blank_value_turns_the_feature_off() {
    let state = state_as(Role::Admin).await;
    let tmp = tempfile::tempdir().expect("tempdir");
    set(&state, &tmp.path().to_string_lossy())
        .await
        .expect("set");

    let saved = set(&state, "   ").await.expect("set blank");
    assert_eq!((saved.result, saved.dir.as_str()), ("saved", ""));
    assert_eq!(get(&state).await.unwrap(), "");
}

#[tokio::test]
async fn a_relative_or_missing_folder_or_a_file_is_refused_and_not_stored() {
    let state = state_as(Role::Admin).await;
    let tmp = tempfile::tempdir().expect("tempdir");
    let file = tmp.path().join("a.pdf");
    std::fs::write(&file, b"%PDF-1.7\n").unwrap();
    let kept = tmp.path().to_string_lossy().into_owned();
    set(&state, &kept).await.expect("set");

    let cases = [
        ("docs".to_string(), "not-absolute"),
        ("..".to_string(), "not-absolute"),
        (
            tmp.path().join("no-such").to_string_lossy().into_owned(),
            "root-unavailable",
        ),
        (file.to_string_lossy().into_owned(), "root-unavailable"),
    ];
    for (value, code) in cases {
        let answer = set(&state, &value).await.expect("a refusal is an answer");
        assert_eq!((answer.result, answer.dir.as_str()), (code, ""), "{value}");
        // The earlier folder is still the stored one.
        assert_eq!(get(&state).await.unwrap(), kept, "{value}");
    }
}

#[tokio::test]
async fn only_an_admin_reads_or_writes_it() {
    for role in [Role::Editor, Role::Viewer] {
        let state = state_as(role).await;
        let tmp = tempfile::tempdir().expect("tempdir");
        let dir = tmp.path().to_string_lossy().into_owned();
        assert!(matches!(
            set(&state, &dir).await,
            Err(BantoError::Forbidden)
        ));
        assert!(matches!(get(&state).await, Err(BantoError::Forbidden)));
        assert_eq!(state.settings.get(DOCUMENTS_DIR_KEY).await.unwrap(), None);
    }
}

#[tokio::test]
async fn without_a_session_it_is_unauthorized() {
    let state = app_state().await;
    state.set_session_for_test(None);
    assert!(matches!(
        set(&state, "").await,
        Err(BantoError::Unauthorized)
    ));
    assert!(matches!(get(&state).await, Err(BantoError::Unauthorized)));
}

#[tokio::test]
async fn saving_is_audited_with_the_key_and_never_the_path() {
    let state = state_as(Role::Admin).await;
    let tmp = tempfile::tempdir().expect("tempdir");
    let dir = tmp.path().to_string_lossy().into_owned();
    set(&state, &dir).await.expect("set");
    // A refusal writes nothing, so it adds no entry.
    set(&state, "relative").await.expect("refusal");

    let audit = state
        .audit
        .list(ListParams::default())
        .await
        .expect("audit list");
    let entries: Vec<_> = audit
        .rows
        .iter()
        .filter(|r| r.action == "settings_change" && r.resource == "settings")
        .collect();
    assert_eq!(entries.len(), 1, "{:?}", audit.rows);
    let entry = entries[0];
    assert_eq!(entry.origin, "tauri");
    assert_eq!(entry.result, "ok");
    let detail = entry.detail.as_deref().expect("detail present");
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(detail).unwrap(),
        serde_json::json!({ "key": "documents.dir" })
    );
    assert!(!detail.contains(&dir));
}
