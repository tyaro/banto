use super::*;
use banto_admin_services::backup::pg_jobs::{Operation, Phase, Status};

/// Called only after the admin guard. Keep the actor at admission even
/// when the session or the listener disappears while pg_dump runs.
pub fn start_postgres_backup(
    backup: &BackupService,
    audit: &AuditLogService,
    actor: AuditActor,
    origin: &'static str,
) -> Result<Operation, banto_core::BantoError> {
    let job = backup.reserve_postgres_backup()?;
    let id = job.id();
    let audit = audit.clone();
    let backup = backup.clone();
    let operation = Operation {
        id: id.clone(),
        phase: Phase::Preparing,
    };
    tokio::spawn(async move {
        let result = job.run().await;
        let confirmed = match result {
            Ok((size, count)) => {
                audit
                    .record_confirmed(AuditEntry::by(
                        Some(&actor),
                        origin,
                        "backup",
                        "backups",
                        Some(&format!("{id}.dump")),
                        Some(json!({"operationId":id,"sizeBytes":size,"attachmentCount":count})),
                        "ok",
                    ))
                    .await
            }
            Err(_) => {
                audit
                    .record_confirmed(AuditEntry::by(
                        Some(&actor),
                        origin,
                        "backup",
                        "backups",
                        None,
                        Some(json!({"operationId":id,"error":"postgresBackupFailed"})),
                        "failed",
                    ))
                    .await
            }
        };
        if confirmed {
            job.finish_with(result.is_ok(), async {
                if let Some(plan) = backup.postgres_retention_plan(&id).await {
                    apply_retention(&backup, &audit, &actor, origin, &id, plan).await;
                }
            })
            .await;
        } else {
            job.audit_unconfirmed();
        }
    });
    Ok(operation)
}

/// Create a SQLite backup, record it, then delete the older ones the
/// configured number does not keep (Issue #1331). Called only after the admin
/// guard, by the REST route and the desktop command alike. Only a backup that
/// could not be created is an error.
pub async fn create_backup(
    backup: &BackupService,
    audit: &AuditLogService,
    actor: &AuditActor,
    origin: &str,
) -> Result<BackupInfo, banto_core::BantoError> {
    let _one_at_a_time = backup.lock_retention().await;
    let info = match backup.create().await {
        Ok(info) => info,
        Err(err) => {
            // Issue #1162: a run that failed (an attachment file missing or
            // not matching its row, among others) leaves no backup behind;
            // the audit log is where it is kept.
            record_failed_as(
                audit,
                actor,
                origin,
                "backup",
                "backups",
                None,
                Some(json!({ "error": err.to_string() })),
            )
            .await;
            return Err(err);
        }
    };
    record_write_as(
        audit,
        Some(actor),
        origin,
        "backup",
        "backups",
        Some(&info.file_name),
        Some(json!({ "sizeBytes": info.size_bytes })),
    )
    .await;
    if let Some(plan) = backup.retention_plan(&info.file_name).await {
        apply_retention(backup, audit, actor, origin, &info.file_name, plan).await;
    }
    Ok(info)
}

/// Delete what `plan` names, one at a time, and record each as a delete by the
/// one who created `created`. A target that is gone or became another file is
/// left alone; one that cannot be deleted is recorded and the rest go on.
async fn apply_retention(
    backup: &BackupService,
    audit: &AuditLogService,
    actor: &AuditActor,
    origin: &str,
    created: &str,
    plan: RetentionPlan,
) {
    use banto_core::BantoError;
    let keep = plan.keep;
    for target in plan.targets {
        // Gone meanwhile (deleted by hand or by another process): the count
        // the plan was made with no longer holds.
        if !backup.is_backup_there(created).await || backup.postgres_backups_stopping() {
            return;
        }
        let (result, entity_id) = match &target.version {
            Some(version) => (
                backup.delete(&target.name, version).await,
                target.name.clone(),
            ),
            None => (
                backup.delete_postgres_backup(&target.name).await,
                format!("{}.dump", target.name),
            ),
        };
        match result {
            Ok(size) => {
                record_write_as(
                    audit,
                    Some(actor),
                    origin,
                    "delete",
                    "backups",
                    Some(&entity_id),
                    Some(json!({ "sizeBytes": size, "reason": "retention", "keep": keep })),
                )
                .await;
            }
            Err(BantoError::NotFound { .. } | BantoError::Conflict { .. }) => {}
            Err(err) => {
                record_failed_as(
                    audit,
                    actor,
                    origin,
                    "delete",
                    "backups",
                    Some(&entity_id),
                    Some(json!({ "error": err.to_string(), "reason": "retention", "keep": keep })),
                )
                .await;
            }
        }
    }
}

/// Save how many backups to keep and record it (Issue #1331), returning what
/// is stored. Called only after the admin guard, by the REST route and the
/// desktop command alike. Deletes nothing.
pub async fn apply_backup_config(
    backup: &BackupService,
    audit: &AuditLogService,
    actor: &AuditActor,
    origin: &str,
    config: BackupSettings,
) -> Result<BackupSettings, banto_core::BantoError> {
    backup.settings().set_backup_config(&config).await?;
    let saved = backup.settings().backup_config().await?;
    record_write_as(
        audit,
        Some(actor),
        origin,
        "settings_change",
        "settings",
        None,
        Some(json!({ "backupKeepCount": saved.keep_count })),
    )
    .await;
    Ok(saved)
}

/// The one backup a delete names (Issue #1331).
pub enum BackupToDelete<'a> {
    /// A SQLite backup, by file name and the `version` the list gave for it.
    Sqlite {
        file_name: &'a str,
        version: &'a str,
    },
    /// A PostgreSQL set, by the id the history shows.
    Postgres(&'a str),
}

/// Delete one backup and record it. Called only after the admin guard, by the
/// REST routes and the desktop commands alike, so that the two paths write the
/// same row but for `origin` (conventions section 1). A refused target
/// (`Validation`, `NotFound`, `Conflict`, no PostgreSQL backup configured) leaves none.
pub async fn delete_backup(
    backup: &BackupService,
    audit: &AuditLogService,
    actor: &AuditActor,
    origin: &str,
    target: BackupToDelete<'_>,
) -> Result<(), banto_core::BantoError> {
    use banto_core::BantoError;
    let (result, entity_id) = match target {
        BackupToDelete::Sqlite { file_name, version } => (
            backup.delete(file_name, version).await,
            file_name.to_string(),
        ),
        // The name the creation of the same set was recorded under.
        BackupToDelete::Postgres(id) => (
            backup.delete_postgres_backup(id).await,
            format!("{id}.dump"),
        ),
    };
    match result {
        Ok(size) => {
            record_write_as(
                audit,
                Some(actor),
                origin,
                "delete",
                "backups",
                Some(&entity_id),
                Some(json!({ "sizeBytes": size })),
            )
            .await;
            Ok(())
        }
        Err(
            err @ (BantoError::Validation { .. }
            | BantoError::NotFound { .. }
            | BantoError::Conflict { .. }
            | BantoError::BadRequest(_)),
        ) => Err(err),
        Err(err) => {
            record_failed_as(
                audit,
                actor,
                origin,
                "delete",
                "backups",
                Some(&entity_id),
                Some(json!({ "error": err.to_string() })),
            )
            .await;
            Err(err)
        }
    }
}

#[derive(Debug, Deserialize)]
struct DeleteBackupQuery {
    version: Option<String>,
}

/// `DELETE /api/backups/{fileName}?version=`: `version` is the list's, so a
/// list that is out of date cannot delete another file of the same name.
async fn backups_delete_handler(
    State(state): State<BackupsState>,
    axum::Extension(actor): axum::Extension<AuditActor>,
    Path(file_name): Path<String>,
    Query(query): Query<DeleteBackupQuery>,
) -> Result<StatusCode, ApiError> {
    let Some(version) = query.version else {
        return Err(ApiError(BantoError::Validation {
            field_errors: vec![banto_core::FieldError {
                field: "version".to_string(),
                message: "一覧で得た version を指定してください".to_string(),
            }],
        }));
    };
    delete_backup(
        &state.backup,
        &state.audit,
        &actor,
        "rest",
        BackupToDelete::Sqlite {
            file_name: &file_name,
            version: &version,
        },
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn postgres_backups_delete_handler(
    State(state): State<BackupsState>,
    axum::Extension(actor): axum::Extension<AuditActor>,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    delete_backup(
        &state.backup,
        &state.audit,
        &actor,
        "rest",
        BackupToDelete::Postgres(&id),
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn postgres_backups_create(
    State(state): State<BackupsState>,
    axum::Extension(actor): axum::Extension<AuditActor>,
) -> Result<(axum::http::StatusCode, Json<Operation>), ApiError> {
    Ok((
        axum::http::StatusCode::ACCEPTED,
        Json(start_postgres_backup(
            &state.backup,
            &state.audit,
            actor,
            "rest",
        )?),
    ))
}

async fn postgres_backups_list(
    State(state): State<BackupsState>,
) -> Result<Json<Status>, ApiError> {
    Ok(Json(state.backup.postgres_status().await?))
}

// --- M17: SQLite backup/restore ---------------------------------------------

/// Request-body size cap for `POST /api/backups/restore` (spec M17: "サイズ
/// 上限（例256MB）を設ける"). Applied via `DefaultBodyLimit` on
/// [`backups_router`] - axum's own built-in default is 2MB
/// (`axum::extract::DefaultBodyLimit`), far too small for an uploaded DB
/// backup. The value is `banto-admin-services`'s one constant, shared with the
/// desktop's import of a backup file (issue #1169) so the two cannot drift.
const MAX_RESTORE_UPLOAD_BYTES: usize = banto_admin_services::backup::MAX_BACKUP_UPLOAD_BYTES;

/// State for the `/api/backups/*` handlers (spec M17): `BackupService` for
/// the operation itself, plus `AuditLogService`/`AuthState` so
/// `backups_create_handler`/`backups_restore_from_upload`/
/// `backups_restore_from_existing`/`backups_cancel_pending` can each record
/// their own audit entry once the underlying service call has already
/// succeeded (same pattern as `ItemsWriteState`/`UsersAdminState`). Read
/// handlers (`backups_list`/`backups_download`/`backups_pending_status`)
/// also take this state (rather than a narrower read-only one) purely to
/// avoid a second near-identical struct - they simply never touch `audit`.
#[derive(Clone)]
struct BackupsState {
    backup: BackupService,
    audit: AuditLogService,
    auth: AuthState,
}

async fn backups_create_handler(
    State(state): State<BackupsState>,
    axum::Extension(actor): axum::Extension<AuditActor>,
) -> Result<Json<BackupInfo>, ApiError> {
    Ok(Json(
        create_backup(&state.backup, &state.audit, &actor, "rest").await?,
    ))
}

/// `GET /api/backups/config` (Issue #1331): not audited (a read).
async fn backups_config_get(
    State(state): State<BackupsState>,
) -> Result<Json<BackupSettings>, ApiError> {
    Ok(Json(state.backup.settings().backup_config().await?))
}

/// `PUT /api/backups/config` (Issue #1331).
async fn backups_config_set(
    State(state): State<BackupsState>,
    axum::Extension(actor): axum::Extension<AuditActor>,
    Json(config): Json<BackupSettings>,
) -> Result<Json<BackupSettings>, ApiError> {
    Ok(Json(
        apply_backup_config(&state.backup, &state.audit, &actor, "rest", config).await?,
    ))
}

async fn backups_list_handler(
    State(state): State<BackupsState>,
) -> Result<Json<Vec<BackupInfo>>, ApiError> {
    Ok(Json(state.backup.list().await?))
}

/// `GET /api/backups/{fileName}` (spec M17): LAN download. Not audited -
/// same "read routes are never audited" convention as everywhere else (see
/// this module's doc comment).
async fn backups_download_handler(
    State(state): State<BackupsState>,
    Path(file_name): Path<String>,
) -> Result<Response, ApiError> {
    let bytes = state.backup.read(&file_name).await?;
    let response = Response::builder()
        .status(StatusCode::OK)
        .header(axum::http::header::CONTENT_TYPE, "application/octet-stream")
        .header(
            axum::http::header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{file_name}\""),
        )
        .body(axum::body::Body::from(bytes))
        .map_err(|err| ApiError(BantoError::Other(err.to_string())))?;
    Ok(response)
}

#[derive(Debug, Deserialize)]
struct RestoreUploadQuery {
    #[serde(rename = "fileName")]
    file_name: Option<String>,
}

/// `POST /api/backups/restore?fileName=` (spec M17): stage a restore from a
/// raw uploaded file. `fileName` (if present) is ONLY ever used for the
/// audit `detail` - the uploaded bytes are always staged under
/// `BackupService`'s own fixed `restore-pending.sqlite3` name, never under
/// the client-supplied name (see this module's doc comment).
async fn backups_restore_from_upload(
    State(state): State<BackupsState>,
    headers: HeaderMap,
    Query(query): Query<RestoreUploadQuery>,
    body: Bytes,
) -> Result<StatusCode, ApiError> {
    // Issue #793 S2: the guards decided when the head of the request came
    // in; the upload itself (up to 256 MB, streamed) may have taken any
    // length of time since. Decide again before staging - an admin removed
    // or demoted meanwhile must not get a restore staged by finishing an
    // upload it had left open.
    let session = recheck_role_at_least(
        &state.auth,
        &state.audit,
        &headers,
        Role::Admin,
        "backups",
        json!({ "method": "POST", "path": "/api/backups/restore" }),
    )
    .await?;
    state.backup.stage_restore_from_bytes(&body).await?;
    // `entity_id` stays `None` here on purpose: the canonical rule is
    // "entity_id = the backup file's real name" (like `backups_create` /
    // restore-from-existing on BOTH paths), and an upload has no real backup
    // file identity - the client-supplied display name is untrusted and only
    // ever recorded inside `detail` (maintenance-review-2026-08 §5.3 M-15).
    record_write_as(
        &state.audit,
        Some(&state.auth.audit_actor(&session)),
        "rest",
        "restore_staged",
        "backups",
        None,
        Some(json!({ "source": "upload", "fileName": query.file_name })),
    )
    .await;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /api/backups/{fileName}/restore` (spec M17): stage a restore from
/// an existing backup already in `backups/`.
async fn backups_restore_from_existing(
    State(state): State<BackupsState>,
    axum::Extension(actor): axum::Extension<AuditActor>,
    Path(file_name): Path<String>,
) -> Result<StatusCode, ApiError> {
    state.backup.stage_restore_from_file(&file_name).await?;
    record_write(
        &state.audit,
        &actor,
        "restore_staged",
        "backups",
        Some(&file_name),
        Some(json!({ "source": "existing", "fileName": file_name })),
    )
    .await;
    Ok(StatusCode::NO_CONTENT)
}

async fn backups_pending_status(
    State(state): State<BackupsState>,
) -> Json<Option<PendingRestoreInfo>> {
    Json(state.backup.pending_restore().await)
}

async fn backups_cancel_pending(
    State(state): State<BackupsState>,
    axum::Extension(actor): axum::Extension<AuditActor>,
) -> Result<StatusCode, ApiError> {
    state.backup.cancel_pending_restore().await?;
    record_write(
        &state.audit,
        &actor,
        "restore_cancelled",
        "backups",
        None,
        None,
    )
    .await;
    Ok(StatusCode::NO_CONTENT)
}

/// `/api/backups/*` (spec M17): `admin`-only, guarded the same way
/// `users_router`/`audit_log_router` are. `DefaultBodyLimit::max` raises the
/// upload route's body cap from axum's 2MB default to
/// `MAX_RESTORE_UPLOAD_BYTES` - on that route alone: a route that accepts a
/// body over 2 MiB must decide the role again once the body is in (Issue
/// #793 S2, conventions section 1; `backups_restore_from_upload` does), so
/// the raised cap is not spread over the router.
pub fn backups_router(backup: BackupService, audit: AuditLogService, auth: AuthState) -> Router {
    let state = BackupsState {
        backup,
        audit: audit.clone(),
        auth: auth.clone(),
    };
    // The setting is a setting, not a backup: its refusals are recorded under
    // `settings`, like its saves (conventions section 1).
    let config = Router::new()
        .route(
            "/api/backups/config",
            get(backups_config_get).put(backups_config_set),
        )
        .with_state(state.clone())
        .layer(middleware::from_fn_with_state(
            RoleGuard {
                auth: auth.clone(),
                min: Role::Admin,
                resource: "settings",
                audit: audit.clone(),
            },
            require_role_at_least,
        ));
    let backups = Router::new()
        .route(
            "/api/postgres-backups",
            post(postgres_backups_create).get(postgres_backups_list),
        )
        .route(
            "/api/backups",
            post(backups_create_handler).get(backups_list_handler),
        )
        .route(
            "/api/backups/restore",
            post(backups_restore_from_upload).layer(axum::extract::DefaultBodyLimit::max(
                MAX_RESTORE_UPLOAD_BYTES,
            )),
        )
        .route(
            "/api/backups/pending-restore",
            get(backups_pending_status).delete(backups_cancel_pending),
        )
        .route(
            "/api/postgres-backups/{id}",
            axum::routing::delete(postgres_backups_delete_handler),
        )
        .route(
            "/api/backups/{fileName}",
            get(backups_download_handler).delete(backups_delete_handler),
        )
        .route(
            "/api/backups/{fileName}/restore",
            post(backups_restore_from_existing),
        )
        .with_state(state)
        .layer(middleware::from_fn_with_state(
            RoleGuard {
                auth: auth.clone(),
                min: Role::Admin,
                resource: "backups",
                audit,
            },
            require_role_at_least,
        ));
    backups
        .merge(config)
        .layer(middleware::from_fn_with_state(auth, require_auth))
}
