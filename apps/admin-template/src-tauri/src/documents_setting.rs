//! The settings screen's field for the documents folder (Issue #1071 second
//! half, ADR-0040, docs/recipes/open-local-pdf.md): two admin-only commands
//! around the setting `documents.dir` that `local_documents` reads on every
//! request.
//!
//! - `documents_dir_get` reads it (blank = the feature is off).
//! - `documents_dir_set` stores it. A value that is not an absolute path to
//!   an existing folder is refused with a code in `result` (the text per code
//!   is the frontend's, conventions §13) and nothing is written; a blank
//!   value is stored as "off". It is the same write `settings_set` does -
//!   the same role, the same `settings_change` audit entry with the KEY only
//!   (never the path) - with the folder check the raw command cannot make.
//!
//! Desktop only, like `settings_set`: no REST route writes `settings`, so a
//! LAN client cannot move the folder. The check here is for the admin's
//! benefit (a typo is told at once); every open checks the folder again.

use admin_template_core::users::Role;
use banto_core::local_document::{
    check_document_root, document_root_from_setting, LocalDocumentError,
};
use banto_core::BantoError;
use serde::Serialize;
use std::path::PathBuf;

use super::{record_ok, require_role, AppState};
use crate::local_documents::DOCUMENTS_DIR_KEY;

/// The audit resource, the same as `settings_set`'s.
const RESOURCE: &str = "settings";

/// The answer of `documents_dir_set`: `"saved"` (`dir` is what is stored,
/// blank = off) or a refusal code - `"not-absolute"` / `"root-unavailable"`
/// (`dir` is empty then).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DocumentsDirSetResult {
    pub(crate) result: &'static str,
    pub(crate) dir: String,
}

/// Admin only: the stored folder, trimmed ("" = off).
pub(crate) async fn get(state: &AppState) -> Result<String, BantoError> {
    require_role(state, Role::Admin, RESOURCE).await?;
    let stored = state.settings.get(DOCUMENTS_DIR_KEY).await?;
    Ok(document_root_from_setting(stored.as_deref())
        .map(|root| root.to_string_lossy().into_owned())
        .unwrap_or_default())
}

/// Admin only: check `dir`, then store it. See the module comment.
pub(crate) async fn set(state: &AppState, dir: &str) -> Result<DocumentsDirSetResult, BantoError> {
    let actor = require_role(state, Role::Admin, RESOURCE).await?;
    let trimmed = dir.trim().to_string();
    if !trimmed.is_empty() {
        let root = PathBuf::from(&trimmed);
        if !root.is_absolute() {
            return Ok(refused("not-absolute"));
        }
        let checked = tokio::task::spawn_blocking(move || check_document_root(&root))
            .await
            .unwrap_or(Err(LocalDocumentError::RootUnavailable));
        if checked.is_err() {
            return Ok(refused("root-unavailable"));
        }
    }
    state.settings.set(DOCUMENTS_DIR_KEY, &trimmed).await?;
    // Only the KEY, like `settings_set`: the value is a path of this machine.
    record_ok(
        &state.audit,
        &actor,
        "settings_change",
        RESOURCE,
        None,
        Some(serde_json::json!({ "key": DOCUMENTS_DIR_KEY })),
    )
    .await;
    Ok(DocumentsDirSetResult {
        result: "saved",
        dir: trimmed,
    })
}

fn refused(code: &'static str) -> DocumentsDirSetResult {
    DocumentsDirSetResult {
        result: code,
        dir: String::new(),
    }
}
