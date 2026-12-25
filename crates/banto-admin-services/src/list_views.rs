//! Shared saved views of a list (Issue #1312): the views everyone sees for one
//! resource. Stored in the global `settings` table under
//! `list.shared_views.<resource>` (no migration), and written only through
//! [`SettingsService::shared_views_set`] - the desktop's generic
//! `settings_set` refuses the prefix ([`SettingsService::is_shared_views_key`]).
//!
//! - **value**: the JSON the screen builds,
//!   `{"version":1,"views":[{id,label,sort,filters,search,pinned?}]}`. Only the
//!   envelope, `id` and `label` are checked here; the rest is stored as sent
//!   (the screen drops what does not apply to its columns). A save with no
//!   views removes the row.
//! - **revision**: SHA-256 of the stored value, so it needs no column of its
//!   own; `"0"` when there is no row. The same content has the same revision.
//! - **the check and the write are one decision**: the value read for the
//!   check is also the condition of the statement (`UPDATE` / `DELETE ...
//!   WHERE value = <old>`, `INSERT ... ON CONFLICT DO NOTHING`), so of two
//!   writers holding the same revision only one changes the row, on SQLite and
//!   PostgreSQL alike.
//!
//! **Who may read is not decided here** (conventions §2). The wiring lets every
//! session of `viewer` or above read every resource's views, including the
//! public-viewing grant; the view names and the values they filter by are then
//! visible to them. A derived app that limits who may read a resource must add
//! its own check to both GET paths.

use std::collections::HashSet;

use banto_core::{BantoError, FieldError};
use banto_storage::Db;
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::settings::SettingsService;

const KEY_PREFIX: &str = "list.shared_views.";
const MAX_RESOURCE_LEN: usize = 64;
/// Same limit as one UI setting value.
const MAX_VALUE_LEN: usize = 64 * 1024;
/// The screen's `SAVED_VIEW_LIMIT`.
const MAX_VIEWS: usize = 50;
const MAX_ID_LEN: usize = 128;
/// The screen's `VIEW_LABEL_MAX`. Counted in UTF-16 code units, as the save
/// dialog's `maxlength` counts.
const MAX_LABEL_LEN: usize = 60;
/// Names listed per kind of change in the audit detail.
const MAX_AUDIT_NAMES: usize = 10;
/// The revision that means "no row".
pub const SHARED_VIEWS_ABSENT_REVISION: &str = "0";
const MAX_IF_REVISION_LEN: usize = 64;
const CONFLICT_MESSAGE: &str = "共有ビューは別の画面で変更されています";

/// The shared views of one resource as both paths return them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SharedViews {
    pub value: Option<String>,
    pub revision: String,
}

impl SharedViews {
    fn of(value: Option<String>) -> Self {
        let revision = match &value {
            Some(value) => Sha256::digest(value.as_bytes())
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect(),
            None => SHARED_VIEWS_ABSENT_REVISION.to_string(),
        };
        Self { value, revision }
    }
}

/// The answer to a save: what is stored now, and the detail of the audit row
/// the wiring writes - `None` when the views did not change.
#[derive(Debug, Clone, PartialEq)]
pub struct SharedViewsSaved {
    pub current: SharedViews,
    pub audit_detail: Option<Value>,
}

fn invalid(field: &str, message: impl Into<String>) -> BantoError {
    BantoError::Validation {
        field_errors: vec![FieldError {
            field: field.to_string(),
            message: message.into(),
        }],
    }
}

fn settings_key(resource: &str) -> Result<String, BantoError> {
    let ok = !resource.is_empty()
        && resource.len() <= MAX_RESOURCE_LEN
        && resource
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'));
    if ok {
        Ok(format!("{KEY_PREFIX}{resource}"))
    } else {
        Err(invalid(
            "resource",
            format!(
                "リソース名は英数字・`_`・`-` のみ、1〜{MAX_RESOURCE_LEN}文字で指定してください"
            ),
        ))
    }
}

/// The checks of a value to be stored; returns its views.
fn validate_value(value: &str) -> Result<Vec<Value>, BantoError> {
    let bad = |message: String| invalid("value", message);
    if value.len() > MAX_VALUE_LEN {
        return Err(bad(format!(
            "値は{}KB以内で指定してください",
            MAX_VALUE_LEN / 1024
        )));
    }
    let parsed: Value =
        serde_json::from_str(value).map_err(|_| bad("値が JSON ではありません".to_string()))?;
    let views = match (parsed.get("version"), parsed.get("views")) {
        (Some(version), Some(Value::Array(views))) if version.as_u64() == Some(1) => views,
        _ => {
            return Err(bad(
                "値は version が 1 で views が配列のオブジェクトにしてください".to_string(),
            ))
        }
    };
    if views.len() > MAX_VIEWS {
        return Err(bad(format!("ビューは{MAX_VIEWS}件までです")));
    }
    let mut ids = HashSet::new();
    for view in views {
        let id = view.get("id").and_then(Value::as_str).unwrap_or_default();
        if id.is_empty() || id.encode_utf16().count() > MAX_ID_LEN {
            return Err(bad(format!(
                "ビューの id は1〜{MAX_ID_LEN}文字で指定してください"
            )));
        }
        if !ids.insert(id) {
            return Err(bad("ビューの id が重複しています".to_string()));
        }
        let label = view
            .get("label")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let length = label.trim().encode_utf16().count();
        if length == 0 || length > MAX_LABEL_LEN {
            return Err(bad(format!(
                "ビューの名前は1〜{MAX_LABEL_LEN}文字で指定してください"
            )));
        }
    }
    Ok(views.clone())
}

/// The views of a stored value, for the audit detail only: a row that cannot
/// be read as views counts as none.
fn stored_views(value: Option<&str>) -> Vec<Value> {
    value
        .and_then(|value| serde_json::from_str::<Value>(value).ok())
        .and_then(|parsed| parsed.get("views")?.as_array().cloned())
        .unwrap_or_default()
}

fn view_id(view: &Value) -> &str {
    view.get("id").and_then(Value::as_str).unwrap_or_default()
}

/// What an audit row says about a save: the number of views now, and the names
/// (never the filter values) of those added, removed and changed.
fn audit_detail(old: &[Value], new: &[Value]) -> Value {
    let find = |views: &[Value], id: &str| views.iter().find(|v| view_id(v) == id).cloned();
    let mut omitted = 0;
    let mut names = |views: Vec<&Value>| -> Vec<String> {
        omitted += views.len().saturating_sub(MAX_AUDIT_NAMES);
        views
            .into_iter()
            .take(MAX_AUDIT_NAMES)
            .map(|view| {
                let label = view.get("label").and_then(Value::as_str);
                label
                    .unwrap_or_default()
                    .chars()
                    .take(MAX_LABEL_LEN)
                    .collect()
            })
            .collect()
    };
    let added = names(
        new.iter()
            .filter(|v| find(old, view_id(v)).is_none())
            .collect(),
    );
    let removed = names(
        old.iter()
            .filter(|v| find(new, view_id(v)).is_none())
            .collect(),
    );
    let changed = names(
        new.iter()
            .filter(|v| find(old, view_id(v)).is_some_and(|before| before != **v))
            .collect(),
    );
    let mut detail = json!({
        "views": new.len(),
        "added": added,
        "removed": removed,
        "changed": changed,
    });
    if omitted > 0 {
        detail["omitted"] = json!(omitted);
    }
    detail
}

impl SettingsService {
    /// Does `key` belong to the shared views? The desktop's generic
    /// `settings_set` refuses these: a raw write would skip the checks and the
    /// revision condition of [`Self::shared_views_set`].
    pub fn is_shared_views_key(key: &str) -> bool {
        key.starts_with(KEY_PREFIX)
    }

    /// The shared views of `resource`; `value: None`, revision `"0"` when
    /// there are none.
    pub async fn shared_views_get(&self, resource: &str) -> Result<SharedViews, BantoError> {
        Ok(SharedViews::of(self.get(&settings_key(resource)?).await?))
    }

    /// Replace the shared views of `resource`, only while the stored value
    /// still has `if_revision`. Otherwise [`BantoError::Conflict`] whose
    /// `current` is `{ value, revision }` as it is now.
    pub async fn shared_views_set(
        &self,
        resource: &str,
        value: &str,
        if_revision: &str,
    ) -> Result<SharedViewsSaved, BantoError> {
        let key = settings_key(resource)?;
        if if_revision.is_empty() || if_revision.len() > MAX_IF_REVISION_LEN {
            return Err(invalid(
                "ifRevision",
                format!("ifRevision は1〜{MAX_IF_REVISION_LEN}文字で指定してください"),
            ));
        }
        let views = validate_value(value)?;

        let old = SharedViews::of(self.get(&key).await?);
        if old.revision != if_revision {
            return Err(conflict(old));
        }
        let new = (!views.is_empty()).then_some(value);
        if old.value.as_deref() == new {
            return Ok(SharedViewsSaved {
                current: old,
                audit_detail: None,
            });
        }
        if !self.swap_value(&key, old.value.as_deref(), new).await? {
            return Err(conflict(SharedViews::of(self.get(&key).await?)));
        }

        let before = stored_views(old.value.as_deref());
        Ok(SharedViewsSaved {
            current: SharedViews::of(new.map(str::to_string)),
            audit_detail: (before != views).then(|| audit_detail(&before, &views)),
        })
    }

    /// Change the row from `old` to `new` (`None` = no row) in one statement.
    /// `false` when it is no longer `old`. `old` and `new` differ.
    async fn swap_value(
        &self,
        key: &str,
        old: Option<&str>,
        new: Option<&str>,
    ) -> Result<bool, BantoError> {
        let dialect = self.db().dialect();
        let p = |n| dialect.placeholder(n);
        // The binds in the order of the placeholders.
        let (sql, binds) = match (old, new) {
            (None, Some(new)) => (
                format!(
                    "INSERT INTO settings (key, value) VALUES ({}, {}) \
                     ON CONFLICT(key) DO NOTHING",
                    p(1),
                    p(2)
                ),
                vec![key, new],
            ),
            (Some(old), Some(new)) => (
                format!(
                    "UPDATE settings SET value = {} WHERE key = {} AND value = {}",
                    p(1),
                    p(2),
                    p(3)
                ),
                vec![new, key, old],
            ),
            (Some(old), None) => (
                format!(
                    "DELETE FROM settings WHERE key = {} AND value = {}",
                    p(1),
                    p(2)
                ),
                vec![key, old],
            ),
            (None, None) => return Ok(true),
        };
        // AssertSqlSafe: only `dialect.placeholder(n)` is interpolated; every
        // value is bound.
        let rows = match self.db() {
            Db::Sqlite(pool) => {
                let mut query = sqlx::query(sqlx::AssertSqlSafe(sql));
                for bind in binds {
                    query = query.bind(bind);
                }
                query.execute(pool).await.map(|done| done.rows_affected())
            }
            #[cfg(feature = "postgres")]
            Db::Postgres(pool) => {
                let mut query = sqlx::query(sqlx::AssertSqlSafe(sql));
                for bind in binds {
                    query = query.bind(bind);
                }
                query.execute(pool).await.map(|done| done.rows_affected())
            }
        }
        .map_err(banto_storage::storage_error)?;
        Ok(rows == 1)
    }
}

fn conflict(current: SharedViews) -> BantoError {
    BantoError::Conflict {
        message: CONFLICT_MESSAGE.to_string(),
        current: serde_json::to_value(current).ok(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn service(path: &std::path::Path) -> SettingsService {
        let pool = sqlx::SqlitePool::connect_with(
            sqlx::sqlite::SqliteConnectOptions::new()
                .filename(path)
                .create_if_missing(true),
        )
        .await
        .unwrap();
        sqlx::query(
            "CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL)",
        )
        .execute(&pool)
        .await
        .unwrap();
        SettingsService::new(Db::Sqlite(pool))
    }

    fn value(views: &[(&str, &str)]) -> String {
        let views: Vec<Value> = views
            .iter()
            .map(|(id, label)| json!({ "id": id, "label": label, "search": "secret" }))
            .collect();
        json!({ "version": 1, "views": views }).to_string()
    }

    fn current_of(error: BantoError) -> Value {
        match error {
            BantoError::Conflict { current, .. } => current.unwrap(),
            other => panic!("expected a conflict, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn set_get_conflict_and_an_empty_list_removes_the_row() {
        let dir = tempfile::tempdir().unwrap();
        let svc = service(&dir.path().join("db")).await;
        let absent = svc.shared_views_get("items").await.unwrap();
        assert_eq!((absent.value, absent.revision.as_str()), (None, "0"));

        let first = value(&[("a", "A")]);
        let saved = svc.shared_views_set("items", &first, "0").await.unwrap();
        assert_eq!(saved.current.revision.len(), 64);
        assert_eq!(
            saved.audit_detail.unwrap(),
            json!({ "views": 1, "added": ["A"], "removed": [], "changed": [] })
        );
        assert_eq!(svc.shared_views_get("items").await.unwrap(), saved.current);

        let stale = svc
            .shared_views_set("items", &value(&[("b", "B")]), "0")
            .await
            .unwrap_err();
        assert_eq!(
            current_of(stale),
            json!({ "value": first, "revision": saved.current.revision })
        );

        // The same content again, and only a different spelling of it.
        let again = svc
            .shared_views_set("items", &first, &saved.current.revision)
            .await
            .unwrap();
        assert_eq!(again.current, saved.current);
        assert_eq!(again.audit_detail, None);
        let spaced = first.replacen('{', "{ ", 1);
        let spaced = svc
            .shared_views_set("items", &spaced, &saved.current.revision)
            .await
            .unwrap();
        assert_eq!(spaced.audit_detail, None);
        assert_ne!(spaced.current.revision, saved.current.revision);

        let second = svc
            .shared_views_set(
                "items",
                &value(&[("a", "A2"), ("b", "B")]),
                &spaced.current.revision,
            )
            .await
            .unwrap();
        assert_eq!(
            second.audit_detail.unwrap(),
            json!({ "views": 2, "added": ["B"], "removed": [], "changed": ["A2"] })
        );

        let emptied = svc
            .shared_views_set("items", &value(&[]), &second.current.revision)
            .await
            .unwrap();
        assert_eq!(emptied.current.revision, "0");
        assert_eq!(
            emptied.audit_detail.unwrap(),
            json!({ "views": 0, "added": [], "removed": ["A2", "B"], "changed": [] })
        );
        assert_eq!(svc.get("list.shared_views.items").await.unwrap(), None);
        let nothing = svc
            .shared_views_set("items", &value(&[]), "0")
            .await
            .unwrap();
        assert_eq!(nothing.audit_detail, None);
    }

    #[tokio::test]
    async fn refuses_bad_names_and_values() {
        let dir = tempfile::tempdir().unwrap();
        let svc = service(&dir.path().join("db")).await;
        let field = |error: BantoError| match error {
            BantoError::Validation { field_errors } => field_errors[0].field.clone(),
            other => panic!("expected validation, got {other:?}"),
        };
        for resource in ["", "a.b", "a/b", "あ", &"x".repeat(65)] {
            let got = svc.shared_views_get(resource).await.unwrap_err();
            assert_eq!(field(got), "resource", "{resource}");
        }
        let too_many: Vec<String> = (0..51).map(|n| n.to_string()).collect();
        let too_many: Vec<(&str, &str)> = too_many.iter().map(|id| (id.as_str(), "L")).collect();
        for bad in [
            "not json".to_string(),
            "[]".to_string(),
            r#"{"version":2,"views":[]}"#.to_string(),
            r#"{"version":1,"views":{}}"#.to_string(),
            r#"{"version":1,"views":[1]}"#.to_string(),
            value(&[("", "A")]),
            value(&[(&"i".repeat(129), "A")]),
            value(&[("a", "A"), ("a", "B")]),
            value(&[("a", "  ")]),
            value(&[("a", &"あ".repeat(61))]),
            // 31 characters outside the BMP are 62 UTF-16 code units.
            value(&[("a", &"𠮷".repeat(31))]),
            value(&too_many),
            format!(
                r#"{{"version":1,"views":[],"pad":"{}"}}"#,
                "x".repeat(MAX_VALUE_LEN)
            ),
        ] {
            let got = svc.shared_views_set("items", &bad, "0").await.unwrap_err();
            assert_eq!(field(got), "value", "{}", &bad[..bad.len().min(80)]);
        }
        let ok = value(&[("a", &format!("  {}  ", "あ".repeat(60)))]);
        let long_name = "x".repeat(64);
        svc.shared_views_set(&long_name, &ok, "0").await.unwrap();
        assert_eq!(
            field(svc.shared_views_set("items", &ok, "").await.unwrap_err()),
            "ifRevision"
        );
    }

    /// Two services with their own pools, the same revision: one write wins.
    #[tokio::test]
    async fn only_one_of_two_writers_with_the_same_revision_succeeds() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("db");
        let (a, b) = (service(&path).await, service(&path).await);
        let mut revision = "0".to_string();
        for round in 0..20 {
            let (va, vb) = (
                value(&[("a", &format!("a{round}"))]),
                value(&[("b", &format!("b{round}"))]),
            );
            let (ra, rb) = tokio::join!(
                a.shared_views_set("items", &va, &revision),
                b.shared_views_set("items", &vb, &revision),
            );
            let (won, lost) = match (ra, rb) {
                (Ok(won), Err(lost)) | (Err(lost), Ok(won)) => (won, lost),
                other => panic!("round {round}: {other:?}"),
            };
            assert_eq!(current_of(lost)["revision"], won.current.revision);
            revision = won.current.revision;
        }
    }
}
