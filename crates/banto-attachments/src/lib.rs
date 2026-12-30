//! Banto attachments (spec `docs/design/attachments-plan.md` §3): a resource-agnostic
//! file/image attachment service - metadata CRUD, on-disk storage, and image
//! thumbnail generation. Same testable, tauri/axum-free service-layer
//! pattern as `admin-template-core`'s `items.rs` and the `banto-admin-services`
//! services (plain `cargo test`, no HTTP/IPC awareness), but lives in its own
//! crate rather than
//! `admin-template-core` because it is meant to be reused unmodified by
//! other apps in this workspace (attachments-plan §3.1: "banto-industrial 側の消費も
//! 見込まれる").
//!
//! This crate deliberately depends on nothing beyond `banto-core` + `sqlx` +
//! `tokio` + `image` + `sha2` (attachments-plan §3.1) - in particular, **no `tauri`, no
//! `axum`, no `banto-server`**. `ServerEvent` (the change-notification type
//! `items.rs` broadcasts on write) is defined in `banto-server`, which would
//! pull that whole dependency in just to emit an event this crate has no
//! other use for; wiring `resource_changed` notifications for attachment
//! uploads/deletes is left to the REST/Tauri wiring layer (attachments-plan §4 unit B),
//! which already depends on `banto-server` and owns the `AttachmentsService`
//! instance.
//!
//! The table this service reads/writes (`attachments`) is owned by the
//! consuming app's own migrations (attachments-plan §3.1 "テーブル定義はアプリが所有") -
//! see `apps/admin-template/core/migrations-sqlite/0006_attachments.sql` (and
//! its strict-typed `migrations-postgres/0006_attachments.sql` counterpart) for
//! the schema this crate requires. A caller wiring this crate into a new app
//! must ship an equivalent migration; this crate does not embed one itself.
//!
//! ## Storage layout
//!
//! Given a `base_dir` (attachments-plan §3.3; the caller computes it with
//! [`base_dir_for_target`] - for SQLite `db_path.parent().join("attachments")`,
//! mirroring `backup.rs`'s `backups/` sibling-directory convention, and for
//! PostgreSQL an explicitly configured root plus a per-database subdirectory,
//! see the [`location`] module for why, Issue #208):
//! - `{base_dir}/{id}` - the attachment body, named ONLY by its
//!   server-assigned row id. The user-supplied `file_name` is never used to
//!   build a filesystem path (path traversal defense-in-depth: even if
//!   [`validate_file_name`] had a hole, there would be nothing left in the
//!   path for it to exploit) - it is stored purely for display/
//!   `Content-Disposition` purposes.
//! - `{base_dir}/{id}.thumb.jpg` - the generated thumbnail, only present
//!   when the row's `has_thumbnail` is `1`.
//!
//! **One `base_dir` per database.** Row ids are only unique within one
//! database, so a directory shared by two databases maps two different
//! attachments to the same file name. [`base_dir_for_target`] keeps databases
//! apart; a new body uses either a hard link to equal bytes or `create_new`,
//! so an upload whose id already has a file on disk FAILS instead of
//! overwriting it (Issue #208: before this, the second database's upload
//! silently replaced the first database's body). Ids are never reused by
//! either backend (SQLite `AUTOINCREMENT`, PostgreSQL sequences), so in a
//! directory owned by one database an existing file at a fresh id can only
//! come from sharing or from restoring an older database over newer files -
//! both cases where refusing is safer than guessing which file is garbage.
//!
//! The directory is created lazily on first write, not in [`AttachmentsService::new`]
//! (same "no I/O until actually needed" convention as `backup.rs`'s
//! `backups_dir()`).

mod check;
pub mod location;

pub use check::{AttachmentRef, FileCheck, SizeMismatch};
pub use location::{base_dir_for_target, legacy_base_dir, postgres_storage_key, sqlite_base_dir};

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use banto_core::datetime::iso8601_utc_from_system_time;
use banto_core::{BantoError, FieldError};
use banto_storage::{Db, Dialect};
use image::{GenericImageView, ImageEncoder, ImageFormat};
use serde::Serialize;
use sha2::{Digest, Sha256};

/// Upper bound on a single uploaded attachment (attachments-plan §3.5, §7): 25MB,
/// conservative for LAN photo-upload use. A single named constant - the
/// plan's regulated-values table (§7) calls out that changing this limit
/// must only ever require touching this one line.
pub const MAX_ATTACHMENT_BYTES: usize = 25 * 1024 * 1024;

const MAX_FILE_NAME_LEN: usize = 256;
/// Long-edge size (px) thumbnails are scaled to fit within (attachments-plan §3.4).
const THUMBNAIL_MAX_EDGE: u32 = 256;
/// JPEG quality thumbnails are re-encoded at (attachments-plan §3.4).
const THUMBNAIL_JPEG_QUALITY: u8 = 80;
/// Decompression-bomb guard for thumbnail decoding: a crafted sub-25MB file
/// (e.g. a highly compressible PNG declaring enormous dimensions) must not
/// be able to force a multi-GB pixel-buffer allocation on decode. 10k×10k
/// RGBA is ~400MB, comfortably under the 512MB `max_alloc` below, and far
/// above any real photo this feature targets. Rejected images simply get no
/// thumbnail (`has_thumbnail = 0`) - the upload itself still succeeds.
const THUMBNAIL_MAX_SOURCE_EDGE: u32 = 10_000;
const THUMBNAIL_MAX_DECODE_ALLOC: u64 = 512 * 1024 * 1024;
/// MIME assigned to anything that is neither one of the four supported image
/// formats nor a PDF (attachments-plan §3.4: "非画像はクライアント申告に
/// 依存せず application/octet-stream とする"; PDF only is the exception, #1144).
const DEFAULT_MIME: &str = "application/octet-stream";
/// MIME for a body whose first bytes are `%PDF-` (#1144).
const PDF_MIME: &str = "application/pdf";

fn required_message() -> String {
    "必須項目です".to_string()
}

fn io_err(context: &str, err: std::io::Error) -> BantoError {
    BantoError::Other(format!("{context}: {err}"))
}

fn storage_error(err: sqlx::Error) -> BantoError {
    banto_storage::storage_error(err)
}

fn not_found(err: sqlx::Error, id: i64) -> BantoError {
    match err {
        sqlx::Error::RowNotFound => BantoError::NotFound {
            resource: "attachments".to_string(),
            id: id.to_string(),
        },
        other => storage_error(other),
    }
}

/// One row of the `attachments` table (attachments-plan §3.2), wire-shaped camelCase for
/// the frontend. Field names on the Rust side deliberately match the DB
/// column names 1:1 (unlike `items.rs`'s `Item`, which needs an explicit
/// `#[sqlx(rename = ...)]` in one spot) so `sqlx::FromRow`'s default
/// column-name-equals-field-name mapping just works without any per-field
/// annotations.
#[derive(Debug, Clone, PartialEq, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentMeta {
    pub id: i64,
    pub resource: String,
    pub resource_id: String,
    pub file_name: String,
    pub mime: String,
    pub size_bytes: i64,
    pub sha256: String,
    pub has_thumbnail: bool,
    pub created_at: String,
    pub created_by: Option<String>,
}

const SELECT_COLUMNS: &str = "id, resource, resource_id, file_name, mime, size_bytes, sha256, \
     has_thumbnail, created_at, created_by";

/// The SQL literal for a `has_thumbnail` boolean, per dialect. On SQLite the
/// column is a plain `INTEGER` (0/1) so the literals stay `0`/`1`, byte-for-byte
/// what this crate has always emitted. On Postgres the column is a real
/// `BOOLEAN` (`migrations-postgres/0006`), and integer `0`/`1` do not implicitly
/// cast to `BOOLEAN`, so the arm emits `FALSE`/`TRUE` instead. The stored /
/// decoded `bool` value is identical either way.
fn bool_literal(dialect: Dialect, value: bool) -> &'static str {
    match (dialect, value) {
        (Dialect::Sqlite, false) => "0",
        (Dialect::Sqlite, true) => "1",
        (Dialect::Postgres, false) => "FALSE",
        (Dialect::Postgres, true) => "TRUE",
    }
}

/// Outcome of [`AttachmentsService::import_legacy_files`], counted per
/// attachment row. Carries no paths: the legacy directory name embeds
/// connection credentials, so callers can log this as-is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LegacyImportReport {
    /// Body copied (and verified) into the new directory.
    pub copied: u64,
    /// Body already in the new directory with this row's SHA-256; nothing
    /// done.
    pub already_present: u64,
    /// A body is already in the new directory but its SHA-256 is NOT this
    /// row's. It is left as it is (never overwritten) - this is a warning for
    /// the operator, the download serves that file.
    pub existing_mismatched: u64,
    /// No file for this id in the legacy directory.
    pub missing: u64,
    /// A legacy file exists but its SHA-256 is not this row's - it belongs to
    /// (or was overwritten by) another database. Left where it is.
    pub mismatched: u64,
    /// Reading or writing failed; the legacy file is untouched.
    pub failed: u64,
    /// Thumbnail copied for a row whose body is in place (in this run -
    /// including rows whose body an earlier run had already copied).
    pub thumbnails_copied: u64,
    /// Body in place, but its thumbnail is still missing (not in the legacy
    /// directory, or copying failed). The attachment still downloads; only
    /// the preview is missing. Retried on the next run.
    pub thumbnails_failed: u64,
}

impl LegacyImportReport {
    /// Rows whose body is not (or not verifiably) in the new directory after
    /// the import.
    pub fn not_imported(&self) -> u64 {
        self.missing + self.mismatched + self.failed + self.existing_mismatched
    }

    /// Anything worth logging: something was copied, or something still needs
    /// the operator.
    pub fn is_noteworthy(&self) -> bool {
        self.copied > 0
            || self.thumbnails_copied > 0
            || self.thumbnails_failed > 0
            || self.not_imported() > 0
    }
}

/// Result of committing one imported file (see
/// [`AttachmentsService::place_imported`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Placed {
    /// Our temporary file became `target`.
    Committed,
    /// `target` already existed (created by someone else, possibly between
    /// our checks); it was left untouched.
    AlreadyExists,
}

/// Distinguishes temporary files of concurrent imports inside one process;
/// the process id (in the name too) separates processes.
static IMPORT_TMP_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Input to [`AttachmentsService::upload`]. `bytes` is the raw file body;
/// `mime` is deliberately NOT a field here - see [`AttachmentsService::upload`]'s
/// doc comment for why any client-declared MIME is ignored outright rather
/// than accepted as a hint.
#[derive(Debug, Clone)]
pub struct NewAttachment {
    pub resource: String,
    pub resource_id: String,
    pub file_name: String,
    pub created_by: Option<String>,
    pub bytes: Vec<u8>,
}

/// Reject a `file_name` that is empty, too long, contains control
/// characters, or could be (mis)used as a path component (attachments-plan §3.3/§5:
/// "パストラバーサル対策"). Collects every violation rather than
/// short-circuiting on the first, mirroring `admin-template-core::items`'s
/// `validate_item_input` convention.
fn validate_file_name(file_name: &str) -> Result<(), BantoError> {
    let mut errors: Vec<FieldError> = Vec::new();

    if file_name.is_empty() {
        errors.push(FieldError {
            field: "fileName".to_string(),
            message: required_message(),
        });
        return Err(BantoError::Validation {
            field_errors: errors,
        });
    }

    if file_name.chars().count() > MAX_FILE_NAME_LEN {
        errors.push(FieldError {
            field: "fileName".to_string(),
            message: format!("{MAX_FILE_NAME_LEN}文字以内で入力してください"),
        });
    }
    if file_name.chars().any(|c| c.is_control()) {
        errors.push(FieldError {
            field: "fileName".to_string(),
            message: "制御文字を含めることはできません".to_string(),
        });
    }
    if file_name.contains('/') || file_name.contains('\\') || file_name.contains("..") {
        errors.push(FieldError {
            field: "fileName".to_string(),
            message: "パス区切り文字や\"..\"を含めることはできません".to_string(),
        });
    }

    if errors.is_empty() {
        Ok(())
    } else {
        Err(BantoError::Validation {
            field_errors: errors,
        })
    }
}

/// Reject empty or over-limit bytes (attachments-plan §3.5/§5/§7: 25MB/file).
fn validate_bytes(bytes: &[u8]) -> Result<(), BantoError> {
    if bytes.is_empty() {
        return Err(BantoError::Validation {
            field_errors: vec![FieldError {
                field: "file".to_string(),
                message: required_message(),
            }],
        });
    }
    if bytes.len() > MAX_ATTACHMENT_BYTES {
        return Err(BantoError::Validation {
            field_errors: vec![FieldError {
                field: "file".to_string(),
                message: format!(
                    "ファイルサイズは{}MB以内にしてください",
                    MAX_ATTACHMENT_BYTES / (1024 * 1024)
                ),
            }],
        });
    }
    Ok(())
}

/// SVG is only a preview candidate. A prefix does not prove safe content:
/// the app serves the original as a download and rasterizes in image mode.
fn svg_prefix(bytes: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return false;
    };
    let text = text.trim_start_matches('\u{feff}').trim_start();
    let text = if text.starts_with("<?xml ") {
        let Some((_, body)) = text.split_once("?>") else {
            return false;
        };
        body.trim_start()
    } else {
        text
    };
    text.strip_prefix("<svg")
        .and_then(|rest| rest.chars().next())
        .is_some_and(|c| c.is_ascii_whitespace() || matches!(c, '>' | '/'))
}

#[test]
fn svg_preview_uses_the_body_prefix() {
    for bytes in [
        "<svg/>",
        "  <svg></svg>",
        "\u{feff}<?xml version='1.0'?>\n<svg width='1'/>",
    ] {
        assert_eq!(detect_mime(bytes.as_bytes()), "image/svg+xml");
        assert!(!is_thumbnailable_mime("image/svg+xml"));
    }
    for bytes in [
        "<svgx/>",
        "<html><svg/></html>",
        "<?xml <svg/>",
        "<!DOCTYPE svg><svg/>",
    ] {
        assert_eq!(detect_mime(bytes.as_bytes()), DEFAULT_MIME);
    }
}

/// Detect the true MIME type from magic bytes (attachments-plan §3.4: "クライアント申告
/// MIME は信用しない"). A body starting with `%PDF-`
/// ([`banto_core::local_document::PDF_MAGIC`]) is `application/pdf` (#1144;
/// still not thumbnail-able, and downloads stay `attachment`). Anything else
/// `image::guess_format` does not resolve to one of the four supported image
/// formats becomes [`DEFAULT_MIME`] -
/// including formats `image` itself can detect (e.g. BMP) but this service
/// does not treat as a thumbnail-able image (spec: "image クレートの安定
/// サポート範囲" is JPEG/PNG/WebP/GIF only, per the crate's enabled codec
/// features).
fn detect_mime(bytes: &[u8]) -> String {
    if bytes.starts_with(banto_core::local_document::PDF_MAGIC) {
        return PDF_MIME.to_string();
    }
    match image::guess_format(bytes) {
        Ok(ImageFormat::Jpeg) => "image/jpeg".to_string(),
        Ok(ImageFormat::Png) => "image/png".to_string(),
        Ok(ImageFormat::WebP) => "image/webp".to_string(),
        Ok(ImageFormat::Gif) => "image/gif".to_string(),
        _ if svg_prefix(bytes) => "image/svg+xml".into(),
        _ => DEFAULT_MIME.to_string(),
    }
}

fn is_thumbnailable_mime(mime: &str) -> bool {
    matches!(
        mime,
        "image/jpeg" | "image/png" | "image/webp" | "image/gif"
    )
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// Decode `bytes`, scale to fit within `THUMBNAIL_MAX_EDGE` on the long edge
/// (never upscales - attachments-plan §3.4: "長辺256pxに縮小"), composite any alpha
/// channel onto a white background, and re-encode as JPEG at
/// `THUMBNAIL_JPEG_QUALITY`. Returns `None` on ANY failure (corrupt/
/// truncated image data, zero-dimension image, encode failure) rather than
/// propagating an error - by design (attachments-plan §3.4): a bad thumbnail must never
/// fail the attachment upload itself, only leave `has_thumbnail = 0`.
fn make_thumbnail(bytes: &[u8]) -> Option<Vec<u8>> {
    // Explicit decode limits instead of `image::load_from_memory` (which
    // only carries the crate-default 512MB alloc cap, with NO dimension
    // cap): see THUMBNAIL_MAX_SOURCE_EDGE's doc comment. The limits are
    // enforced by the decoder before the pixel buffer is allocated.
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(THUMBNAIL_MAX_SOURCE_EDGE);
    limits.max_image_height = Some(THUMBNAIL_MAX_SOURCE_EDGE);
    limits.max_alloc = Some(THUMBNAIL_MAX_DECODE_ALLOC);
    reader.limits(limits);
    let decoded = reader.decode().ok()?;
    let (width, height) = decoded.dimensions();
    if width == 0 || height == 0 {
        return None;
    }

    let scaled = if width.max(height) > THUMBNAIL_MAX_EDGE {
        decoded.resize(
            THUMBNAIL_MAX_EDGE,
            THUMBNAIL_MAX_EDGE,
            image::imageops::FilterType::Lanczos3,
        )
    } else {
        decoded
    };

    // Composite onto white (attachments-plan §3.4: "アルファは白地に合成") - JPEG has no
    // alpha channel, so this happens before encoding rather than relying on
    // the encoder to do something reasonable with it.
    let rgba = scaled.to_rgba8();
    let mut canvas = image::RgbImage::new(rgba.width(), rgba.height());
    for (x, y, pixel) in rgba.enumerate_pixels() {
        let [r, g, b, a] = pixel.0;
        let alpha = f32::from(a) / 255.0;
        let blend = |channel: u8| -> u8 {
            (f32::from(channel) * alpha + 255.0 * (1.0 - alpha)).round() as u8
        };
        canvas.put_pixel(x, y, image::Rgb([blend(r), blend(g), blend(b)]));
    }

    let mut out = Vec::new();
    let encoder =
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, THUMBNAIL_JPEG_QUALITY);
    encoder
        .write_image(
            canvas.as_raw(),
            canvas.width(),
            canvas.height(),
            image::ExtendedColorType::Rgb8,
        )
        .ok()?;
    Some(out)
}

/// SHA-256 of the file at `path`, or `None` if it does not exist.
async fn file_sha256(path: &Path) -> std::io::Result<Option<String>> {
    match tokio::fs::read(path).await {
        Ok(bytes) => Ok(Some(sha256_hex(&bytes))),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err),
    }
}

/// Count an existing body whose hash is `existing`; returns whether it is the
/// right one.
fn judge_existing(existing: &str, expected: &str, report: &mut LegacyImportReport) -> bool {
    if existing == expected {
        report.already_present += 1;
        true
    } else {
        report.existing_mismatched += 1;
        false
    }
}

/// Write `bytes` to a temporary file next to `target` whose name is unique
/// to this call (process id + in-process sequence number), created with
/// `create_new` so it can never be a file another import is writing. Synced
/// before returning; removed again if writing fails.
async fn write_import_temp(target: &Path, bytes: &[u8]) -> std::io::Result<PathBuf> {
    use tokio::io::AsyncWriteExt;

    let seq = IMPORT_TMP_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let mut name = target.as_os_str().to_owned();
    name.push(format!(".import-{}-{seq}.tmp", std::process::id()));
    let tmp = PathBuf::from(name);
    let mut file = tokio::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)
        .await?;
    let written = async {
        file.write_all(bytes).await?;
        file.sync_all().await
    }
    .await;
    drop(file);
    if let Err(err) = written {
        let _ = tokio::fs::remove_file(&tmp).await;
        return Err(err);
    }
    Ok(tmp)
}

/// Service layer for the generic `attachments` table (attachments-plan §3.1-§3.4).
/// `Clone` is cheap: `Db` is an `Arc`-backed connection handle and `PathBuf`
/// is only ever read from, matching `ItemsService`/`BackupService`'s `Clone`
/// convention.
///
/// V2 PR2: holds a backend-agnostic [`banto_storage::Db`] and dispatches each
/// query to the matching backend, so the same service works over SQLite or
/// PostgreSQL. The metadata SQL here is portable apart from placeholder syntax,
/// which `Db::dialect()` bridges.
#[derive(Clone)]
pub struct AttachmentsService {
    db: Db,
    base_dir: PathBuf,
}

impl AttachmentsService {
    /// `base_dir` is NOT created here (see this module's doc comment) - the
    /// caller is expected to pass the directory [`base_dir_for_target`]
    /// returns for its DB target (attachments-plan §3.3, Issue #208). This service takes
    /// the already-derived directory directly since it has no other use for
    /// the DB target itself. `base_dir` must belong to this database alone.
    pub fn new(db: Db, base_dir: PathBuf) -> Self {
        Self { db, base_dir }
    }

    fn body_path(&self, id: i64) -> PathBuf {
        self.base_dir.join(id.to_string())
    }

    fn thumbnail_path(&self, id: i64) -> PathBuf {
        self.base_dir
            .join(format!("{id}{}", check::THUMBNAIL_SUFFIX))
    }

    /// All attachments for one record, newest first (attachments-plan §3.5: `POST
    /// /api/attachments/list` uses this).
    pub async fn list_for_record(
        &self,
        resource: &str,
        resource_id: &str,
    ) -> Result<Vec<AttachmentMeta>, BantoError> {
        let dialect = self.db.dialect();
        // sqlx 0.9: `sqlx::query_as` requires `impl SqlSafeStr`, which a
        // runtime `String` does not implement directly. `AssertSqlSafe` is
        // safe here because every interpolated piece is internally
        // generated, never caller-controlled: `SELECT_COLUMNS` is a
        // compile-time `const`, and `dialect.placeholder(n)` only ever
        // renders `?`/`$n` from the `Dialect` enum (see `banto_storage::db`).
        // `resource`/`resource_id` themselves never touch the SQL text -
        // they are always passed via `.bind(...)`.
        let sql = format!(
            "SELECT {SELECT_COLUMNS} FROM attachments WHERE resource = {} AND resource_id = {} \
             ORDER BY created_at DESC, id DESC",
            dialect.placeholder(1),
            dialect.placeholder(2),
        );
        match &self.db {
            Db::Sqlite(pool) => {
                sqlx::query_as::<_, AttachmentMeta>(sqlx::AssertSqlSafe(sql))
                    .bind(resource)
                    .bind(resource_id)
                    .fetch_all(pool)
                    .await
            }
            #[cfg(feature = "postgres")]
            Db::Postgres(pool) => {
                sqlx::query_as::<_, AttachmentMeta>(sqlx::AssertSqlSafe(sql))
                    .bind(resource)
                    .bind(resource_id)
                    .fetch_all(pool)
                    .await
            }
        }
        .map_err(storage_error)
    }

    pub async fn get(&self, id: i64) -> Result<AttachmentMeta, BantoError> {
        // AssertSqlSafe: safe for the same reason as `list_for_record` above
        // - only `SELECT_COLUMNS` (const) and `dialect.placeholder(1)`
        // (internal enum, never caller input) are interpolated; `id` is
        // bound below, never placed in the SQL text.
        let sql = format!(
            "SELECT {SELECT_COLUMNS} FROM attachments WHERE id = {}",
            self.db.dialect().placeholder(1)
        );
        match &self.db {
            Db::Sqlite(pool) => {
                sqlx::query_as::<_, AttachmentMeta>(sqlx::AssertSqlSafe(sql))
                    .bind(id)
                    .fetch_one(pool)
                    .await
            }
            #[cfg(feature = "postgres")]
            Db::Postgres(pool) => {
                sqlx::query_as::<_, AttachmentMeta>(sqlx::AssertSqlSafe(sql))
                    .bind(id)
                    .fetch_one(pool)
                    .await
            }
        }
        .map_err(|err| not_found(err, id))
    }

    /// Store a new attachment (attachments-plan §3.2-§3.4):
    /// 1. Validate `file_name`/`bytes` (empty, over `MAX_ATTACHMENT_BYTES`,
    ///    unsafe file name).
    /// 2. Hash the bytes (`sha256`) and detect the true MIME from magic
    ///    bytes - any client-declared MIME is ignored outright, never even
    ///    accepted as a parameter, so there is no path by which a caller
    ///    could smuggle a spoofed MIME through this API at all.
    /// 3. Insert the metadata row (`has_thumbnail = 0`) to obtain the
    ///    server-assigned id.
    /// 4. Write the body to `{base_dir}/{id}`. On failure, the just-inserted
    ///    row is deleted before returning the error - an attachment row must
    ///    never outlive its body file (attachments-plan §5: this is exercised as
    ///    "delete がファイルも消すこと"'s mirror image at write time).
    /// 5. If the detected MIME is one of the four supported image formats,
    ///    best-effort generate a thumbnail (spec: decode failure on a
    ///    corrupt image does not fail the upload, `has_thumbnail` just stays
    ///    `0`) and flip `has_thumbnail` to `1` on success. If that flag update fails
    ///    after the body is stored, it is only a warning: the orphan thumbnail
    ///    file is removed best-effort and the upload still succeeds with
    ///    `has_thumbnail = false` (the body is the source of truth).
    pub async fn upload(&self, input: NewAttachment) -> Result<AttachmentMeta, BantoError> {
        validate_file_name(&input.file_name)?;
        validate_bytes(&input.bytes)?;

        let sha256 = sha256_hex(&input.bytes);
        let mime = detect_mime(&input.bytes);
        let created_at = iso8601_utc_from_system_time(SystemTime::now());

        // Issue #1297. Concurrent uploads of the same content must not both
        // miss the first copy. Stripe by the first digest byte; neither the
        // number of handles nor the number of distinct uploads grows the lock
        // table. Separate server processes may still store independent copies.
        static WRITERS: [tokio::sync::Mutex<()>; 256] =
            [const { tokio::sync::Mutex::const_new(()) }; 256];
        let stripe = u8::from_str_radix(&sha256[..2], 16).expect("internal SHA-256 hex");
        let writer = WRITERS[usize::from(stripe)].lock().await;
        let candidate = self.matching_body(&sha256).await?;

        let dialect = self.db.dialect();
        // The `has_thumbnail` literal (initially false) sits between the
        // placeholders, so they run 1..=6 then 7..=8 around it. The literal is
        // dialect-aware (`0` on SQLite, `FALSE` on the Postgres BOOLEAN column).
        // AssertSqlSafe below is safe for the same reason as `get`/
        // `list_for_record`: every interpolated fragment
        // (`SELECT_COLUMNS`/placeholders/`bool_literal`) is internally
        // generated; the actual row data is all bound via `.bind(...)`.
        let insert_sql = format!(
            "INSERT INTO attachments \
             (resource, resource_id, file_name, mime, size_bytes, sha256, has_thumbnail, created_at, created_by) \
             VALUES ({}, {}, {}, {}, {}, {}, {}, {}, {}) \
             RETURNING {SELECT_COLUMNS}",
            dialect.placeholder(1),
            dialect.placeholder(2),
            dialect.placeholder(3),
            dialect.placeholder(4),
            dialect.placeholder(5),
            dialect.placeholder(6),
            bool_literal(dialect, false),
            dialect.placeholder(7),
            dialect.placeholder(8),
        );
        let mut meta = match &self.db {
            Db::Sqlite(pool) => {
                sqlx::query_as::<_, AttachmentMeta>(sqlx::AssertSqlSafe(insert_sql))
                    .bind(&input.resource)
                    .bind(&input.resource_id)
                    .bind(&input.file_name)
                    .bind(&mime)
                    .bind(input.bytes.len() as i64)
                    .bind(&sha256)
                    .bind(&created_at)
                    .bind(&input.created_by)
                    .fetch_one(pool)
                    .await
            }
            #[cfg(feature = "postgres")]
            Db::Postgres(pool) => {
                sqlx::query_as::<_, AttachmentMeta>(sqlx::AssertSqlSafe(insert_sql))
                    .bind(&input.resource)
                    .bind(&input.resource_id)
                    .bind(&input.file_name)
                    .bind(&mime)
                    .bind(input.bytes.len() as i64)
                    .bind(&sha256)
                    .bind(&created_at)
                    .bind(&input.created_by)
                    .fetch_one(pool)
                    .await
            }
        }
        .map_err(storage_error)?;

        if let Err(write_err) = self.write_body(meta.id, &input.bytes, candidate).await {
            // The row must not outlive its body file - best-effort cleanup;
            // if even the delete fails, the original write error is still
            // what the caller needs to see.
            // AssertSqlSafe: `dialect.placeholder(1)` is the only
            // interpolated fragment, internally generated (never caller
            // input); `meta.id` is bound below.
            let delete_sql = format!(
                "DELETE FROM attachments WHERE id = {}",
                dialect.placeholder(1)
            );
            match &self.db {
                Db::Sqlite(pool) => {
                    let _ = sqlx::query(sqlx::AssertSqlSafe(delete_sql))
                        .bind(meta.id)
                        .execute(pool)
                        .await;
                }
                #[cfg(feature = "postgres")]
                Db::Postgres(pool) => {
                    let _ = sqlx::query(sqlx::AssertSqlSafe(delete_sql))
                        .bind(meta.id)
                        .execute(pool)
                        .await;
                }
            }
            return Err(write_err);
        }

        drop(writer);

        if is_thumbnailable_mime(&mime) {
            if let Some(thumb_bytes) = make_thumbnail(&input.bytes) {
                if self.write_thumbnail(meta.id, &thumb_bytes).await.is_ok() {
                    // AssertSqlSafe: `bool_literal(...)` and
                    // `dialect.placeholder(1)` are both internally generated
                    // from the `Dialect`/bool arguments (never caller input);
                    // `meta.id` is bound below.
                    let update_sql = format!(
                        "UPDATE attachments SET has_thumbnail = {} WHERE id = {}",
                        bool_literal(dialect, true),
                        dialect.placeholder(1)
                    );
                    let updated = match &self.db {
                        Db::Sqlite(pool) => sqlx::query(sqlx::AssertSqlSafe(update_sql))
                            .bind(meta.id)
                            .execute(pool)
                            .await
                            .map(|_| ()),
                        #[cfg(feature = "postgres")]
                        Db::Postgres(pool) => sqlx::query(sqlx::AssertSqlSafe(update_sql))
                            .bind(meta.id)
                            .execute(pool)
                            .await
                            .map(|_| ()),
                    };
                    match updated {
                        Ok(()) => meta.has_thumbnail = true,
                        Err(err) => {
                            // The body and metadata are already committed, so
                            // this auxiliary failure must not fail the upload
                            // (a retry would duplicate it, and the caller
                            // would skip audit/notification). Warn, drop the
                            // now-unreferenced thumbnail file best-effort, and
                            // return the attachment with `has_thumbnail = false`.
                            eprintln!(
                                "banto-attachments: failed to record thumbnail for id {}: {err}",
                                meta.id
                            );
                            if let Err(rm_err) =
                                tokio::fs::remove_file(self.thumbnail_path(meta.id)).await
                            {
                                eprintln!(
                                    "banto-attachments: failed to delete orphan thumbnail for id {}: {rm_err}",
                                    meta.id
                                );
                            }
                        }
                    }
                }
                // A thumbnail write failure is swallowed the same way a
                // decode failure is (attachments-plan §3.4): the attachment itself was
                // already stored successfully above, so this is not a
                // reason to fail the whole upload.
            }
        }

        Ok(meta)
    }

    // Private, database-local storage optimization. Never return another
    // parent's existence, id or metadata to the uploader.
    async fn matching_body(&self, hash: &str) -> Result<Option<i64>, BantoError> {
        match &self.db {
            Db::Sqlite(pool) => {
                sqlx::query_scalar(
                    "SELECT id FROM attachments WHERE sha256 = ? ORDER BY id DESC LIMIT 1",
                )
                .bind(hash)
                .fetch_optional(pool)
                .await
            }
            #[cfg(feature = "postgres")]
            Db::Postgres(pool) => {
                sqlx::query_scalar(
                    "SELECT id FROM attachments WHERE sha256 = $1 ORDER BY id DESC LIMIT 1",
                )
                .bind(hash)
                .fetch_optional(pool)
                .await
            }
        }
        .map_err(storage_error)
    }

    // Body paths are immutable and never reused. A concurrent delete either
    // unlinks the old name after we link, or makes this attempt fail. A stale
    // DB hash, a missing file or a filesystem without hard links must not
    // prevent storing the supplied bytes. Never follow a symlink as a source.
    async fn link_equal_body(
        &self,
        source: i64,
        target: &Path,
        bytes: &[u8],
    ) -> std::io::Result<bool> {
        use tokio::io::AsyncReadExt;

        let source = self.body_path(source);
        let metadata = tokio::fs::symlink_metadata(&source).await?;
        if !metadata.is_file() || metadata.len() != bytes.len() as u64 {
            return Ok(false);
        }
        let mut file = tokio::fs::File::open(&source).await?;
        let mut buf = vec![0; 64 * 1024];
        for chunk in bytes.chunks(buf.len()) {
            file.read_exact(&mut buf[..chunk.len()]).await?;
            if &buf[..chunk.len()] != chunk {
                return Ok(false);
            }
        }
        drop(file);
        tokio::fs::hard_link(source, target).await?;
        Ok(true)
    }

    /// Write a new body file. Never overwrites: if `{base_dir}/{id}` already
    /// exists the upload fails (see "One `base_dir` per database" in this
    /// module's doc comment). A file this call created but could not finish
    /// writing is removed again, best-effort.
    async fn write_body(
        &self,
        id: i64,
        bytes: &[u8],
        candidate: Option<i64>,
    ) -> Result<(), BantoError> {
        use tokio::io::AsyncWriteExt;

        tokio::fs::create_dir_all(&self.base_dir)
            .await
            .map_err(|err| io_err("添付ファイル保存用ディレクトリの作成に失敗しました", err))?;
        let path = self.body_path(id);
        if let Some(source) = candidate {
            if matches!(self.link_equal_body(source, &path, bytes).await, Ok(true)) {
                return Ok(());
            }
        }
        let mut file = tokio::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .await
            .map_err(|err| {
                if err.kind() == std::io::ErrorKind::AlreadyExists {
                    BantoError::Other(format!(
                        "添付ファイルの保存先に同じ番号（{id}）のファイルが既にあるため、上書きせずに中止しました。\
                         保存先ディレクトリを別のデータベースと共有していないか確認してください"
                    ))
                } else {
                    io_err("添付ファイルの書き込みに失敗しました", err)
                }
            })?;
        let written = async {
            file.write_all(bytes).await?;
            file.flush().await
        }
        .await;
        drop(file);
        if let Err(err) = written {
            let _ = tokio::fs::remove_file(&path).await;
            return Err(io_err("添付ファイルの書き込みに失敗しました", err));
        }
        Ok(())
    }

    /// Overwriting is fine here: it only runs after [`Self::write_body`]
    /// claimed this id without replacing an existing path, so a thumbnail already at this id
    /// is a leftover no row of this database refers to.
    async fn write_thumbnail(&self, id: i64, bytes: &[u8]) -> Result<(), BantoError> {
        tokio::fs::create_dir_all(&self.base_dir)
            .await
            .map_err(|err| io_err("添付ファイル保存用ディレクトリの作成に失敗しました", err))?;
        tokio::fs::write(self.thumbnail_path(id), bytes)
            .await
            .map_err(|err| io_err("サムネイルの書き込みに失敗しました", err))
    }

    /// Metadata + body bytes for one attachment (attachments-plan §3.5: REST download).
    pub async fn read_body(&self, id: i64) -> Result<(AttachmentMeta, Vec<u8>), BantoError> {
        let meta = self.get(id).await?;
        let bytes = tokio::fs::read(self.body_path(id)).await.map_err(|err| {
            if err.kind() == std::io::ErrorKind::NotFound {
                BantoError::NotFound {
                    resource: "attachments".to_string(),
                    id: id.to_string(),
                }
            } else {
                io_err("添付ファイルの読み取りに失敗しました", err)
            }
        })?;
        Ok((meta, bytes))
    }

    /// Thumbnail bytes for one attachment (attachments-plan §3.5). `NotFound` both when
    /// the row itself does not exist and when `has_thumbnail = 0` (attachments-plan §3.5:
    /// "無ければ404") - callers cannot distinguish "no such attachment" from
    /// "attachment exists but has no thumbnail" from this error alone, which
    /// is intentional: both render the same "no thumbnail to show" UI state.
    pub async fn read_thumbnail(&self, id: i64) -> Result<Vec<u8>, BantoError> {
        let meta = self.get(id).await?;
        if !meta.has_thumbnail {
            return Err(BantoError::NotFound {
                resource: "attachments".to_string(),
                id: id.to_string(),
            });
        }
        tokio::fs::read(self.thumbnail_path(id))
            .await
            .map_err(|err| {
                if err.kind() == std::io::ErrorKind::NotFound {
                    BantoError::NotFound {
                        resource: "attachments".to_string(),
                        id: id.to_string(),
                    }
                } else {
                    io_err("サムネイルの読み取りに失敗しました", err)
                }
            })
    }

    /// Delete one attachment: the metadata row first, then its file(s)
    /// (attachments-plan §3.3: "削除はメタデータ行 -> ファイルの順"). A file-delete
    /// failure is logged and swallowed, never returned as an error - an
    /// orphaned file is not fatal (spec: "孤児ファイルは致命でない"), unlike
    /// an orphaned METADATA row (which is what the ordering here avoids).
    /// Returns the deleted row for the caller's audit log entry.
    pub async fn delete(&self, id: i64) -> Result<AttachmentMeta, BantoError> {
        let meta = self.get(id).await?;

        // AssertSqlSafe: `dialect().placeholder(1)` is the only interpolated
        // fragment, internally generated (never caller input); `id` is
        // bound below.
        let delete_sql = format!(
            "DELETE FROM attachments WHERE id = {}",
            self.db.dialect().placeholder(1)
        );
        // Map each arm to `rows_affected` (a plain `u64`) so the two backend
        // query-result types (`SqliteQueryResult` / `PgQueryResult`) unify.
        let rows_affected = match &self.db {
            Db::Sqlite(pool) => sqlx::query(sqlx::AssertSqlSafe(delete_sql))
                .bind(id)
                .execute(pool)
                .await
                .map(|r| r.rows_affected()),
            #[cfg(feature = "postgres")]
            Db::Postgres(pool) => sqlx::query(sqlx::AssertSqlSafe(delete_sql))
                .bind(id)
                .execute(pool)
                .await
                .map(|r| r.rows_affected()),
        }
        .map_err(storage_error)?;
        if rows_affected == 0 {
            // Raced with a concurrent delete between the `get` above and
            // here - treat it the same as "already gone".
            return Err(BantoError::NotFound {
                resource: "attachments".to_string(),
                id: id.to_string(),
            });
        }

        if let Err(err) = tokio::fs::remove_file(self.body_path(id)).await {
            if err.kind() != std::io::ErrorKind::NotFound {
                eprintln!("banto-attachments: failed to delete body file for id {id}: {err}");
            }
        }
        if meta.has_thumbnail {
            if let Err(err) = tokio::fs::remove_file(self.thumbnail_path(id)).await {
                if err.kind() != std::io::ErrorKind::NotFound {
                    eprintln!(
                        "banto-attachments: failed to delete thumbnail file for id {id}: {err}"
                    );
                }
            }
        }

        Ok(meta)
    }

    /// Copy this database's attachment files out of a pre-#208 directory
    /// (see [`legacy_base_dir`]) into `base_dir` (Issue #208 migration).
    ///
    /// For every row of this database's `attachments` table:
    /// - **Body.** If `{base_dir}/{id}` already exists, its SHA-256 is
    ///   compared with the row's: equal -> `already_present`, different ->
    ///   `existing_mismatched` (a warning; the file is **never overwritten**).
    ///   Otherwise `{legacy_dir}/{id}` is read and **only copied if its
    ///   SHA-256 matches the row's `sha256`** (`mismatched` otherwise). The
    ///   legacy directory was shared by every database reachable with the same
    ///   credentials, so a file with this id may belong to - or have been
    ///   overwritten by - another database; the hash is what tells them
    ///   apart.
    /// - **Thumbnail**, judged separately from the body: when the row has one,
    ///   the body is in place with the right hash and `{id}.thumb.jpg` is
    ///   missing, it is copied from the legacy directory. So a run that copied
    ///   the body but failed on the thumbnail (or stopped in between) is
    ///   completed by the next run. It has no stored hash; it was generated
    ///   from the body whose hash just matched.
    ///
    /// Every copy is written to a temporary file unique to this call
    /// (`create_new`, so no other import can open it) and then committed with
    /// a hard link, which fails instead of replacing an existing file on
    /// every platform. Concurrent imports into the same directory (another
    /// process, or a second call in this one) therefore never mix their
    /// bytes, never replace a file that appeared between the check and the
    /// commit, and an interrupted import leaves at most a stray temporary
    /// file - never a truncated `{id}`. (A filesystem without hard links
    /// makes every copy count as `failed`; nothing is lost, the files stay in
    /// the legacy directory.)
    ///
    /// Reading every existing body to hash it costs I/O on each startup, but
    /// only while the legacy directory exists - the operator removes it once
    /// every database has been imported, and then this is a no-op.
    ///
    /// **Nothing in `legacy_dir` is ever modified or deleted**, whether the
    /// import succeeds or fails: another database may still need the same
    /// files. Per-file failures are counted, not returned; only failing to
    /// list the rows is an `Err`. A missing `legacy_dir`, or one that is
    /// `base_dir` itself, is a no-op.
    pub async fn import_legacy_files(
        &self,
        legacy_dir: &Path,
    ) -> Result<LegacyImportReport, BantoError> {
        let mut report = LegacyImportReport::default();
        if legacy_dir == self.base_dir.as_path() || !legacy_dir.is_dir() {
            return Ok(report);
        }

        // AssertSqlSafe: no interpolation at all - a constant statement.
        let sql = "SELECT id, sha256, has_thumbnail FROM attachments ORDER BY id";
        let rows: Vec<(i64, String, bool)> = match &self.db {
            Db::Sqlite(pool) => {
                sqlx::query_as(sqlx::AssertSqlSafe(sql))
                    .fetch_all(pool)
                    .await
            }
            #[cfg(feature = "postgres")]
            Db::Postgres(pool) => {
                sqlx::query_as(sqlx::AssertSqlSafe(sql))
                    .fetch_all(pool)
                    .await
            }
        }
        .map_err(storage_error)?;

        for (id, sha256, has_thumbnail) in rows {
            let target = self.body_path(id);
            let body_in_place = match file_sha256(&target).await {
                Ok(Some(existing)) => judge_existing(&existing, &sha256, &mut report),
                Ok(None) => {
                    self.import_body(legacy_dir, id, &target, &sha256, &mut report)
                        .await
                }
                Err(_) => {
                    report.failed += 1;
                    false
                }
            };
            if body_in_place && has_thumbnail {
                self.import_thumbnail(legacy_dir, id, &mut report).await;
            }
        }
        Ok(report)
    }

    /// Copy one body whose target did not exist. Returns whether a body with
    /// the row's hash is in place afterwards.
    async fn import_body(
        &self,
        legacy_dir: &Path,
        id: i64,
        target: &Path,
        sha256: &str,
        report: &mut LegacyImportReport,
    ) -> bool {
        let bytes = match tokio::fs::read(legacy_dir.join(id.to_string())).await {
            Ok(bytes) => bytes,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                report.missing += 1;
                return false;
            }
            Err(_) => {
                report.failed += 1;
                return false;
            }
        };
        if sha256_hex(&bytes) != sha256 {
            report.mismatched += 1;
            return false;
        }
        match self.place_imported(target, &bytes).await {
            Ok(Placed::Committed) => {
                report.copied += 1;
                true
            }
            // Someone else created it after our check: judge what is there.
            Ok(Placed::AlreadyExists) => match file_sha256(target).await {
                Ok(Some(existing)) => judge_existing(&existing, sha256, report),
                _ => {
                    report.failed += 1;
                    false
                }
            },
            Err(_) => {
                report.failed += 1;
                false
            }
        }
    }

    /// Copy one thumbnail if it is missing. An existing thumbnail is left
    /// alone.
    async fn import_thumbnail(&self, legacy_dir: &Path, id: i64, report: &mut LegacyImportReport) {
        let target = self.thumbnail_path(id);
        match tokio::fs::try_exists(&target).await {
            Ok(true) => return,
            Ok(false) => {}
            Err(_) => {
                report.thumbnails_failed += 1;
                return;
            }
        }
        let placed = match tokio::fs::read(legacy_dir.join(format!("{id}.thumb.jpg"))).await {
            Ok(thumb) => self.place_imported(&target, &thumb).await,
            Err(err) => Err(err),
        };
        match placed {
            Ok(Placed::Committed) => report.thumbnails_copied += 1,
            Ok(Placed::AlreadyExists) => {}
            Err(_) => report.thumbnails_failed += 1,
        }
    }

    /// Put `bytes` at `target` without ever replacing an existing file (see
    /// [`Self::import_legacy_files`]).
    async fn place_imported(&self, target: &Path, bytes: &[u8]) -> std::io::Result<Placed> {
        self.place_imported_with(target, bytes, || std::future::ready(()))
            .await
    }

    /// [`Self::place_imported`] with a hook between writing the temporary
    /// file and committing it - the window a concurrent import could use.
    /// Production passes a no-op; the tests use it to interleave another
    /// import deterministically.
    async fn place_imported_with<F, Fut>(
        &self,
        target: &Path,
        bytes: &[u8],
        before_commit: F,
    ) -> std::io::Result<Placed>
    where
        F: FnOnce() -> Fut,
        Fut: std::future::Future<Output = ()>,
    {
        tokio::fs::create_dir_all(&self.base_dir).await?;
        let tmp = write_import_temp(target, bytes).await?;
        before_commit().await;
        let committed = match tokio::fs::hard_link(&tmp, target).await {
            Ok(()) => Ok(Placed::Committed),
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {
                Ok(Placed::AlreadyExists)
            }
            Err(err) => Err(err),
        };
        // The temporary name is ours alone; remove it whatever happened (on
        // success `target` keeps the data through its own link).
        let _ = tokio::fs::remove_file(&tmp).await;
        committed
    }

    /// Delete every attachment belonging to one record (attachments-plan §3.8: items
    /// deletion cleans up its attachments). Returns the number of rows
    /// deleted. Built on [`AttachmentsService::delete`] (same row-then-file
    /// ordering per attachment, one at a time) rather than a bulk `DELETE`
    /// followed by a directory scan - record-scoped attachment counts are
    /// small in practice, and reusing `delete` keeps there being exactly one
    /// place that knows how to safely remove one attachment.
    pub async fn delete_for_record(
        &self,
        resource: &str,
        resource_id: &str,
    ) -> Result<u64, BantoError> {
        let dialect = self.db.dialect();
        // AssertSqlSafe: only `dialect.placeholder(n)` (internal enum,
        // never caller input) is interpolated; `resource`/`resource_id`
        // are bound below, never placed in the SQL text.
        let sql = format!(
            "SELECT id FROM attachments WHERE resource = {} AND resource_id = {}",
            dialect.placeholder(1),
            dialect.placeholder(2),
        );
        let ids: Vec<i64> = match &self.db {
            Db::Sqlite(pool) => {
                sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
                    .bind(resource)
                    .bind(resource_id)
                    .fetch_all(pool)
                    .await
            }
            #[cfg(feature = "postgres")]
            Db::Postgres(pool) => {
                sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
                    .bind(resource)
                    .bind(resource_id)
                    .fetch_all(pool)
                    .await
            }
        }
        .map_err(storage_error)?;

        let mut deleted = 0u64;
        for id in ids {
            match self.delete(id).await {
                Ok(_) => deleted += 1,
                Err(BantoError::NotFound { .. }) => {
                    // Raced with a concurrent delete of the same row; not
                    // this call's problem.
                }
                Err(err) => return Err(err),
            }
        }
        Ok(deleted)
    }

    /// Remove the attachments of one record for good, **files first**: for
    /// each attachment the thumbnail and the body are removed, and only then
    /// its row. For a caller that repeats it until nothing is left - purging
    /// a record from the trash (Issue #1361, docs/design/trash-design.md
    /// section 7) - where [`AttachmentsService::delete_for_record`] (row
    /// first, a file that cannot be removed is logged and left behind) would
    /// lose track of a file. `now` is the caller's clock (pass
    /// `SystemTime::now()`).
    ///
    /// Two kinds of attachment keep their row, and are counted in the answer
    /// instead of failing the call:
    ///
    /// - one created less than [`PURGE_RECENT_HOURS`] before `now`: its files
    ///   are removed, the row stays. An upload writes the row first and the
    ///   file after it, so a row this young may belong to an upload that is
    ///   still writing; with the row gone, the file written afterwards would
    ///   belong to nothing. A later run removes the file again, and the row
    ///   once it is old enough;
    /// - one whose file cannot be removed, or whose row cannot be deleted
    ///   (a database failure, after its files are gone); logged to stderr,
    ///   and the attachments after it are still tried.
    ///
    /// A file that is already gone counts as removed, so a run after a
    /// partial one, or two runs at once, finish the job. The record is clean
    /// when [`RecordPurge::remaining`] is 0. An `Err` means the record's
    /// attachments could not be listed, and **nothing was removed**: what a
    /// run did remove is always in its answer.
    pub async fn purge_for_record(
        &self,
        resource: &str,
        resource_id: &str,
        now: SystemTime,
    ) -> Result<RecordPurge, BantoError> {
        let dialect = self.db.dialect();
        // AssertSqlSafe (both statements): only `dialect.placeholder(n)`
        // (internal enum, never caller input) is interpolated; every value is
        // bound.
        let select = format!(
            "SELECT id, created_at FROM attachments WHERE resource = {} AND resource_id = {} \
             ORDER BY id",
            dialect.placeholder(1),
            dialect.placeholder(2),
        );
        let rows: Vec<(i64, String)> = match &self.db {
            Db::Sqlite(pool) => {
                sqlx::query_as(sqlx::AssertSqlSafe(select))
                    .bind(resource)
                    .bind(resource_id)
                    .fetch_all(pool)
                    .await
            }
            #[cfg(feature = "postgres")]
            Db::Postgres(pool) => {
                sqlx::query_as(sqlx::AssertSqlSafe(select))
                    .bind(resource)
                    .bind(resource_id)
                    .fetch_all(pool)
                    .await
            }
        }
        .map_err(storage_error)?;

        // `created_at` is this crate's own fixed-width ISO 8601 UTC text, so
        // comparing the text compares the time. A row created exactly
        // `PURGE_RECENT_HOURS` ago is old enough.
        let recent_after = iso8601_utc_from_system_time(
            now.checked_sub(Duration::from_secs(PURGE_RECENT_HOURS * 60 * 60))
                .unwrap_or(SystemTime::UNIX_EPOCH),
        );
        let mut outcome = RecordPurge::default();
        for (id, created_at) in rows {
            if !self.remove_files(id).await {
                outcome.kept_failed += 1;
                continue;
            }
            if created_at > recent_after {
                outcome.kept_recent += 1;
                continue;
            }
            match self.delete_row(id).await {
                Ok(rows) => outcome.removed += rows,
                Err(err) => {
                    eprintln!(
                        "banto-attachments: purge removed the files of id {id} but not its row, a later run does: {err}"
                    );
                    outcome.kept_failed += 1;
                }
            }
        }
        Ok(outcome)
    }

    /// Take back one attachment that was just stored, **files first**: the
    /// thumbnail and the body are removed, and only then the row. For the
    /// wiring's second look at the parent after an upload (Issue #1361,
    /// docs/design/trash-design.md section 7): the parent went away while the
    /// file was being stored, so the attachment must not stay.
    ///
    /// `Ok(true)`: nothing of it is left (a file or a row that was already
    /// gone counts). `Ok(false)`: a file could not be removed (logged to
    /// stderr) and **the row is kept**, so the file still belongs to a row a
    /// later clean-up can find - unlike [`AttachmentsService::delete`], which
    /// removes the row first. An `Err` is a database failure; the files are
    /// gone then and the row may remain.
    pub async fn discard(&self, id: i64) -> Result<bool, BantoError> {
        if !self.remove_files(id).await {
            return Ok(false);
        }
        self.delete_row(id).await?;
        Ok(true)
    }

    /// Remove the thumbnail and the body of `id`; `false` when one of them
    /// could not be removed (a file that is not there counts as removed).
    /// The thumbnail whatever `has_thumbnail` says: the flag is written after
    /// the file, and that update may have failed.
    async fn remove_files(&self, id: i64) -> bool {
        for path in [self.thumbnail_path(id), self.body_path(id)] {
            match tokio::fs::remove_file(&path).await {
                Ok(()) => {}
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
                Err(err) => {
                    eprintln!(
                        "banto-attachments: could not remove a file of id {id}, the row is kept: {err}"
                    );
                    return false;
                }
            }
        }
        true
    }

    /// Delete the row of `id` alone (no file); how many rows went (0 or 1).
    async fn delete_row(&self, id: i64) -> Result<u64, BantoError> {
        // AssertSqlSafe: only `dialect().placeholder(1)` (internal enum,
        // never caller input) is interpolated; `id` is bound.
        let delete = format!(
            "DELETE FROM attachments WHERE id = {}",
            self.db.dialect().placeholder(1)
        );
        match &self.db {
            Db::Sqlite(pool) => sqlx::query(sqlx::AssertSqlSafe(delete))
                .bind(id)
                .execute(pool)
                .await
                .map(|r| r.rows_affected()),
            #[cfg(feature = "postgres")]
            Db::Postgres(pool) => sqlx::query(sqlx::AssertSqlSafe(delete))
                .bind(id)
                .execute(pool)
                .await
                .map(|r| r.rows_affected()),
        }
        .map_err(storage_error)
    }
}

/// How long after its creation an attachment's row is kept by
/// [`AttachmentsService::purge_for_record`] (its files are removed all the
/// same): long enough for an upload that had written the row to finish or
/// fail.
pub const PURGE_RECENT_HOURS: u64 = 24;

/// What one [`AttachmentsService::purge_for_record`] run did to a record's
/// attachments.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RecordPurge {
    /// Attachments removed, files and row.
    pub removed: u64,
    /// Rows kept because the attachment is younger than
    /// [`PURGE_RECENT_HOURS`]; their files were removed.
    pub kept_recent: u64,
    /// Rows kept because a file could not be removed, or the row itself
    /// could not be deleted.
    pub kept_failed: u64,
}

impl RecordPurge {
    /// Attachment rows the record still has: the clean-up is not done while
    /// this is not 0.
    pub fn remaining(&self) -> u64 {
        self.kept_recent + self.kept_failed
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::Cursor;

    /// A migrated, on-disk SQLite pool + fresh temp `base_dir` (NOT
    /// `:memory:` for the pool - unlike `items.rs`'s tests, this crate has
    /// no `admin-template-core::db::migrate_memory` to depend on, since that
    /// would be a backwards dependency (this crate is meant to be depended
    /// ON by `admin-template-core`, not the reverse). `:memory:` is fine
    /// here regardless (no `VACUUM INTO` involved, unlike `backup.rs`'s
    /// tests) - only the base_dir needs to be a real temp directory, since
    /// that is what attachment bodies/thumbnails are actually written to.
    ///
    /// The schema below MUST be kept in sync with
    /// `apps/admin-template/core/migrations-sqlite/0006_attachments.sql` and
    /// the `0021_attachments_sha256.sql` index - this
    /// crate cannot depend on that app crate's migrations, so it re-states
    /// the same `CREATE TABLE`/`CREATE INDEX` here instead. (This SQLite test
    /// DDL is deliberately NOT unified with the migration file: doing so would
    /// require a reverse dependency on the app crate, which conventions §"逆
    /// 依存禁止" forbids - so the duplication is kept, per PR3 item 4.)
    pub(crate) async fn service() -> (AttachmentsService, tempfile::TempDir) {
        let pool = sqlx::SqlitePool::connect("sqlite::memory:")
            .await
            .expect("connect in-memory sqlite");
        sqlx::query(
            "CREATE TABLE attachments (
                id            INTEGER PRIMARY KEY AUTOINCREMENT,
                resource      TEXT    NOT NULL,
                resource_id   TEXT    NOT NULL,
                file_name     TEXT    NOT NULL,
                mime          TEXT    NOT NULL,
                size_bytes    INTEGER NOT NULL,
                sha256        TEXT    NOT NULL,
                has_thumbnail INTEGER NOT NULL DEFAULT 0,
                created_at    TEXT    NOT NULL,
                created_by    TEXT
            )",
        )
        .execute(&pool)
        .await
        .expect("create attachments table");
        sqlx::query("CREATE INDEX idx_attachments_record ON attachments(resource, resource_id)")
            .execute(&pool)
            .await
            .expect("create index");
        sqlx::query("CREATE INDEX idx_attachments_sha256_id ON attachments(sha256, id DESC)")
            .execute(&pool)
            .await
            .expect("create digest index");

        let dir = tempfile::tempdir().expect("tempdir");
        let base_dir = dir.path().join("attachments");
        (AttachmentsService::new(Db::Sqlite(pool), base_dir), dir)
    }

    pub(crate) fn new_attachment(
        resource: &str,
        resource_id: &str,
        file_name: &str,
        bytes: Vec<u8>,
    ) -> NewAttachment {
        NewAttachment {
            resource: resource.to_string(),
            resource_id: resource_id.to_string(),
            file_name: file_name.to_string(),
            created_by: Some("tester".to_string()),
            bytes,
        }
    }

    /// A tiny `width`x`height` solid-color PNG, encoded in-memory via
    /// `image` itself - a real, decodable image fixture without checking in
    /// a binary test asset.
    fn png_bytes(width: u32, height: u32) -> Vec<u8> {
        let img = image::RgbaImage::from_pixel(width, height, image::Rgba([200, 100, 50, 255]));
        let mut out = Vec::new();
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
            .expect("encode png fixture");
        out
    }

    #[tokio::test]
    async fn upload_detects_pdf_by_magic_bytes_without_thumbnail() {
        let (svc, _dir) = service().await;
        let created = svc
            .upload(new_attachment(
                "items",
                "42",
                "a.bin",
                b"%PDF-1.7
%body"
                    .to_vec(),
            ))
            .await
            .expect("upload should succeed");
        assert_eq!(created.mime, "application/pdf");
        assert!(!created.has_thumbnail);
    }

    #[tokio::test]
    async fn upload_pdf_magic_requires_the_dash() {
        let (svc, _dir) = service().await;
        let created = svc
            .upload(new_attachment(
                "items",
                "42",
                "a.pdf",
                b"%PDF1.7 not quite".to_vec(),
            ))
            .await
            .expect("upload should succeed");
        assert_eq!(created.mime, DEFAULT_MIME);
    }

    // --- upload / list / read round trip ------------------------------------

    #[tokio::test]
    async fn upload_list_read_body_round_trips_a_non_image_file() {
        let (svc, _dir) = service().await;
        let bytes = b"hello, this is a plain text attachment".to_vec();

        let created = svc
            .upload(new_attachment("items", "42", "notes.txt", bytes.clone()))
            .await
            .expect("upload should succeed");
        assert_eq!(created.resource, "items");
        assert_eq!(created.resource_id, "42");
        assert_eq!(created.file_name, "notes.txt");
        assert_eq!(created.mime, DEFAULT_MIME);
        assert_eq!(created.size_bytes as usize, bytes.len());
        assert_eq!(created.sha256, sha256_hex(&bytes));
        assert!(!created.has_thumbnail);
        assert!(!created.created_at.is_empty());

        let listed = svc.list_for_record("items", "42").await.unwrap();
        assert_eq!(listed, vec![created.clone()]);

        let (meta, read_bytes) = svc.read_body(created.id).await.unwrap();
        assert_eq!(meta, created);
        assert_eq!(read_bytes, bytes);
    }

    #[tokio::test]
    async fn list_for_record_is_newest_first_and_scoped_to_the_record() {
        let (svc, _dir) = service().await;
        let a = svc
            .upload(new_attachment("items", "1", "a.txt", b"a".to_vec()))
            .await
            .unwrap();
        let b = svc
            .upload(new_attachment("items", "1", "b.txt", b"b".to_vec()))
            .await
            .unwrap();
        svc.upload(new_attachment("items", "2", "other.txt", b"c".to_vec()))
            .await
            .unwrap();

        let listed = svc.list_for_record("items", "1").await.unwrap();
        assert_eq!(listed.len(), 2);
        // Newest (highest id, since these all land in the same second)
        // first.
        assert_eq!(listed[0].id, b.id);
        assert_eq!(listed[1].id, a.id);
    }

    #[tokio::test]
    async fn get_missing_id_is_not_found() {
        let (svc, _dir) = service().await;
        let err = svc.get(999).await.unwrap_err();
        assert!(
            matches!(err, BantoError::NotFound { resource, id } if resource == "attachments" && id == "999")
        );
    }

    // --- image thumbnails ----------------------------------------------------

    #[tokio::test]
    async fn small_image_upload_generates_a_thumbnail() {
        let (svc, _dir) = service().await;
        let png = png_bytes(64, 64);

        let created = svc
            .upload(new_attachment("items", "1", "photo.png", png))
            .await
            .unwrap();
        assert_eq!(created.mime, "image/png");
        assert!(created.has_thumbnail);

        let thumb = svc.read_thumbnail(created.id).await.unwrap();
        // JPEG magic bytes: FF D8 FF.
        assert_eq!(&thumb[0..3], &[0xFF, 0xD8, 0xFF]);

        let decoded = image::load_from_memory(&thumb).expect("thumbnail must decode");
        let (w, h) = decoded.dimensions();
        assert!(w.max(h) <= THUMBNAIL_MAX_EDGE);
    }

    #[tokio::test]
    async fn thumbnail_flag_update_failure_does_not_fail_the_upload() {
        let (svc, dir) = service().await;
        sqlx::query(
            "CREATE TRIGGER fail_thumb BEFORE UPDATE OF has_thumbnail ON attachments              BEGIN SELECT RAISE(ABORT, 'injected'); END",
        )
        .execute(svc.db.as_sqlite().expect("sqlite"))
        .await
        .unwrap();
        let png = png_bytes(64, 64);
        let created = svc
            .upload(new_attachment("items", "1", "photo.png", png.clone()))
            .await
            .expect("upload must succeed despite the flag update failing");
        assert!(!created.has_thumbnail);
        let listed = svc.list_for_record("items", "1").await.unwrap();
        assert_eq!(listed, vec![created.clone()]);
        let (_, body) = svc.read_body(created.id).await.unwrap();
        assert_eq!(body, png);
        assert!(!dir
            .path()
            .join("attachments")
            .join(format!("{}.thumb.jpg", created.id))
            .exists());
        assert!(matches!(
            svc.read_thumbnail(created.id).await.unwrap_err(),
            BantoError::NotFound { .. }
        ));
    }

    #[tokio::test]
    async fn oversized_image_is_shrunk_to_the_long_edge_limit() {
        let (svc, _dir) = service().await;
        let png = png_bytes(1000, 400); // long edge 1000 >> 256

        let created = svc
            .upload(new_attachment("items", "1", "big.png", png))
            .await
            .unwrap();
        assert!(created.has_thumbnail);

        let thumb = svc.read_thumbnail(created.id).await.unwrap();
        let decoded = image::load_from_memory(&thumb).unwrap();
        let (w, h) = decoded.dimensions();
        assert_eq!(w, THUMBNAIL_MAX_EDGE); // long edge scaled down to exactly the cap
        assert!(h < 400); // aspect ratio preserved, short edge shrunk proportionally
    }

    #[tokio::test]
    async fn non_image_upload_has_no_thumbnail() {
        let (svc, _dir) = service().await;
        let created = svc
            .upload(new_attachment(
                "items",
                "1",
                "data.bin",
                b"not an image at all".to_vec(),
            ))
            .await
            .unwrap();
        assert_eq!(created.mime, DEFAULT_MIME);
        assert!(!created.has_thumbnail);

        let err = svc.read_thumbnail(created.id).await.unwrap_err();
        assert!(matches!(err, BantoError::NotFound { .. }));
    }

    #[tokio::test]
    async fn corrupt_image_upload_succeeds_without_a_thumbnail() {
        let (svc, _dir) = service().await;
        // Real PNG magic bytes, followed by garbage - passes magic-byte
        // detection (so `mime` is set) but fails to actually decode.
        let mut bytes = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        bytes.extend_from_slice(&[0u8; 32]);

        let created = svc
            .upload(new_attachment("items", "1", "broken.png", bytes))
            .await
            .expect("a corrupt image must still upload successfully");
        assert_eq!(created.mime, "image/png");
        assert!(!created.has_thumbnail);
    }

    // --- validation ------------------------------------------------------------

    #[tokio::test]
    async fn upload_rejects_empty_bytes() {
        let (svc, _dir) = service().await;
        let err = svc
            .upload(new_attachment("items", "1", "empty.txt", Vec::new()))
            .await
            .unwrap_err();
        assert!(matches!(err, BantoError::Validation { .. }));
    }

    #[tokio::test]
    async fn upload_rejects_bytes_over_the_max_size() {
        let (svc, _dir) = service().await;
        let bytes = vec![0u8; MAX_ATTACHMENT_BYTES + 1];
        let err = svc
            .upload(new_attachment("items", "1", "huge.bin", bytes))
            .await
            .unwrap_err();
        assert!(matches!(err, BantoError::Validation { .. }));
    }

    #[tokio::test]
    async fn upload_rejects_unsafe_file_names() {
        let (svc, _dir) = service().await;
        for bad in [
            "../secret.txt",
            "a/b.txt",
            "a\\b.txt",
            "..",
            "a\u{0007}b.txt",
        ] {
            let err = svc
                .upload(new_attachment("items", "1", bad, b"x".to_vec()))
                .await
                .unwrap_err();
            assert!(
                matches!(err, BantoError::Validation { .. }),
                "expected Validation for file_name {bad:?}, got {err:?}"
            );
        }
    }

    #[tokio::test]
    async fn upload_rejects_empty_file_name() {
        let (svc, _dir) = service().await;
        let err = svc
            .upload(new_attachment("items", "1", "", b"x".to_vec()))
            .await
            .unwrap_err();
        assert!(matches!(err, BantoError::Validation { .. }));
    }

    #[tokio::test]
    async fn upload_rejects_file_name_over_256_chars() {
        let (svc, _dir) = service().await;
        let long_name = format!("{}.txt", "a".repeat(300));
        let err = svc
            .upload(new_attachment("items", "1", &long_name, b"x".to_vec()))
            .await
            .unwrap_err();
        assert!(matches!(err, BantoError::Validation { .. }));
    }

    // --- delete ------------------------------------------------------------

    #[tokio::test]
    async fn delete_removes_the_row_and_its_files() {
        let (svc, _dir) = service().await;
        let created = svc
            .upload(new_attachment("items", "1", "photo.png", png_bytes(64, 64)))
            .await
            .unwrap();
        assert!(svc.body_path(created.id).exists());
        assert!(svc.thumbnail_path(created.id).exists());

        let deleted = svc.delete(created.id).await.expect("delete should succeed");
        assert_eq!(deleted, created);

        assert!(!svc.body_path(created.id).exists());
        assert!(!svc.thumbnail_path(created.id).exists());
        let err = svc.get(created.id).await.unwrap_err();
        assert!(matches!(err, BantoError::NotFound { .. }));
    }

    #[tokio::test]
    async fn delete_missing_id_is_not_found() {
        let (svc, _dir) = service().await;
        let err = svc.delete(999).await.unwrap_err();
        assert!(matches!(err, BantoError::NotFound { .. }));
    }

    #[tokio::test]
    async fn delete_for_record_removes_only_that_records_attachments() {
        let (svc, _dir) = service().await;
        svc.upload(new_attachment("items", "1", "a.txt", b"a".to_vec()))
            .await
            .unwrap();
        svc.upload(new_attachment("items", "1", "b.txt", b"b".to_vec()))
            .await
            .unwrap();
        svc.upload(new_attachment("items", "2", "c.txt", b"c".to_vec()))
            .await
            .unwrap();

        let count = svc.delete_for_record("items", "1").await.unwrap();
        assert_eq!(count, 2);
        assert!(svc.list_for_record("items", "1").await.unwrap().is_empty());
        assert_eq!(svc.list_for_record("items", "2").await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn delete_for_record_with_no_attachments_is_zero() {
        let (svc, _dir) = service().await;
        let count = svc.delete_for_record("items", "999").await.unwrap();
        assert_eq!(count, 0);
    }

    /// A clock past every test attachment's first day.
    fn a_day_later() -> SystemTime {
        SystemTime::now() + Duration::from_secs((PURGE_RECENT_HOURS + 1) * 60 * 60)
    }

    async fn set_created_at(svc: &AttachmentsService, id: i64, created_at: &str) {
        let pool = svc.db.as_sqlite().expect("a SQLite fixture");
        sqlx::query("UPDATE attachments SET created_at = ? WHERE id = ?")
            .bind(created_at)
            .bind(id)
            .execute(pool)
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn purge_for_record_removes_files_then_rows_of_that_record_only() {
        let (svc, _dir) = service().await;
        let photo = svc
            .upload(new_attachment("items", "1", "photo.png", png_bytes(64, 64)))
            .await
            .unwrap();
        assert!(photo.has_thumbnail);
        let note = svc
            .upload(new_attachment("items", "1", "a.txt", b"a".to_vec()))
            .await
            .unwrap();
        let other = svc
            .upload(new_attachment("items", "2", "b.txt", b"b".to_vec()))
            .await
            .unwrap();
        // A file that is already gone counts as removed.
        std::fs::remove_file(svc.body_path(note.id)).unwrap();

        let done = svc
            .purge_for_record("items", "1", a_day_later())
            .await
            .unwrap();
        assert_eq!(
            done,
            RecordPurge {
                removed: 2,
                kept_recent: 0,
                kept_failed: 0
            }
        );
        assert_eq!(done.remaining(), 0);
        assert!(svc.list_for_record("items", "1").await.unwrap().is_empty());
        assert!(!svc.body_path(photo.id).exists());
        assert!(!svc.thumbnail_path(photo.id).exists());
        // The other record is untouched; a second run has nothing to do.
        assert_eq!(svc.read_body(other.id).await.unwrap().1, b"b");
        for record in ["1", "999"] {
            let again = svc
                .purge_for_record("items", record, a_day_later())
                .await
                .unwrap();
            assert_eq!(again, RecordPurge::default());
        }
    }

    /// An attachment younger than `PURGE_RECENT_HOURS` loses its files and
    /// keeps its row (an upload may still be writing the file); a later run
    /// removes a file written since, and the row once it is old enough.
    /// Exactly the period is old enough; one second less is not.
    #[tokio::test]
    async fn purge_for_record_keeps_the_row_of_a_recent_attachment() {
        let (svc, _dir) = service().await;
        let recent = svc
            .upload(new_attachment("items", "1", "photo.png", png_bytes(64, 64)))
            .await
            .unwrap();
        let old = svc
            .upload(new_attachment("items", "1", "a.txt", b"a".to_vec()))
            .await
            .unwrap();
        // 2026-01-01T00:00:00Z is 1_767_225_600.
        set_created_at(&svc, recent.id, "2026-01-01T00:00:00Z").await;
        set_created_at(&svc, old.id, "2025-12-31T00:00:00Z").await;
        let created = 1_767_225_600_u64;
        let period = PURGE_RECENT_HOURS * 60 * 60;
        let at = |seconds: u64| SystemTime::UNIX_EPOCH + Duration::from_secs(seconds);

        let first = svc
            .purge_for_record("items", "1", at(created + period - 1))
            .await
            .unwrap();
        assert_eq!(
            first,
            RecordPurge {
                removed: 1,
                kept_recent: 1,
                kept_failed: 0
            }
        );
        assert_eq!(first.remaining(), 1);
        let left = svc.list_for_record("items", "1").await.unwrap();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].id, recent.id);
        assert!(!svc.body_path(recent.id).exists());
        assert!(!svc.thumbnail_path(recent.id).exists());

        // The upload that owned the row writes its file after the purge ran.
        std::fs::write(svc.body_path(recent.id), b"late").unwrap();
        let second = svc
            .purge_for_record("items", "1", at(created + period - 1))
            .await
            .unwrap();
        assert_eq!(second.kept_recent, 1);
        assert!(!svc.body_path(recent.id).exists());

        std::fs::write(svc.body_path(recent.id), b"late again").unwrap();
        let last = svc
            .purge_for_record("items", "1", at(created + period))
            .await
            .unwrap();
        assert_eq!(
            last,
            RecordPurge {
                removed: 1,
                kept_recent: 0,
                kept_failed: 0
            }
        );
        assert!(svc.list_for_record("items", "1").await.unwrap().is_empty());
        assert!(!svc.body_path(recent.id).exists());
    }

    /// A file that cannot be removed keeps its row (so the file is not lost
    /// track of), the rest of the record still goes, and a later run
    /// finishes. The body is replaced by a non-empty directory: removing it
    /// as a file fails on Windows and on Linux alike.
    #[tokio::test]
    async fn purge_for_record_keeps_the_row_of_a_file_it_cannot_remove() {
        let (svc, _dir) = service().await;
        let stuck = svc
            .upload(new_attachment("items", "1", "photo.png", png_bytes(64, 64)))
            .await
            .unwrap();
        let fine = svc
            .upload(new_attachment("items", "1", "a.txt", b"a".to_vec()))
            .await
            .unwrap();
        let body = svc.body_path(stuck.id);
        std::fs::remove_file(&body).unwrap();
        std::fs::create_dir(&body).unwrap();
        std::fs::write(body.join("keep"), b"x").unwrap();

        // The same twice: the stuck one stays, the other went the first time.
        for removed in [1, 0] {
            let run = svc
                .purge_for_record("items", "1", a_day_later())
                .await
                .unwrap();
            assert_eq!(
                run,
                RecordPurge {
                    removed,
                    kept_recent: 0,
                    kept_failed: 1
                }
            );
            let left = svc.list_for_record("items", "1").await.unwrap();
            assert_eq!(left.len(), 1, "{left:?}");
            assert_eq!(left[0].id, stuck.id);
        }
        assert!(!svc.body_path(fine.id).exists());

        // Once the obstacle is gone, the next run finishes.
        std::fs::remove_dir_all(&body).unwrap();
        let done = svc
            .purge_for_record("items", "1", a_day_later())
            .await
            .unwrap();
        assert_eq!((done.removed, done.remaining()), (1, 0));
        assert!(svc.list_for_record("items", "1").await.unwrap().is_empty());
        assert!(!svc.thumbnail_path(stuck.id).exists());
    }

    /// One row that cannot be deleted (a database failure) hides neither what
    /// was removed before it nor what is removed after it, and is counted as
    /// left; the next run takes it.
    #[tokio::test]
    async fn purge_counts_what_it_removed_when_one_row_cannot_be_deleted() {
        let (svc, _dir) = service().await;
        let mut ids = Vec::new();
        for name in ["a.txt", "b.txt", "c.txt"] {
            ids.push(
                svc.upload(new_attachment("items", "1", name, b"x".to_vec()))
                    .await
                    .unwrap()
                    .id,
            );
        }
        let pool = svc.db.as_sqlite().unwrap();
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "CREATE TRIGGER stuck BEFORE DELETE ON attachments WHEN OLD.id = {} \
             BEGIN SELECT RAISE(ABORT, 'stuck'); END",
            ids[1]
        )))
        .execute(pool)
        .await
        .unwrap();
        let later = SystemTime::now() + Duration::from_secs((PURGE_RECENT_HOURS + 1) * 60 * 60);
        let first = svc.purge_for_record("items", "1", later).await.unwrap();
        assert_eq!(
            first,
            RecordPurge {
                removed: 2,
                kept_recent: 0,
                kept_failed: 1
            }
        );
        assert_eq!(first.remaining(), 1);
        assert!(!svc.body_path(ids[1]).exists());
        sqlx::query("DROP TRIGGER stuck")
            .execute(pool)
            .await
            .unwrap();
        let second = svc.purge_for_record("items", "1", later).await.unwrap();
        assert_eq!((second.removed, second.remaining()), (1, 0));
    }

    /// `discard` takes a stored attachment back, files first; when a file
    /// cannot be removed the row stays (and the other attachments are not
    /// touched). An id that is already gone is fine.
    #[tokio::test]
    async fn discard_removes_files_then_the_row_and_keeps_the_row_of_a_stuck_file() {
        let (svc, _dir) = service().await;
        let gone = svc
            .upload(new_attachment("items", "1", "photo.png", png_bytes(64, 64)))
            .await
            .unwrap();
        let other = svc
            .upload(new_attachment("items", "1", "a.txt", b"a".to_vec()))
            .await
            .unwrap();
        assert!(svc.thumbnail_path(gone.id).exists());
        assert!(svc.discard(gone.id).await.unwrap());
        assert!(!svc.body_path(gone.id).exists());
        assert!(!svc.thumbnail_path(gone.id).exists());
        assert!(matches!(
            svc.get(gone.id).await,
            Err(BantoError::NotFound { .. })
        ));
        assert!(svc.discard(gone.id).await.unwrap(), "already gone");
        assert!(svc.body_path(other.id).exists());

        let stuck = svc
            .upload(new_attachment("items", "1", "b.txt", b"b".to_vec()))
            .await
            .unwrap();
        let body = svc.body_path(stuck.id);
        std::fs::remove_file(&body).unwrap();
        std::fs::create_dir(&body).unwrap();
        std::fs::write(body.join("keep"), b"x").unwrap();
        assert!(!svc.discard(stuck.id).await.unwrap());
        assert_eq!(svc.get(stuck.id).await.unwrap().id, stuck.id);
        std::fs::remove_dir_all(&body).unwrap();
        assert!(svc.discard(stuck.id).await.unwrap());
        let left = svc.list_for_record("items", "1").await.unwrap();
        assert_eq!(left.len(), 1, "{left:?}");
        assert_eq!(left[0].id, other.id);
    }

    /// `delete_for_record` is unchanged: the row goes even when the file
    /// cannot be removed.
    #[tokio::test]
    async fn delete_for_record_still_removes_the_row_when_a_file_cannot_be_removed() {
        let (svc, _dir) = service().await;
        let stuck = svc
            .upload(new_attachment("items", "1", "a.txt", b"a".to_vec()))
            .await
            .unwrap();
        let body = svc.body_path(stuck.id);
        std::fs::remove_file(&body).unwrap();
        std::fs::create_dir(&body).unwrap();
        assert_eq!(svc.delete_for_record("items", "1").await.unwrap(), 1);
        assert!(svc.list_for_record("items", "1").await.unwrap().is_empty());
        assert!(body.exists());
    }

    #[tokio::test]
    async fn identical_uploads_share_the_body_until_last_delete() {
        let (svc, _dir) = service().await;
        let mut uploads = Vec::new();
        for n in 0..10 {
            let svc = svc.clone();
            uploads.push(tokio::spawn(async move {
                svc.upload(new_attachment(
                    "items",
                    &n.to_string(),
                    "part.pdf",
                    b"%PDF-drawing".to_vec(),
                ))
                .await
                .unwrap()
            }));
        }
        let mut rows = Vec::new();
        for upload in uploads {
            rows.push(upload.await.unwrap());
        }
        let last = rows.pop().unwrap();
        let path = svc.body_path(last.id);
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            assert_eq!(std::fs::metadata(&path).unwrap().nlink(), 10);
        }
        for row in rows {
            svc.delete(row.id).await.unwrap();
            assert!(!svc.body_path(row.id).exists());
        }
        assert_eq!(svc.read_body(last.id).await.unwrap().1, b"%PDF-drawing");
        svc.delete(last.id).await.unwrap();
        assert!(!path.exists());
    }

    #[tokio::test]
    async fn stale_hash_does_not_share_a_corrupted_body_or_replace_an_existing_path() {
        let (svc, _dir) = service().await;
        let upload = || new_attachment("items", "1", "part", b"good".to_vec());
        let first = svc.upload(upload()).await.unwrap();
        std::fs::write(svc.body_path(first.id), b"oops").unwrap();
        let second = svc.upload(upload()).await.unwrap();
        assert_eq!(svc.read_body(second.id).await.unwrap().1, b"good");
        assert_eq!(std::fs::read(svc.body_path(first.id)).unwrap(), b"oops");

        let taken = svc.body_path(second.id + 1);
        std::fs::write(&taken, b"taken").unwrap();
        assert!(svc.upload(upload()).await.is_err());
        assert_eq!(std::fs::read(taken).unwrap(), b"taken");
        assert_eq!(svc.list_for_record("items", "1").await.unwrap().len(), 2);
    }

    #[tokio::test]
    async fn deleting_the_source_during_upload_keeps_the_new_copy_readable() {
        let (svc, _dir) = service().await;
        let first = svc
            .upload(new_attachment("items", "1", "a", b"body".to_vec()))
            .await
            .unwrap();
        let second = new_attachment("items", "2", "b", b"body".to_vec());
        let (deleted, uploaded) = tokio::join!(svc.delete(first.id), svc.upload(second));
        deleted.unwrap();
        let second = uploaded.unwrap();
        assert_eq!(svc.read_body(second.id).await.unwrap().1, b"body");
        assert!(!svc.body_path(first.id).exists());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_symlink_is_not_a_candidate_for_sharing() {
        let (svc, dir) = service().await;
        let first = svc
            .upload(new_attachment("items", "1", "a", b"body".to_vec()))
            .await
            .unwrap();
        let moved = dir.path().join("outside");
        std::fs::rename(svc.body_path(first.id), &moved).unwrap();
        std::os::unix::fs::symlink(&moved, svc.body_path(first.id)).unwrap();
        let second = svc
            .upload(new_attachment("items", "2", "b", b"body".to_vec()))
            .await
            .unwrap();
        std::fs::remove_file(moved).unwrap();
        assert_eq!(svc.read_body(second.id).await.unwrap().1, b"body");
    }

    // --- Issue #208: no overwrite, legacy import ------------------------------

    #[tokio::test]
    async fn upload_refuses_to_overwrite_an_existing_body_file() {
        let (svc, _dir) = service().await;
        // Another database sharing this directory already stored its id 1.
        std::fs::create_dir_all(&svc.base_dir).unwrap();
        std::fs::write(svc.body_path(1), b"belongs to another database").unwrap();

        let err = svc
            .upload(new_attachment("items", "1", "mine.txt", b"mine".to_vec()))
            .await
            .expect_err("upload must not overwrite an existing body");
        assert!(matches!(err, BantoError::Other(_)), "{err:?}");

        assert_eq!(
            std::fs::read(svc.body_path(1)).unwrap(),
            b"belongs to another database"
        );
        // The row does not outlive the failed write.
        assert!(svc.list_for_record("items", "1").await.unwrap().is_empty());
        // Ids are not reused, so the next upload gets a fresh one and works.
        let next = svc
            .upload(new_attachment("items", "1", "mine.txt", b"mine".to_vec()))
            .await
            .unwrap();
        assert_ne!(next.id, 1);
        assert_eq!(svc.read_body(next.id).await.unwrap().1, b"mine");
    }

    /// Uploads through a service pointed at `legacy` (the old layout), then
    /// returns a service over the same DB pointed at a fresh `base_dir`.
    async fn legacy_fixture() -> (
        AttachmentsService,
        AttachmentsService,
        PathBuf,
        Vec<AttachmentMeta>,
        tempfile::TempDir,
    ) {
        let (old, dir) = service().await;
        let legacy = old.base_dir.clone();
        let text = old
            .upload(new_attachment("items", "1", "a.txt", b"alpha".to_vec()))
            .await
            .unwrap();
        let image = old
            .upload(new_attachment("items", "1", "p.png", png_bytes(32, 32)))
            .await
            .unwrap();
        assert!(image.has_thumbnail);
        let new = AttachmentsService::new(old.db.clone(), dir.path().join("new-root").join("db"));
        (old, new, legacy, vec![text, image], dir)
    }

    fn files_in(dir: &Path) -> Vec<(String, Vec<u8>)> {
        let mut files: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .map(|entry| {
                let entry = entry.unwrap();
                (
                    entry.file_name().to_string_lossy().into_owned(),
                    std::fs::read(entry.path()).unwrap(),
                )
            })
            .collect();
        files.sort();
        files
    }

    #[tokio::test]
    async fn import_legacy_files_copies_verified_files_and_keeps_the_originals() {
        let (_old, new, legacy, created, _dir) = legacy_fixture().await;
        let before = files_in(&legacy);

        let report = new.import_legacy_files(&legacy).await.unwrap();
        assert_eq!(
            report,
            LegacyImportReport {
                copied: 2,
                thumbnails_copied: 1,
                ..LegacyImportReport::default()
            }
        );
        assert_eq!(new.read_body(created[0].id).await.unwrap().1, b"alpha");
        assert_eq!(
            new.read_body(created[1].id).await.unwrap().1,
            png_bytes(32, 32)
        );
        assert_eq!(
            new.read_thumbnail(created[1].id).await.unwrap(),
            std::fs::read(legacy.join(format!("{}.thumb.jpg", created[1].id))).unwrap()
        );
        // The originals are untouched, and no temporary file is left behind.
        assert_eq!(files_in(&legacy), before);
        assert!(files_in(&new.base_dir)
            .iter()
            .all(|(name, _)| !name.ends_with(".tmp")));

        // Running it again (every startup does) changes nothing.
        let again = new.import_legacy_files(&legacy).await.unwrap();
        assert_eq!(
            again,
            LegacyImportReport {
                already_present: 2,
                ..LegacyImportReport::default()
            }
        );
    }

    #[tokio::test]
    async fn import_legacy_files_skips_a_file_that_belongs_to_another_database() {
        let (_old, new, legacy, created, _dir) = legacy_fixture().await;
        // Another database sharing the legacy directory overwrote id 1's body.
        std::fs::write(legacy.join(created[0].id.to_string()), b"not ours").unwrap();

        let report = new.import_legacy_files(&legacy).await.unwrap();
        assert_eq!(report.copied, 1);
        assert_eq!(report.mismatched, 1);
        assert_eq!(report.not_imported(), 1);
        assert!(!new.body_path(created[0].id).exists());
        assert_eq!(
            std::fs::read(legacy.join(created[0].id.to_string())).unwrap(),
            b"not ours"
        );
    }

    #[tokio::test]
    async fn import_legacy_files_failure_leaves_the_originals_in_place() {
        let (old, _new, legacy, created, dir) = legacy_fixture().await;
        let before = files_in(&legacy);
        // The new root's parent is a regular file, so nothing can be written.
        let blocker = dir.path().join("blocker");
        std::fs::write(&blocker, b"").unwrap();
        let broken = AttachmentsService::new(old.db.clone(), blocker.join("db"));

        let report = broken.import_legacy_files(&legacy).await.unwrap();
        assert_eq!(report.copied, 0);
        assert_eq!(report.failed, 2);
        assert_eq!(files_in(&legacy), before);

        // Once the destination is fixed, a later run imports everything.
        let fixed = AttachmentsService::new(old.db.clone(), dir.path().join("fixed"));
        let report = fixed.import_legacy_files(&legacy).await.unwrap();
        assert_eq!(report.copied, 2);
        assert_eq!(fixed.read_body(created[0].id).await.unwrap().1, b"alpha");
    }

    fn body_hash(svc: &AttachmentsService, id: i64) -> String {
        sha256_hex(&std::fs::read(svc.body_path(id)).unwrap())
    }

    /// Review of #233 (1): another import writes its temporary file for the
    /// same target and dies half-way, inside our write -> commit window. Our
    /// commit must still land exactly the bytes whose hash matched the row.
    #[tokio::test]
    async fn import_commit_is_not_corrupted_by_a_concurrent_import_that_dies_half_way() {
        let (_old, new, legacy, created, _dir) = legacy_fixture().await;
        let id = created[1].id; // the PNG: big enough to cut in half
        let bytes = std::fs::read(legacy.join(id.to_string())).unwrap();
        let target = new.body_path(id);

        let placed = new
            .place_imported_with(&target, &bytes, || async {
                // The other import: writes the first half, then stops.
                let _stray = write_import_temp(&target, &bytes[..bytes.len() / 2])
                    .await
                    .expect("the other import's temporary file");
            })
            .await
            .unwrap();
        assert_eq!(placed, Placed::Committed);
        assert_eq!(body_hash(&new, id), created[1].sha256);

        // A later run sees the correct body and changes nothing.
        let report = new.import_legacy_files(&legacy).await.unwrap();
        assert_eq!(report.existing_mismatched, 0);
        assert_eq!(report.not_imported(), 0);
        assert_eq!(body_hash(&new, id), created[1].sha256);
    }

    /// Review of #233 (1): a file that appears at the target between our
    /// check and our commit is never replaced, and a later run reports it
    /// instead of trusting its mere existence.
    #[tokio::test]
    async fn import_never_replaces_a_target_that_appears_before_the_commit() {
        let (_old, new, legacy, created, _dir) = legacy_fixture().await;
        let id = created[0].id;
        let bytes = std::fs::read(legacy.join(id.to_string())).unwrap();
        let target = new.body_path(id);

        let placed = new
            .place_imported_with(&target, &bytes, || async {
                std::fs::write(&target, b"written by someone else").unwrap();
            })
            .await
            .unwrap();
        assert_eq!(placed, Placed::AlreadyExists);
        assert_eq!(std::fs::read(&target).unwrap(), b"written by someone else");

        let report = new.import_legacy_files(&legacy).await.unwrap();
        assert_eq!(report.existing_mismatched, 1);
        assert_eq!(report.already_present, 0);
        assert_eq!(report.copied, 1); // the other row
        assert_eq!(std::fs::read(&target).unwrap(), b"written by someone else");
        // No temporary file of ours survives.
        assert!(files_in(&new.base_dir)
            .iter()
            .all(|(name, _)| !name.ends_with(".tmp")));
    }

    /// Review of #233 (1): several imports into the same directory at once -
    /// every committed body has the row's hash, each row is copied exactly
    /// once, and nothing is left half-written.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn concurrent_imports_commit_every_body_exactly_once_with_the_right_hash() {
        let (old, dir) = service().await;
        let legacy = old.base_dir.clone();
        let mut created = Vec::new();
        for n in 0..20u8 {
            let bytes: Vec<u8> = (0..4096u32).map(|i| (i as u8) ^ n).collect();
            created.push(
                old.upload(new_attachment("items", "1", "f.bin", bytes))
                    .await
                    .unwrap(),
            );
        }
        let root = dir.path().join("new");
        let imports: Vec<_> = (0..4)
            .map(|_| {
                let svc = AttachmentsService::new(old.db.clone(), root.clone());
                let legacy = legacy.clone();
                tokio::spawn(async move { svc.import_legacy_files(&legacy).await.unwrap() })
            })
            .collect();
        let mut copied = 0;
        for import in imports {
            let report = import.await.unwrap();
            assert_eq!(report.not_imported(), 0, "{report:?}");
            assert_eq!(report.copied + report.already_present, 20, "{report:?}");
            copied += report.copied;
        }
        assert_eq!(copied, 20);
        let new = AttachmentsService::new(old.db.clone(), root);
        for meta in &created {
            assert_eq!(body_hash(&new, meta.id), meta.sha256);
        }
        assert!(files_in(&new.base_dir)
            .iter()
            .all(|(name, _)| !name.ends_with(".tmp")));
    }

    /// Review of #233 (2): body copied, thumbnail failed -> fix the cause ->
    /// the next run copies the thumbnail without touching the body.
    #[tokio::test]
    async fn a_missing_thumbnail_is_retried_after_its_body_was_imported() {
        let (_old, new, legacy, created, _dir) = legacy_fixture().await;
        let image = &created[1];
        let thumb_name = format!("{}.thumb.jpg", image.id);
        let parked = legacy.join("parked-thumb");
        std::fs::rename(legacy.join(&thumb_name), &parked).unwrap();

        let first = new.import_legacy_files(&legacy).await.unwrap();
        assert_eq!(first.copied, 2);
        assert_eq!(first.thumbnails_failed, 1);
        assert!(matches!(
            new.read_thumbnail(image.id).await,
            Err(BantoError::NotFound { .. })
        ));
        let body_before = std::fs::read(new.body_path(image.id)).unwrap();

        std::fs::rename(&parked, legacy.join(&thumb_name)).unwrap();
        let second = new.import_legacy_files(&legacy).await.unwrap();
        assert_eq!(second.already_present, 2);
        assert_eq!(second.thumbnails_copied, 1);
        assert_eq!(second.thumbnails_failed, 0);
        assert_eq!(
            new.read_thumbnail(image.id).await.unwrap(),
            std::fs::read(legacy.join(&thumb_name)).unwrap()
        );
        assert_eq!(std::fs::read(new.body_path(image.id)).unwrap(), body_before);
    }

    #[tokio::test]
    async fn import_legacy_files_is_a_no_op_without_a_legacy_directory() {
        let (svc, dir) = service().await;
        let report = svc
            .import_legacy_files(&dir.path().join("does-not-exist"))
            .await
            .unwrap();
        assert_eq!(report, LegacyImportReport::default());
        let same = svc
            .import_legacy_files(&svc.base_dir.clone())
            .await
            .unwrap();
        assert_eq!(same, LegacyImportReport::default());
    }

    // --- ISO 8601 formatter --------------------------------------------------

    #[test]
    fn iso_datetime_formats_known_values() {
        assert_eq!(
            iso8601_utc_from_system_time(SystemTime::UNIX_EPOCH),
            "1970-01-01T00:00:00Z"
        );
        assert_eq!(
            iso8601_utc_from_system_time(
                SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(86_400 + 3661)
            ),
            "1970-01-02T01:01:01Z"
        );
        // 2024-02-29 00:00:00Z is a leap-day boundary: 19782 days since
        // epoch (2024 is divisible by 4 and not by 100).
        assert_eq!(
            iso8601_utc_from_system_time(
                SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(19_782 * 86_400)
            ),
            "2024-02-29T00:00:00Z"
        );
        // 2000-02-29 is a leap-day boundary in a century year that IS
        // divisible by 400 (so still a leap year, unlike 1900/2100).
        assert_eq!(
            iso8601_utc_from_system_time(
                SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(11_016 * 86_400)
            ),
            "2000-02-29T00:00:00Z"
        );
    }
}
