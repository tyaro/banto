//! `BantoError` -> HTTP response mapping (spec §10, §11.1).
//!
//! Generic and app-agnostic: any resource's service layer returns
//! `Result<T, BantoError>`, and REST handlers (defined in app crates such as
//! `admin-template-core::rest`) can `?`-propagate straight into an
//! `ApiError`, matching the pattern already used by Tauri command handlers.

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use banto_core::{BantoError, ErrorBody};

/// Wraps a [`BantoError`] so it can be returned directly from an axum
/// handler (`Result<Json<T>, ApiError>`); the `?` operator on a
/// `Result<_, BantoError>` converts automatically via [`From`].
pub struct ApiError(pub BantoError);

impl From<BantoError> for ApiError {
    fn from(err: BantoError) -> Self {
        ApiError(err)
    }
}

fn status_for(err: &BantoError) -> StatusCode {
    match err {
        BantoError::NotFound { .. } => StatusCode::NOT_FOUND,
        BantoError::Validation { .. } => StatusCode::UNPROCESSABLE_ENTITY,
        BantoError::BadRequest(_) => StatusCode::BAD_REQUEST,
        BantoError::Unauthorized => StatusCode::UNAUTHORIZED,
        BantoError::Forbidden => StatusCode::FORBIDDEN,
        BantoError::Conflict { .. } => StatusCode::CONFLICT,
        BantoError::Storage(_) => StatusCode::INTERNAL_SERVER_ERROR,
        BantoError::Other(_) => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

impl IntoResponse for ApiError {
    /// The body is `banto_core::ErrorBody`, made once here. For a `Storage`
    /// that conversion writes the error's text to stderr with a correlation
    /// id and sends a fixed sentence with the same id (Issue #1328) - a
    /// handler does not log the error itself (one failure, one line).
    fn into_response(self) -> Response {
        let status = status_for(&self.0);
        let body = ErrorBody::from(&self.0);
        (status, Json(body)).into_response()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use banto_core::FieldError;

    #[test]
    fn status_codes_match_error_kinds() {
        assert_eq!(
            status_for(&BantoError::NotFound {
                resource: "items".to_string(),
                id: "1".to_string()
            }),
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            status_for(&BantoError::Validation {
                field_errors: vec![FieldError {
                    field: "name".to_string(),
                    message: "required".to_string()
                }]
            }),
            StatusCode::UNPROCESSABLE_ENTITY
        );
        assert_eq!(
            status_for(&BantoError::BadRequest("unknown filter field".to_string())),
            StatusCode::BAD_REQUEST
        );
        assert_eq!(
            status_for(&BantoError::Unauthorized),
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(status_for(&BantoError::Forbidden), StatusCode::FORBIDDEN);
        assert_eq!(
            status_for(&BantoError::Conflict {
                message: "changed".to_string(),
                current: None,
            }),
            StatusCode::CONFLICT
        );
        assert_eq!(
            status_for(&BantoError::Storage("boom".to_string())),
            StatusCode::INTERNAL_SERVER_ERROR
        );
        assert_eq!(
            status_for(&BantoError::Other("boom".to_string())),
            StatusCode::INTERNAL_SERVER_ERROR
        );
    }

    async fn body_of(err: BantoError) -> (StatusCode, serde_json::Value) {
        let response = ApiError(err).into_response();
        let status = response.status();
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        (status, serde_json::from_slice(&bytes).unwrap())
    }

    /// Issue #1328: a 500 for a database error does not carry the database's
    /// text; the text is in the record, under the id the body carries.
    #[tokio::test]
    async fn a_storage_500_carries_an_id_and_not_the_database_text() {
        let capture = banto_core::error::InternalRecordCapture::start();
        let (status, body) = body_of(BantoError::Storage(
            "error returned from database: UNIQUE constraint failed: users.username (code 2067)"
                .to_string(),
        ))
        .await;
        let lines = capture.lines();

        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(body["kind"], "storage");
        let message = body["message"].as_str().unwrap();
        assert!(!message.contains("users"), "{message}");
        assert!(!message.contains("UNIQUE"), "{message}");
        let id = message
            .strip_prefix("internal error (id: ")
            .and_then(|rest| rest.strip_suffix(')'))
            .unwrap_or_else(|| panic!("not the fixed sentence: {message}"));
        assert_eq!(id.len(), 8);

        assert_eq!(lines.len(), 1, "one failure, one line: {lines:?}");
        assert!(lines[0].contains(&format!("id={id}: ")), "{lines:?}");
        assert!(
            lines[0].contains("UNIQUE constraint failed: users.username (code 2067)"),
            "{lines:?}"
        );
    }

    /// A connection URL in a storage error never reaches the record with its
    /// credentials (and never reaches the body at all).
    #[tokio::test]
    async fn url_credentials_are_in_neither_the_body_nor_the_record() {
        let capture = banto_core::error::InternalRecordCapture::start();
        let (_, body) = body_of(BantoError::Storage(
            "pool timed out connecting to postgres://app:hunter2@db.internal/banto".to_string(),
        ))
        .await;
        let lines = capture.lines();
        assert!(!body.to_string().contains("hunter2"));
        assert!(!body.to_string().contains("db.internal"));
        assert_eq!(lines.len(), 1);
        assert!(!lines[0].contains("hunter2"), "{lines:?}");
        assert!(
            lines[0].contains("postgres://***@db.internal/banto"),
            "{lines:?}"
        );
    }

    /// A sentence written for the user (a refusal and what to do) still
    /// arrives as written, and leaves no record.
    #[tokio::test]
    async fn an_other_500_keeps_its_sentence() {
        let capture = banto_core::error::InternalRecordCapture::start();
        let (status, body) = body_of(BantoError::Other(
            "最後の管理者を降格・削除することはできません".to_string(),
        ))
        .await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(
            body,
            serde_json::json!({
                "kind": "other",
                "message": "最後の管理者を降格・削除することはできません",
            })
        );
        assert!(capture.lines().is_empty());
    }
}
