//! 発行元のサービス（[ADR-0042]、Issue #1195 段 B2a）。feature `identity`（既定で off）の内側。
//!
//! 利用者とパスワードを持つアプリ（発行元）が、参加のアプリへ署名つきの証明を出す側。
//! [`UsersService`] の上に載り、形・署名・規則は `banto-identity` に任せる。ここが持つのは IO:
//!
//! - **参加のアプリの登録と資格**（[`IssuerService::register_app`] ほか）: 登録のときにアプリごとの秘密を
//!   発行し、**ハッシュだけ**を表 `identity_apps` に持つ。資格と `aud` は 1 対 1 で、発行元への要求
//!   （証明を頼む・見直し・権限の一覧を届ける）は、どれも秘密から `aud` を引く。要求が `aud` を名乗る
//!   欄は無いので、資格の無いアプリはその `aud` を名乗れない。
//! - **アプリごとの権限の一覧**（[`IssuerService::deliver_permissions`]）: 参加のアプリが自分の
//!   `PermissionCatalog` を届ける。名前の先頭の区切りが `aud` の種類と同じものだけを受ける。
//! - **証明を出す**（[`IssuerService::login`]）・**見直す**（[`IssuerService::review`]）。
//! - **鍵の一覧と鎖・`igen`**（[`IssuerService::key_list`] ほか）。秘密は DB の外（[`IssuerKeyStore`]）。
//! - **ログインの失敗の上限**（[`IssuerThrottlePolicy`]）。パスワードのハッシュの前に掛ける。
//!
//! # ロールと権限
//!
//! ロールは全アプリ共通の 1 つ（`users.role`）を、証明の「この宛先でのロール」に載せる。権限は今の
//! `user_permissions` をそのまま使い、宛先の `aud` の種類が先頭の区切りのものだけを載せる
//! （[`IssuerService::grants_for`]）。権限を付けるのは [`UsersService::set_permissions`] のままで、
//! 届いた一覧を足した登録簿（[`IssuerService::permission_catalog_with_apps`]）を
//! `users.clone().with_permission_catalog(..)` に渡して呼ぶ。
//!
//! # 利用者名・表示名
//!
//! 証明の文法（`name` 1〜128 文字、`dn` 0〜256 文字、制御文字なし）に合う名前だけを書かせるのは、
//! **発行元になるアプリだけ**: 利用者を書く [`UsersService`] に [`assertion_name_check`] を渡す
//! （`users.with_account_name_check(identity::assertion_name_check)`）。渡さないアプリの書き込みは
//! 変わらない。規則に合わない既存の利用者は [`accounts_not_fitting_assertion`] で一覧でき、直すまでは
//! ログイン・見直しが欄の分かる `Validation` を返す。
//!
//! # 証明に載る権限の予算
//!
//! 証明に載せるのは、利用者に付いている、宛先の種類の権限の**全部**（同じ種類のどのアプリが届けた
//! 一覧のものか、発行元の登録簿のものか、一覧から消えたものかを問わない）。載り切るかどうかは、
//! どこでも 1 つの関数 [`assertion_budget_fits`] で確かめる:
//!
//! - **一覧の受け取り**（[`IssuerService::deliver_permissions`]）: その種類で 1 人に付きうる最大の
//!   集合（発行元の登録簿と、同じ種類の全アプリの一覧と、利用者ごとの付与済みの権限の和）。
//! - **権限の付与**（[`IssuerService::permission_catalog_with_apps`] の登録簿が、
//!   [`UsersService::set_permissions`]・`update_user_with_permissions` の中で確かめる）: 付けた後の集合。
//! - **証明の発行**（[`IssuerService::login`]・[`IssuerService::review`]）: 載せる集合そのもの。
//!
//! どこでも、載り切らないものは断る（`Validation`、欄 `permissions`）。権限を黙って捨てない。
//!
//! # 認可・監査
//!
//! ほかのサービスと同じく、呼び出した人の認可はしない（conventions §2）。監査の行は書かず、書く中身
//! （[`IssuerAuditEvent`]）を結果に添えて返す。配線が [`IssuerAuditEvent::entry`] を
//! `AuditLogService::record` に渡す。秘密・証明・`nonce`・パスワードは、どの `detail` にも入れない。
//! 通った見直しは監査しない（セッションごとに 60 秒おきに来る）。
//!
//! # 表
//!
//! 表 `identity_apps`・`identity_app_permissions` は、**発行元になるアプリ**が自分の migration に足す
//! （conventions §11「テーブル定義はアプリが所有」）。原本は [`SQLITE_SCHEMA`]・[`POSTGRES_SCHEMA`]。
//! テンプレートの migration には入れていない（テンプレートは発行元として配線しない。ADR-0042
//! 「オーナーの決定」3）。
//!
//! [ADR-0042]: https://github.com/tyaro/banto/blob/main/docs/adr/0042-shared-identity-assertion.md

mod keys;
mod throttle;

use std::collections::{BTreeMap, BTreeSet};
use std::net::IpAddr;
use std::str::FromStr;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use argon2::password_hash::rand_core::{OsRng, RngCore};
use banto_core::{BantoError, FieldError};
use banto_identity::{
    issue, max_assertion_len, open_for_review, Assertion, Audience, Claims, Fresh, IssueError,
    IssuerState, Kid, Nonce, Revoked, VerifyingKey, DEFAULT_TTL_SECS, MAX_TOKEN_LEN,
};
use banto_storage::{Db, Dialect};
use serde::Serialize;
use serde_json::json;
use sha2::{Digest, Sha256};

use crate::audit::{AuditActor, AuditEntry};
use crate::permissions::{PermissionCatalog, PermissionDiff, PermissionEntry, PermissionKey};
use crate::users::{
    bound_username_for_audit, AccountName, LoginCheck, PermissionWriteReads, PermissionWriteRows,
    UserIdentity, UsersService, LOGIN_FAILED_ACCOUNT_DISABLED,
};

pub use keys::{IssuerKeyStore, IssuerSecrets, MemoryIssuerKeyStore};
pub use throttle::IssuerThrottlePolicy;

use keys::hex_encode;
use throttle::Throttle;

/// 表の原本（SQLite）。発行元になるアプリが、自分の `migrations-sqlite/` の新しい連番に写す。
///
/// - `identity_apps`: 参加のアプリ。`secret_hash` はアプリごとの秘密の SHA-256（16 進）で、失効した
///   資格は `NULL`。`created_at`・`credential_at` は発行元の時計の Unix 秒。`credential_igen` は、
///   資格を発行・作り直し・失効したときの `igen`（今の `igen` と違う資格は使えない）。
/// - `identity_app_permissions`: アプリが届けた権限の一覧（届いた順）。
pub const SQLITE_SCHEMA: &str = "\
CREATE TABLE identity_apps (
    aud             TEXT    PRIMARY KEY,
    kind            TEXT    NOT NULL,
    label           TEXT    NOT NULL,
    secret_hash     TEXT    UNIQUE,
    created_at      INTEGER NOT NULL,
    credential_at   INTEGER NOT NULL,
    credential_igen INTEGER NOT NULL
);
CREATE TABLE identity_app_permissions (
    aud             TEXT    NOT NULL REFERENCES identity_apps(aud) ON DELETE CASCADE,
    position        INTEGER NOT NULL,
    permission      TEXT    NOT NULL,
    label_key       TEXT    NOT NULL,
    description_key TEXT    NOT NULL,
    PRIMARY KEY (aud, permission)
);
";

/// 表の原本（PostgreSQL）。[`SQLITE_SCHEMA`] と同じ表で、整数が `BIGINT`。
pub const POSTGRES_SCHEMA: &str = "\
CREATE TABLE identity_apps (
    aud             TEXT   PRIMARY KEY,
    kind            TEXT   NOT NULL,
    label           TEXT   NOT NULL,
    secret_hash     TEXT   UNIQUE,
    created_at      BIGINT NOT NULL,
    credential_at   BIGINT NOT NULL,
    credential_igen BIGINT NOT NULL
);
CREATE TABLE identity_app_permissions (
    aud             TEXT   NOT NULL REFERENCES identity_apps(aud) ON DELETE CASCADE,
    position        BIGINT NOT NULL,
    permission      TEXT   NOT NULL,
    label_key       TEXT   NOT NULL,
    description_key TEXT   NOT NULL,
    PRIMARY KEY (aud, permission)
);
";

/// アプリごとの秘密の前置き。版を表す（形を変えるときは上げる）。
const APP_SECRET_PREFIX: &str = "bis1_";
/// 秘密の乱数の長さ（バイト）。文字列では 16 進 64 桁。
const APP_SECRET_BYTES: usize = 32;

/// 参加のアプリの表示名の上限（文字）。
pub const MAX_APP_LABEL_CHARS: usize = 64;
/// 1 つのアプリが届けられる権限の数の上限。
///
/// 実際に先に効くのは大きさの予算: 一覧の権限を全部載せた、いちばん長い場合の証明
/// （[`banto_identity::max_assertion_len`]）が [`banto_identity::MAX_TOKEN_LEN`]（4096 バイト）に
/// 収まる一覧だけを受ける（[`IssuerService::deliver_permissions`]）。目安は、64 バイトの名前で 12 件、
/// 20 バイトの名前で 30 件あまり。
pub const MAX_APP_PERMISSIONS: usize = 256;
/// 権限の表示のキー（`label_key`・`description_key`）の上限（バイト）。
pub const MAX_PERMISSION_MESSAGE_KEY_LEN: usize = 128;

/// 監査の `resource`: 証明を出す・見直す。`entity_id` は `aud`。
pub const AUDIT_RESOURCE_IDENTITY: &str = "identity";
/// 監査の `resource`: 参加のアプリの登録・資格・権限の一覧。`entity_id` は `aud`。
pub const AUDIT_RESOURCE_APPS: &str = "identity_apps";
/// 監査の `resource`: 発行元の鍵と `igen`。`entity_id` は今の鍵の `kid`。
pub const AUDIT_RESOURCE_KEYS: &str = "identity_keys";

/// 既定の `ttl` と、セッションの最長の期限（`sx` の元）。期限の既定は `banto-server` の
/// `TokenPolicy` と同じ（通常 8 時間・「保持」30 日）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IssuerConfig {
    /// 証明を引き換えに使える秒数（既定 120。ADR-0042「オーナーの決定」8）。
    pub ttl_secs: u64,
    /// 通常のログインの `sx` = `auth_time` ＋これ。
    pub session_max_secs: u64,
    /// 「保持」のログインの `sx` = `auth_time` ＋これ。
    pub remembered_max_secs: u64,
    /// ログインの失敗の上限。既定の値（`aud` の全体 200 回／60 秒など）は初期値で、導入の試験で見直す。
    pub throttle: IssuerThrottlePolicy,
}

impl Default for IssuerConfig {
    fn default() -> Self {
        Self {
            ttl_secs: DEFAULT_TTL_SECS,
            session_max_secs: 8 * 60 * 60,
            remembered_max_secs: 30 * 24 * 60 * 60,
            throttle: IssuerThrottlePolicy::default(),
        }
    }
}

impl IssuerConfig {
    /// 退いた鍵を見直しに使う間: 出しうる最長の `sx` まで（ADR-0042 決定 §5）。
    fn retired_key_window_secs(&self) -> u64 {
        self.session_max_secs.max(self.remembered_max_secs)
    }
}

/// アプリごとの秘密。**発行のときに 1 度だけ**返る（発行元はハッシュしか持たない）。
/// `Debug` に中身を出さない。ログ・監査へ出さないこと。
#[derive(Clone, PartialEq, Eq)]
pub struct AppSecret(String);

impl AppSecret {
    fn generate() -> Self {
        let mut bytes = [0u8; APP_SECRET_BYTES];
        OsRng.fill_bytes(&mut bytes);
        Self(format!("{APP_SECRET_PREFIX}{}", hex_encode(&bytes)))
    }

    /// 参加のアプリの設定に書く文字列。
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for AppSecret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("AppSecret(..)")
    }
}

/// 秘密のハッシュ（SHA-256 の 16 進）。形が違う文字列は `None`（ハッシュも DB も引かない）。
///
/// 秘密は 256 ビットの乱数なので、パスワードのような遅いハッシュは要らない。
fn app_secret_hash(secret: &str) -> Option<String> {
    let body = secret.strip_prefix(APP_SECRET_PREFIX)?;
    let well_formed = body.len() == APP_SECRET_BYTES * 2
        && body
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c));
    well_formed.then(|| hex_encode(&Sha256::digest(secret.as_bytes())))
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// 登録された参加のアプリ（秘密もハッシュも含まない）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RegisteredApp {
    /// 宛先 `<アプリの種類>:<インスタンスの id>`。
    pub aud: Audience,
    /// 管理の画面に出す名前。
    pub label: String,
    /// 資格が有効か。失効したか、資格を出した後に `igen` が進んでいれば `false`（作り直せば戻る）。
    pub active: bool,
    /// 登録した時刻（発行元の時計、Unix 秒）。
    pub created_at: u64,
    /// 資格を最後に発行・作り直し・失効した時刻。
    pub credential_at: u64,
}

/// 1 つのアプリが届けた権限の一覧。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppPermissionCatalog {
    pub app: RegisteredApp,
    /// 届いた順。
    pub entries: Vec<PermissionEntry>,
}

/// ある利用者の、ある宛先でのロールと権限（証明の `role`・`perms` の元）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppGrants {
    pub role: String,
    /// 宛先の `aud` の種類が先頭の区切りのものだけ。整列済み。
    pub perms: Vec<String>,
}

/// 監査に書く 1 行の中身。配線が [`IssuerAuditEvent::entry`] を `AuditLogService::record` に渡す。
///
/// 管理の操作（登録・資格・鍵・`igen`）は、操作した人をサービスが知らないので `actor` が `None` で返る。
/// 配線が [`IssuerAuditEvent::with_actor`] でセッションの actor を入れる。
#[derive(Debug, Clone, PartialEq)]
pub struct IssuerAuditEvent {
    pub actor: Option<AuditActor>,
    /// `actor` の無い行の `actor_username`: 失敗したログインで**試した**名前（切り詰め済み）。
    /// 今の `login_failed` と同じ扱い。
    pub tried_username: Option<String>,
    pub action: &'static str,
    pub resource: &'static str,
    pub entity_id: Option<String>,
    pub detail: serde_json::Value,
    /// `"ok"` か `"failed"`。
    pub result: &'static str,
}

impl IssuerAuditEvent {
    fn new(action: &'static str, resource: &'static str, entity_id: String) -> Self {
        Self {
            actor: None,
            tried_username: None,
            action,
            resource,
            entity_id: Some(entity_id),
            detail: serde_json::Value::Null,
            result: "ok",
        }
    }

    fn detail(mut self, detail: serde_json::Value) -> Self {
        self.detail = detail;
        self
    }

    /// 操作した人を入れる（管理の操作の行）。
    pub fn with_actor(mut self, actor: AuditActor) -> Self {
        self.actor = Some(actor);
        self
    }

    /// `AuditLogService::record` に渡す形。`origin` は `"rest"` か `"tauri"`。
    pub fn entry<'a>(&'a self, origin: &'a str) -> AuditEntry<'a> {
        let entry = AuditEntry::by(
            self.actor.as_ref(),
            origin,
            self.action,
            self.resource,
            self.entity_id.as_deref(),
            Some(self.detail.clone()),
            self.result,
        );
        match (&self.actor, &self.tried_username) {
            (None, Some(tried)) => AuditEntry {
                actor_username: Some(tried.as_str()),
                ..entry
            },
            _ => entry,
        }
    }
}

/// 管理の操作の結果と、その監査の行。
#[derive(Debug, Clone)]
pub struct Audited<T> {
    pub value: T,
    pub audit: IssuerAuditEvent,
}

/// 発行元の鍵の状態の**ひとつの時点の写し**。`iss`・`igen`・今の鍵・鍵の一覧は、秘密の写しを 1 度だけ
/// 取ってそこから組み立てる（別々に取ると、間に鍵の作り直しが入ったとき、鍵の一覧が今の鍵と合わない）。
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct IssuerKeySnapshot {
    pub iss: String,
    pub igen: u64,
    /// 今の鍵の `kid`。
    pub kid: String,
    /// 今の鍵（公開鍵、16 進）。
    pub key: String,
    /// 今の鍵で署名した鍵の一覧 `bkl1.…`。
    pub key_list: String,
}

impl IssuerKeySnapshot {
    fn from_secrets(secrets: &IssuerSecrets) -> Result<Self, BantoError> {
        let key = secrets.current_key();
        Ok(Self {
            iss: secrets.iss().to_owned(),
            igen: secrets.igen(),
            kid: key.kid().to_string(),
            key: key.to_hex(),
            key_list: secrets.key_list()?,
        })
    }
}

/// 登録・資格の作り直しの結果。`secret` はここでしか手に入らない。
#[derive(Debug, Clone)]
pub struct AppCredential {
    pub app: RegisteredApp,
    pub secret: AppSecret,
}

/// 証明を頼む要求（参加のアプリが、利用者のログインを中継したもの）。
///
/// `Debug` は持たない（パスワードと秘密を含む）。
pub struct LoginRequest<'a> {
    /// アプリごとの秘密。ここから `aud` が決まる。
    pub app_secret: &'a str,
    pub username: &'a str,
    pub password: &'a str,
    /// 参加のアプリが出した使い捨ての値。
    pub nonce: Nonce,
    /// 利用者の IP（参加のアプリの申告。資格で見分けのついたアプリの申告として信じる）。
    pub client_ip: &'a str,
    /// 「保持」のログインか。
    pub remember: bool,
}

/// [`IssuerService::login`] の結果。資格の無い要求は、これではなく `Err(Unauthorized)`。
#[derive(Debug)]
pub enum LoginOutcome {
    /// 証明を出した。
    Issued {
        assertion: Assertion,
        audit: IssuerAuditEvent,
    },
    /// 利用者名かパスワードが違う（どちらかは区別しない）。
    InvalidCredentials { audit: IssuerAuditEvent },
    /// 失敗の上限。パスワードは確かめていない。監査はしない（今のログインと同じ）。
    Throttled { retry_after: Duration },
    /// パスワードは合っているが、アカウントに「パスワードの変更が必要」の印がある（Issue #1351、D6）。
    /// 証明は出さない。失敗には数えない。参加のアプリはログインを断り、発行元で変えるよう案内する。
    PasswordChangeRequired { audit: IssuerAuditEvent },
}

/// [`LoginOutcome::PasswordChangeRequired`] の監査（`issue_failed`）の `reason`、
/// および発行元の応答の `result`（Issue #1351）。
pub const ISSUE_FAILED_PASSWORD_CHANGE_REQUIRED: &str = "password_change_required";

/// [`IssuerService::review`] の結果。資格の無い要求は、これではなく `Err(Unauthorized)`。
// 失効はセッションごとに 1 度で、すぐ監査に渡して捨てる値。`LoginOutcome` と同じ形にそろえ、
// 監査の行を箱に入れない。
#[allow(clippy::large_enum_variant)]
#[derive(Debug)]
pub enum ReviewOutcome {
    /// 今のロール・権限の新しい証明。`auth_time`・`sx`・`remember` は前のまま。
    Renewed { assertion: Assertion },
    /// 失効。参加のアプリはセッションを切る。
    Revoked {
        reason: Revoked,
        audit: IssuerAuditEvent,
    },
}

/// 失効の理由の、監査と応答に出す短い名前。
pub fn revoked_reason_code(reason: &Revoked) -> &'static str {
    match reason {
        Revoked::Invalid(_) => "invalid",
        Revoked::Audience => "audience",
        Revoked::Account => "account",
        Revoked::Generation => "generation",
        Revoked::IssuerGeneration => "issuer_generation",
        Revoked::Expired => "expired",
    }
}

/// 権限の名前の先頭の区切り（＝アプリの種類）。
fn permission_kind(permission: &str) -> &str {
    permission.split('.').next().unwrap_or_default()
}

/// 種類 `kind` の宛先の証明に `perms` を全部載せて、いちばん長い場合でも長さの上限
/// （[`MAX_TOKEN_LEN`]）に収まるか。**一覧の受け取り・権限の付与・証明の発行は、どれもこの関数で確かめる**
/// （確かめる集合が食い違わないよう、検査はここ 1 か所）。
///
/// 数え方は [`banto_identity::max_assertion_len`]: ほかの欄は文法の上限いっぱい。宛先は、その種類で
/// いちばん長いもの（インスタンスの id が 64 文字）として数えるので、答えは種類と権限だけで決まり、
/// 同じ種類のどのアプリ宛てでも同じ。重なった名前は 1 つに数える。種類の形が違えば `false`。
pub fn assertion_budget_fits<'a>(kind: &str, perms: impl IntoIterator<Item = &'a str>) -> bool {
    let Ok(aud) = Audience::new(kind, &"f".repeat(64)) else {
        return false;
    };
    let perms: Vec<String> = perms
        .into_iter()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .map(str::to_owned)
        .collect();
    max_assertion_len(&aud, &perms) <= MAX_TOKEN_LEN
}

fn validation(field: &str, message: &str) -> BantoError {
    BantoError::Validation {
        field_errors: vec![FieldError {
            field: field.to_string(),
            message: message.to_string(),
        }],
    }
}

/// この利用者に付いている権限が、証明に載り切らない（権限は黙って捨てない）。
fn grants_too_long() -> BantoError {
    validation(
        "permissions",
        "この利用者に付いている、この宛先の種類の権限が多すぎて、証明に載り切りません",
    )
}

/// 証明の `name` の文字数の上限（`banto_identity::Claims::validate` と同じ。試験が揃いを確かめる）。
const ASSERTION_NAME_CHARS: usize = 128;
/// 証明の `dn` の文字数の上限（同上）。
const ASSERTION_DISPLAY_NAME_CHARS: usize = 256;

fn printable(value: &str, max_chars: usize) -> bool {
    value.chars().count() <= max_chars && !value.chars().any(char::is_control)
}

fn username_not_issuable() -> BantoError {
    validation(
        "username",
        "このユーザー名は証明に載せられません（128 文字以内・制御文字なし）",
    )
}

fn display_name_not_issuable() -> BantoError {
    validation(
        "displayName",
        "この表示名は証明に載せられません（256 文字以内・制御文字なし）",
    )
}

/// 利用者名・表示名が、証明の文法（`name` 1〜128 文字、`dn` 0〜256 文字、どちらも制御文字なし）に合うか。
/// 合わなければ、欄の分かる `Validation`（`username`・`displayName`）。
///
/// **発行元になるアプリは、利用者を書く [`UsersService`] にこれを渡す**
/// （`users.with_account_name_check(identity::assertion_name_check)`）。渡したサービスは、利用者の作成と
/// 表示名の変更を、この規則で断る（表示名を変えない更新＝ロール・権限だけの更新は通す）。渡さない
/// アプリ（発行元でないアプリ。feature `identity` を入れていても）の利用者の書き込みは、変わらない。
/// 規則より前からある、合わない利用者は [`accounts_not_fitting_assertion`] で一覧できる。
pub fn assertion_name_check(name: AccountName<'_>) -> Result<(), BantoError> {
    match name {
        AccountName::Username(name)
            if name.is_empty() || !printable(name, ASSERTION_NAME_CHARS) =>
        {
            Err(username_not_issuable())
        }
        AccountName::DisplayName(dn) if !printable(dn, ASSERTION_DISPLAY_NAME_CHARS) => {
            Err(display_name_not_issuable())
        }
        _ => Ok(()),
    }
}

// 同じ文を、SQLite と PostgreSQL のプールのそれぞれに展開する（`users` の `insert_account!` と同じ
// 作り。文の違いは `dialect.placeholder(n)` だけ）。
macro_rules! on_pool {
    ($db:expr, |$pool:ident| $body:expr) => {
        match $db {
            Db::Sqlite($pool) => $body,
            #[cfg(feature = "postgres")]
            Db::Postgres($pool) => $body,
        }
        .map_err(banto_storage::storage_error)
    };
}

/// 証明の文法に合わない名前を持つ利用者（[`accounts_not_fitting_assertion`] の 1 件）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountNotFittingAssertion {
    pub id: i64,
    pub username: String,
    /// 合わない欄（`"username"`・`"displayName"`）。空にはならない。
    pub fields: Vec<&'static str>,
}

/// 利用者名・表示名が証明の文法（[`assertion_name_check`]）に合わない利用者の一覧（id の順）。
///
/// **発行元を有効にする前に呼ぶ**（鍵の置き場が無くても呼べるよう、DB だけを取る）: ここに出る利用者は、
/// 名前を直すまで証明を受け取れない（ログイン・見直しが、欄の分かる `Validation` を返す）。組み込みの行
/// （`kind` が `account` でないもの）は、証明を受け取らないので見ない。権限の予算は見ない。
pub async fn accounts_not_fitting_assertion(
    db: &Db,
) -> Result<Vec<AccountNotFittingAssertion>, BantoError> {
    let rows: Vec<(i64, String, String)> = on_pool!(db, |pool| {
        sqlx::query_as(
            "SELECT id, username, display_name FROM users WHERE kind = 'account' ORDER BY id",
        )
        .fetch_all(pool)
        .await
    })?;
    Ok(rows
        .into_iter()
        .filter_map(|(id, username, display_name)| {
            let fields: Vec<&'static str> = [
                ("username", AccountName::Username(&username)),
                ("displayName", AccountName::DisplayName(&display_name)),
            ]
            .into_iter()
            .filter(|(_, name)| assertion_name_check(*name).is_err())
            .map(|(field, _)| field)
            .collect();
            (!fields.is_empty()).then_some(AccountNotFittingAssertion {
                id,
                username,
                fields,
            })
        })
        .collect())
}

/// 証明に署名できなかった。アカウントの中身が証明の文法に合わないとき（発行元の確かめ
/// [`assertion_name_check`] を通らずに入った利用者名・表示名）と、権限が載り切らないときは、欄の分かる
/// `Validation`。
fn issue_error(err: IssueError) -> BantoError {
    match err {
        IssueError::TooLong => grants_too_long(),
        IssueError::InvalidField(banto_identity::InvalidField("name")) => username_not_issuable(),
        IssueError::InvalidField(banto_identity::InvalidField("dn")) => display_name_not_issuable(),
        other => BantoError::Other(format!("identity: 証明を作れません: {other}")),
    }
}

fn app_not_found(aud: &Audience) -> BantoError {
    BantoError::NotFound {
        resource: AUDIT_RESOURCE_APPS.to_string(),
        id: aud.to_string(),
    }
}

fn unsigned(value: i64, what: &str) -> Result<u64, BantoError> {
    u64::try_from(value).map_err(|_| BantoError::Other(format!("identity: {what} が負の値")))
}

fn signed(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

type AppRow = (String, String, Option<String>, i64, i64, i64);

/// `igen` は今の発行元の世代。資格の行の `credential_igen` がこれと違えば、資格は無効。
fn app_from_row(
    (aud, label, secret_hash, created_at, credential_at, credential_igen): AppRow,
    igen: u64,
) -> Result<RegisteredApp, BantoError> {
    let aud = Audience::parse(&aud)
        .map_err(|_| BantoError::Other("identity: identity_apps.aud の形が違う".to_string()))?;
    Ok(RegisteredApp {
        aud,
        label,
        active: secret_hash.is_some() && credential_igen == signed(igen),
        created_at: unsigned(created_at, "created_at")?,
        credential_at: unsigned(credential_at, "credential_at")?,
    })
}

/// 種類 `{kind}:%`（bind 1 つ）の `identity_apps` の行を、`aud` の順に取る文。PostgreSQL は
/// `FOR UPDATE`（同じ種類の一覧の届け・その種類の権限の付与・資格の書き換えを直列にする）。SQLite は
/// `BEGIN IMMEDIATE` が書き手を 1 つにしているので、行のロックの句は要らない（文法にも無い）。
fn kind_lock_sql(dialect: Dialect) -> String {
    format!(
        "SELECT aud, secret_hash, credential_igen FROM identity_apps \
         WHERE aud LIKE {} ORDER BY aud{}",
        dialect.placeholder(1),
        match dialect {
            Dialect::Sqlite => "",
            Dialect::Postgres => " FOR UPDATE",
        }
    )
}

/// `igen` を進める間、PostgreSQL で `identity_apps` の表を取る文（SQLite は `BEGIN IMMEDIATE` が
/// 書き手を 1 つにしているので要らない）。`EXCLUSIVE` は、行の `FOR UPDATE`（[`kind_lock_sql`]。表には
/// `ROW SHARE`）とも行の書き換えともぶつかり、ふつうの読み取りは通す。種類に行が無くても、登録の
/// 途中の行があっても、`igen` を見て書く処理（権限の付与・一覧の届け）と必ず直列になる。
fn igen_lock_sql(dialect: Dialect) -> Option<&'static str> {
    match dialect {
        Dialect::Sqlite => None,
        Dialect::Postgres => Some("LOCK TABLE identity_apps IN EXCLUSIVE MODE"),
    }
}

const APP_COLUMNS: &str = "aud, label, secret_hash, created_at, credential_at, credential_igen";

// 同じ本体を、それぞれのバックエンドのトランザクションに展開する。
macro_rules! in_transaction {
    ($db:expr, |$tx:ident| $body:block) => {
        match $db {
            Db::Sqlite(pool) => {
                let mut $tx = pool
                    .begin_with("BEGIN IMMEDIATE")
                    .await
                    .map_err(banto_storage::storage_error)?;
                let result = $body;
                $tx.commit().await.map_err(banto_storage::storage_error)?;
                result
            }
            #[cfg(feature = "postgres")]
            Db::Postgres(pool) => {
                let mut $tx = pool.begin().await.map_err(banto_storage::storage_error)?;
                let result = $body;
                $tx.commit().await.map_err(banto_storage::storage_error)?;
                result
            }
        }
    };
}

/// 資格の通った要求。`igen` は、資格を照合したときの発行元の世代。
///
/// 資格は `igen` に結んであるので、要求の途中（DB の照会・パスワードのハッシュを待つ間）に `igen` が
/// 進んだら、その資格はもう通らない。証明に署名する・一覧を書く直前に、今の `igen` とこの値を比べ、
/// 違えば `Unauthorized`（進んだ後に届いた要求と同じ答え）。古い世代の資格で、新しい世代の証明は出ない。
struct Authenticated {
    app: RegisteredApp,
    secret_hash: String,
    igen: u64,
}

/// 発行元のサービス。`Clone` は安い（中身は `Arc`）。写しは鍵・`igen`・失敗の数えを共有する。
#[derive(Clone)]
pub struct IssuerService {
    db: Db,
    users: UsersService,
    store: Arc<dyn IssuerKeyStore>,
    secrets: Arc<RwLock<IssuerSecrets>>,
    config: IssuerConfig,
    throttle: Arc<Throttle>,
    /// 発行元の時計（Unix 秒）。`auth_time`・`sx`・`iat` と、`sx` との比べに使う。
    wall: Arc<dyn Fn() -> u64 + Send + Sync>,
    /// 単調時計の経過時間。失敗の上限だけが使う。
    monotonic: Arc<dyn Fn() -> Duration + Send + Sync>,
    /// 試験だけの仕掛け: 権限を読んだ後、アカウントを読み直す前に待つ。
    #[cfg(test)]
    before_recheck: Option<BeforeRecheck>,
}

#[cfg(test)]
type BeforeRecheck =
    Arc<dyn Fn() -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>> + Send + Sync>;

impl IssuerService {
    /// 置き場から鍵・`iss`・`igen` を読んで組み立てる。
    ///
    /// 置き場が空なら断る（[`IssuerSecrets::generate`] で作って `save` するのは、発行元を作るときの
    /// アプリの手順。黙って作ると、鍵を失ったことに気付けない）。動いている間、置き場を書くのは
    /// このサービス（とその写し）だけ、という前提で、読むのはここの 1 回だけ。
    pub fn open(
        db: Db,
        users: UsersService,
        store: Arc<dyn IssuerKeyStore>,
        config: IssuerConfig,
    ) -> Result<Self, BantoError> {
        let secrets = store.load()?.ok_or_else(|| {
            BantoError::Other(
                "identity: 発行元の鍵の置き場が空です（発行元を先に作ってください）".to_string(),
            )
        })?;
        let started = Instant::now();
        Ok(Self {
            db,
            users,
            store,
            secrets: Arc::new(RwLock::new(secrets)),
            config,
            throttle: Arc::new(Throttle::new(config.throttle)),
            wall: Arc::new(|| {
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_or(0, |elapsed| elapsed.as_secs())
            }),
            monotonic: Arc::new(move || started.elapsed()),
            #[cfg(test)]
            before_recheck: None,
        })
    }

    /// 時計を差し替える（試験用）。`wall` は Unix 秒、`monotonic` は単調時計の経過時間。
    pub fn with_clocks(
        mut self,
        wall: impl Fn() -> u64 + Send + Sync + 'static,
        monotonic: impl Fn() -> Duration + Send + Sync + 'static,
    ) -> Self {
        self.wall = Arc::new(wall);
        self.monotonic = Arc::new(monotonic);
        self
    }

    /// [`accounts_not_fitting_assertion`] を、このサービスの DB で。
    pub async fn accounts_not_fitting_assertion(
        &self,
    ) -> Result<Vec<AccountNotFittingAssertion>, BantoError> {
        accounts_not_fitting_assertion(&self.db).await
    }

    pub fn config(&self) -> &IssuerConfig {
        &self.config
    }

    fn now(&self) -> u64 {
        (self.wall)()
    }

    fn secrets(&self) -> IssuerSecrets {
        self.secrets
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    /// 秘密を変える操作: 写しを変え、置き場に書けてから、メモリの値を入れ替える。
    fn mutate_secrets<T>(
        &self,
        change: impl FnOnce(&mut IssuerSecrets) -> Result<T, BantoError>,
    ) -> Result<(T, IssuerSecrets), BantoError> {
        let mut current = self
            .secrets
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut next = current.clone();
        let out = change(&mut next)?;
        self.store.save(&next)?;
        *current = next.clone();
        Ok((out, next))
    }

    // ---- 鍵の一覧と鎖・igen -------------------------------------------------

    /// 発行元の id（証明の `iss`）。
    pub fn issuer_id(&self) -> String {
        self.secrets().iss().to_owned()
    }

    /// 今の発行元の世代。
    pub fn igen(&self) -> u64 {
        self.secrets().igen()
    }

    /// 今の鍵（公開鍵）。参加のときの指紋の見比べに使う。
    pub fn current_key(&self) -> VerifyingKey {
        self.secrets().current_key()
    }

    /// 今の鍵で署名した鍵の一覧 `bkl1.…`（`iss`・今の鍵・次の鍵）。公開してよい値。
    pub fn key_list(&self) -> Result<String, BantoError> {
        self.secrets().key_list()
    }

    /// `kid` の鍵から今の鍵までの引き継ぎの鎖（`bho1.…` の並び）。作り直しを逃した参加のアプリが、
    /// 最後に信じた `kid` を出して追いつく。`kid` が今の鍵なら空。鎖に無い鍵（鎖を切った作り直しの
    /// 前の鍵など）は `None` で、参加のアプリは固定からやり直す。
    pub fn key_chain_from(&self, kid: &Kid) -> Option<Vec<String>> {
        self.secrets().chain_from(kid)
    }

    /// 鍵の状態を、秘密の写しを 1 度だけ取って組み立てる（`iss`・`igen`・今の鍵・鍵の一覧が同じ時点）。
    pub fn key_snapshot(&self) -> Result<IssuerKeySnapshot, BantoError> {
        IssuerKeySnapshot::from_secrets(&self.secrets())
    }

    /// 鍵の操作の結果: 操作が確定した時点の写し（`mutate_secrets` が返す値）と監査の行。取り直さない。
    fn key_op_state(
        action: &'static str,
        secrets: &IssuerSecrets,
    ) -> Result<Audited<IssuerKeySnapshot>, BantoError> {
        Ok(Audited {
            value: IssuerKeySnapshot::from_secrets(secrets)?,
            audit: Self::key_event(action, secrets),
        })
    }

    /// [`IssuerService::prepare_next_key`] と同じ操作で、確定した時点の鍵の状態を返す。
    pub fn prepare_next_key_state(&self) -> Result<Audited<IssuerKeySnapshot>, BantoError> {
        let (_, secrets) = self.mutate_secrets(|secrets| Ok(secrets.prepare_next()))?;
        Self::key_op_state("key_prepare", &secrets)
    }

    /// [`IssuerService::rotate_key`] と同じ操作で、確定した時点の鍵の状態を返す。
    pub fn rotate_key_state(&self) -> Result<Audited<IssuerKeySnapshot>, BantoError> {
        let now = self.now();
        let (_, secrets) = self.mutate_secrets(|secrets| secrets.rotate(now))?;
        Self::key_op_state("key_rotate", &secrets)
    }

    /// [`IssuerService::replace_key`] と同じ操作で、確定した時点の鍵の状態を返す。
    pub fn replace_key_state(&self) -> Result<Audited<IssuerKeySnapshot>, BantoError> {
        let (_, secrets) = self.mutate_secrets(|secrets| Ok(secrets.replace()))?;
        Self::key_op_state("key_replace", &secrets)
    }

    /// [`IssuerService::advance_igen`] と同じ操作で、確定した時点の鍵の状態を返す。
    pub async fn advance_igen_state(&self) -> Result<Audited<IssuerKeySnapshot>, BantoError> {
        let (_, secrets) = self.advance_igen_serialized().await?;
        Self::key_op_state("igen_advance", &secrets)
    }

    fn key_event(action: &'static str, secrets: &IssuerSecrets) -> IssuerAuditEvent {
        let kid = secrets.current_key().kid().to_string();
        IssuerAuditEvent::new(action, AUDIT_RESOURCE_KEYS, kid.clone()).detail(json!({
            "kid": kid,
            "nextKid": secrets.next_key().map(|key| key.kid().to_string()),
            "igen": secrets.igen(),
        }))
    }

    /// 次の鍵を用意する（予定した作り直しの前に、鍵の一覧の `next` に載せて配る）。既にあればそのまま。
    pub fn prepare_next_key(&self) -> Result<Audited<VerifyingKey>, BantoError> {
        let (value, secrets) = self.mutate_secrets(|secrets| Ok(secrets.prepare_next()))?;
        Ok(Audited {
            value,
            audit: Self::key_event("key_prepare", &secrets),
        })
    }

    /// 予定した作り直し: 今の鍵を退かせ、次の鍵を今の鍵にする（用意していなければここで作る）。
    /// 引き継ぎの署名を鎖に足す。退いた鍵の署名の証明は、出しうる最長の `sx` の間、見直せる。
    pub fn rotate_key(&self) -> Result<Audited<VerifyingKey>, BantoError> {
        let now = self.now();
        let (value, secrets) = self.mutate_secrets(|secrets| secrets.rotate(now))?;
        Ok(Audited {
            value,
            audit: Self::key_event("key_rotate", &secrets),
        })
    }

    /// 漏れた・失ったときの作り直し: 引き継ぎを作らず、鎖を切る。前の鍵の署名の証明は次の見直しで
    /// 失効し、参加のアプリは鍵の固定からやり直す。
    pub fn replace_key(&self) -> Result<Audited<VerifyingKey>, BantoError> {
        let (value, secrets) = self.mutate_secrets(|secrets| Ok(secrets.replace()))?;
        Ok(Audited {
            value,
            audit: Self::key_event("key_replace", &secrets),
        })
    }

    /// `igen` を 1 つ進める（DB の復元・置き換えのとき）。進める前に出た証明は、次の見直しで失効する。
    ///
    /// **進める前に出したアプリごとの資格も、全部使えなくなる**（資格の行が発行のときの `igen` を持ち、
    /// 照合で今の値と比べる）。復元した DB に、作り直す前・失効する前の秘密のハッシュが戻っていても、
    /// その秘密では証明を頼む・見直す・権限の一覧を届ける、のどれもできない。参加のアプリは、どれも
    /// [`IssuerService::rotate_app_credential`] で資格を作り直して参加し直す（ADR-0042 決定 §5）。
    ///
    /// **`igen` を見て DB に書く処理（権限の付与・一覧の届け）と直列**: `igen` は DB の外にあるので、
    /// 進めるのは `identity_apps` の書き手を取っている間だけにする（[`Self::advance_igen_serialized`]）。
    /// 付与が資格を有効と判定してから確定するまでの間に、この操作が終わることはない。
    pub async fn advance_igen(&self) -> Result<Audited<u64>, BantoError> {
        let (value, secrets) = self.advance_igen_serialized().await?;
        Ok(Audited {
            value,
            audit: Self::key_event("igen_advance", &secrets),
        })
    }

    /// `igen` を、`identity_apps` の書き手を取っている間に進める（Issue #1195 段 B2c のクロスレビュー）。
    ///
    /// 権限の付与（[`IssuerService::set_app_permissions`]）と一覧の届け
    /// （[`IssuerService::deliver_permissions`]）は、`identity_apps` の行を取った後に `igen` を読んで
    /// 資格の有効・無効を決め、同じトランザクションで書く。`igen` を進める方が DB の何も取らないと、
    /// その判定の後・確定の前に一括失効が終わり、古い世代の資格・一覧に基づく書き込みが残る。
    ///
    /// 確定の直前に `igen` を取り直す作り（証明の署名の直前の取り直しと同じ考え方）では足りない:
    /// 署名は待ちを挟まないが、確定は DB を待つので、取り直しと確定の間に一括失効が割り込める。
    /// そこで進める方を直列にする: SQLite は `BEGIN IMMEDIATE`、PostgreSQL は表のロック
    /// （[`igen_lock_sql`]）を取り、**取っている間に**置き場とメモリの値を進める。
    ///
    /// - 付与・届けが先に行を取っていれば、この操作はその確定を待つ（その書き込みは、一括失効より前に
    ///   確定したもの）。
    /// - この操作が先に取っていれば、付与・届けは行を取るのを待ち、取った後に読む `igen` は進んだ値
    ///   （資格は無効。新しい付与は断り、既に付いている権限の保持・減らすだけの書き込みは通る）。
    ///
    /// 置き場と DB の順序: このトランザクションは DB に何も書かない（ロックを持つだけ）ので、DB の側に
    /// 「進んだ印」は無く、順序の食い違いは起きない。置き場に書けなければ何も変わらない。置き場に
    /// 書けた後は、トランザクションの終わり（確定）が失敗しても `igen` は進んでいるので、成功を返す
    /// （ロックは、接続が切れてもトランザクションの終わりで外れる）。
    ///
    /// ロックの順: この操作は `identity_apps` だけを取り、ほかの何も待たない（付与は `users` の表、
    /// `identity_apps` の行の順。届けは `identity_apps` の行だけ）ので、待ちの輪はできない。
    async fn advance_igen_serialized(&self) -> Result<(u64, IssuerSecrets), BantoError> {
        let lock_sql = igen_lock_sql(self.db.dialect());
        let mut advanced = None;
        let ended: Result<(), BantoError> = async {
            in_transaction!(&self.db, |tx| {
                if let Some(sql) = lock_sql {
                    sqlx::query(sql)
                        .execute(&mut *tx)
                        .await
                        .map_err(banto_storage::storage_error)?;
                }
                advanced = Some(self.mutate_secrets(IssuerSecrets::advance_igen)?);
            });
            Ok(())
        }
        .await;
        match (advanced, ended) {
            (Some(done), _) => Ok(done),
            (None, Err(err)) => Err(err),
            (None, Ok(())) => Err(BantoError::Other(
                "identity: igen を進めずにトランザクションが終わった".to_string(),
            )),
        }
    }

    // ---- 参加のアプリの登録と資格 -------------------------------------------

    fn app_event(action: &'static str, app: &RegisteredApp) -> IssuerAuditEvent {
        IssuerAuditEvent::new(action, AUDIT_RESOURCE_APPS, app.aud.to_string()).detail(json!({
            "aud": app.aud.to_string(),
            "label": app.label,
        }))
    }

    async fn app_by_aud(&self, aud: &Audience) -> Result<Option<RegisteredApp>, BantoError> {
        // AssertSqlSafe（以下どの文も）: 差し込むのは定数と `dialect.placeholder(n)` だけ。値は bind。
        let sql = format!(
            "SELECT {APP_COLUMNS} FROM identity_apps WHERE aud = {}",
            self.db.dialect().placeholder(1)
        );
        let aud = aud.to_string();
        let row: Option<AppRow> = on_pool!(&self.db, |pool| {
            sqlx::query_as(sqlx::AssertSqlSafe(sql))
                .bind(&aud)
                .fetch_optional(pool)
                .await
        })?;
        let igen = self.igen();
        row.map(|row| app_from_row(row, igen)).transpose()
    }

    /// 秘密から参加のアプリを引く。形が違う・知らない・失効した秘密は `None`。
    ///
    /// 資格を出した後に `igen` が進んでいても `None`（`igen` は DB の外にあるので、DB の復元で
    /// 古いハッシュが戻っても、その秘密は通らない）。返すのは、アプリと、照合した秘密のハッシュと、
    /// 照合に使った `igen`（[`Authenticated`]）。
    async fn authenticate(&self, secret: &str) -> Result<Option<Authenticated>, BantoError> {
        let Some(hash) = app_secret_hash(secret) else {
            return Ok(None);
        };
        let igen = self.igen();
        let sql = format!(
            "SELECT {APP_COLUMNS} FROM identity_apps WHERE secret_hash = {}",
            self.db.dialect().placeholder(1)
        );
        let row: Option<AppRow> = on_pool!(&self.db, |pool| {
            sqlx::query_as(sqlx::AssertSqlSafe(sql))
                .bind(&hash)
                .fetch_optional(pool)
                .await
        })?;
        let Some(row) = row else {
            return Ok(None);
        };
        let matches = row
            .2
            .as_deref()
            .is_some_and(|stored| constant_time_eq(stored.as_bytes(), hash.as_bytes()));
        if !matches || row.5 != signed(igen) {
            return Ok(None);
        }
        Ok(Some(Authenticated {
            app: app_from_row(row, igen)?,
            secret_hash: hash,
            igen,
        }))
    }

    /// 資格だけを照合する（形・既知・失効・`igen`）。通らなければ `Unauthorized`（理由は区別しない）。
    /// REST の口が、本文・nonce・権限名の検証より**先に**呼ぶ（資格の通らない要求は、本文に関係なく
    /// 同じ 401）。通った後の処理も資格を照合し直す（待ちの間の失効に備える）。
    pub async fn verify_app_secret(&self, secret: &str) -> Result<(), BantoError> {
        self.require_app(secret).await.map(|_| ())
    }

    async fn require_app(&self, secret: &str) -> Result<Authenticated, BantoError> {
        self.authenticate(secret)
            .await?
            .ok_or(BantoError::Unauthorized)
    }

    /// 参加のアプリを登録し、アプリごとの秘密を発行する。秘密は結果にしか無い（保存するのはハッシュ）。
    ///
    /// `aud` が既に登録されていれば `Validation`（欄 `aud`）。資格を出し直すのは
    /// [`IssuerService::rotate_app_credential`]。
    pub async fn register_app(
        &self,
        aud: &Audience,
        label: &str,
    ) -> Result<Audited<AppCredential>, BantoError> {
        let label = label.trim();
        if label.is_empty()
            || label.chars().count() > MAX_APP_LABEL_CHARS
            || label.chars().any(char::is_control)
        {
            return Err(validation("label", "表示名は 1〜64 文字で入力してください"));
        }
        let secret = AppSecret::generate();
        let hash = app_secret_hash(secret.expose()).expect("a generated secret is well formed");
        let now = self.now();
        let igen = self.igen();
        let dialect = self.db.dialect();
        let exists_sql = format!(
            "SELECT aud FROM identity_apps WHERE aud = {}",
            dialect.placeholder(1)
        );
        let insert_sql = format!(
            "INSERT INTO identity_apps \
             (aud, kind, label, secret_hash, created_at, credential_at, credential_igen) \
             VALUES ({})",
            dialect.placeholders(7)
        );
        let aud_text = aud.to_string();
        in_transaction!(&self.db, |tx| {
            let existing: Option<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(exists_sql))
                .bind(&aud_text)
                .fetch_optional(&mut *tx)
                .await
                .map_err(banto_storage::storage_error)?;
            if existing.is_some() {
                return Err(validation("aud", "この宛先は既に登録されています"));
            }
            sqlx::query(sqlx::AssertSqlSafe(insert_sql))
                .bind(&aud_text)
                .bind(aud.kind())
                .bind(label)
                .bind(&hash)
                .bind(signed(now))
                .bind(signed(now))
                .bind(signed(igen))
                .execute(&mut *tx)
                .await
                .map_err(banto_storage::storage_error)?;
        });
        let app = RegisteredApp {
            aud: aud.clone(),
            label: label.to_string(),
            active: true,
            created_at: now,
            credential_at: now,
        };
        Ok(Audited {
            audit: Self::app_event("create", &app),
            value: AppCredential { app, secret },
        })
    }

    async fn set_credential(
        &self,
        aud: &Audience,
        hash: Option<&str>,
    ) -> Result<RegisteredApp, BantoError> {
        let dialect = self.db.dialect();
        let sql = format!(
            "UPDATE identity_apps SET secret_hash = {}, credential_at = {}, credential_igen = {} \
             WHERE aud = {}",
            dialect.placeholder(1),
            dialect.placeholder(2),
            dialect.placeholder(3),
            dialect.placeholder(4),
        );
        let aud_text = aud.to_string();
        let now = signed(self.now());
        let igen = signed(self.igen());
        let updated = on_pool!(&self.db, |pool| {
            sqlx::query(sqlx::AssertSqlSafe(sql))
                .bind(hash)
                .bind(now)
                .bind(igen)
                .bind(&aud_text)
                .execute(pool)
                .await
                .map(|done| done.rows_affected())
        })?;
        if updated == 0 {
            return Err(app_not_found(aud));
        }
        self.app_by_aud(aud)
            .await?
            .ok_or_else(|| app_not_found(aud))
    }

    /// 資格の作り直し: 新しい秘密を発行する。**前の秘密はすぐに使えなくなる**（重ねて使える間は無い）。
    /// 失効した資格にも、`igen` が進んで使えなくなった資格にも使える（また有効になる。新しい資格は
    /// 今の `igen` で出る）。知らない `aud` は `NotFound`。
    pub async fn rotate_app_credential(
        &self,
        aud: &Audience,
    ) -> Result<Audited<AppCredential>, BantoError> {
        let secret = AppSecret::generate();
        let hash = app_secret_hash(secret.expose()).expect("a generated secret is well formed");
        let app = self.set_credential(aud, Some(&hash)).await?;
        Ok(Audited {
            audit: Self::app_event("credential_rotate", &app),
            value: AppCredential { app, secret },
        })
    }

    /// 資格の失効: そのアプリは、証明を頼む・見直す・権限の一覧を届ける、のどれもできなくなる
    /// （見直しが通らないので、そのアプリのセッションは、アプリの側の「止まっている間の上限」までに切れる）。
    /// 登録と届いた権限の一覧は残す（付いている権限を消さない）。知らない `aud` は `NotFound`。
    pub async fn revoke_app_credential(
        &self,
        aud: &Audience,
    ) -> Result<Audited<RegisteredApp>, BantoError> {
        let app = self.set_credential(aud, None).await?;
        Ok(Audited {
            audit: Self::app_event("credential_revoke", &app),
            value: app,
        })
    }

    /// 登録された参加のアプリ（`aud` の順）。失効したものも含む。
    pub async fn list_apps(&self) -> Result<Vec<RegisteredApp>, BantoError> {
        let sql = format!("SELECT {APP_COLUMNS} FROM identity_apps ORDER BY aud");
        let rows: Vec<AppRow> = on_pool!(&self.db, |pool| {
            sqlx::query_as(sqlx::AssertSqlSafe(sql))
                .fetch_all(pool)
                .await
        })?;
        let igen = self.igen();
        rows.into_iter()
            .map(|row| app_from_row(row, igen))
            .collect()
    }

    // ---- アプリごとの権限の一覧 ---------------------------------------------

    async fn entries_of(&self, aud: &Audience) -> Result<Vec<PermissionEntry>, BantoError> {
        let sql = format!(
            "SELECT permission, label_key, description_key FROM identity_app_permissions \
             WHERE aud = {} ORDER BY position",
            self.db.dialect().placeholder(1)
        );
        let aud = aud.to_string();
        let rows: Vec<(String, String, String)> = on_pool!(&self.db, |pool| {
            sqlx::query_as(sqlx::AssertSqlSafe(sql))
                .bind(&aud)
                .fetch_all(pool)
                .await
        })?;
        Ok(rows
            .into_iter()
            .filter_map(|(permission, label_key, description_key)| {
                Some(PermissionEntry {
                    key: PermissionKey::parse(&permission)?,
                    label_key,
                    description_key,
                })
            })
            .collect())
    }

    /// 参加のアプリが、自分の権限の一覧を届ける（参加・起動のたび）。前に届いた一覧と入れ替える。
    ///
    /// - 名前の先頭の区切りが、その資格の `aud` の種類と違うものが 1 つでもあれば、全体を断る
    ///   （`Validation`、欄 `permissions`）。ほかのアプリの権限の一覧は差し替えられない。
    /// - 同じ名前の重なり・数や表示のキーの長さの上限も断る。
    /// - **証明に載り切らない一覧は断る**（`Validation`、欄 `permissions`）。確かめるのは届いた一覧だけ
    ///   ではなく、**証明に実際に載りうる最大の集合**（[`IssuerService::grants_for`] が集めるのと同じ
    ///   条件＝先頭の区切りがこの種類の権限）: 発行元の登録簿（[`IssuerService::open`] に渡した
    ///   `UsersService` のもの）と、同じ種類の全アプリの一覧（このアプリの分は届いた一覧に入れ替えて）
    ///   の和。さらに利用者ごとに、付与済みのこの種類の権限（一覧から消えたものも証明に載る）を足した
    ///   集合。どれも [`assertion_budget_fits`] で確かめる。個別には収まる一覧でも、同じ種類の別の
    ///   アプリの一覧・付与済みの権限と合わせて載り切らなければ断る（載らない権限を黙って捨てない）。
    /// - 読む・比べる・入れ替えるは 1 つのトランザクションで、同じ種類のアプリの届けは直列になる
    ///   （SQLite は `BEGIN IMMEDIATE`、PostgreSQL は `identity_apps` のその種類の行の `FOR UPDATE`）。
    ///   並んだ 2 つの届けの結果は、どちらか一方の一覧そのもの（混ざらない）。行を取った後で資格を
    ///   もう 1 度確かめるので、待っている間に作り直し・失効した資格、`igen` が進んだ資格の届けは
    ///   `Unauthorized`。
    /// - PostgreSQL では、並んで走る権限の付与（別のトランザクション）とは直列にならない。その隙間で
    ///   予算を超えた利用者は、証明を出すときに断る（`Validation`、欄 `permissions`）。
    /// - 中身が前と同じなら何も書かず、監査の行も無い（`audit` が `None`）。
    /// - 一覧から消えた権限が利用者に付いていても、消さない（証明には載り続け、参加のアプリが
    ///   自分の登録簿に無いものを捨てる）。
    pub async fn deliver_permissions(
        &self,
        app_secret: &str,
        entries: &[PermissionEntry],
    ) -> Result<Option<IssuerAuditEvent>, BantoError> {
        let Authenticated {
            app,
            secret_hash,
            igen: authenticated_igen,
        } = self.require_app(app_secret).await?;
        let kind = app.aud.kind().to_owned();
        if entries.len() > MAX_APP_PERMISSIONS {
            return Err(validation("permissions", "権限の数が上限を超えています"));
        }
        let message_key = |key: &str| {
            !key.is_empty()
                && key.len() <= MAX_PERMISSION_MESSAGE_KEY_LEN
                && key.bytes().all(|c| c.is_ascii_graphic())
        };
        let mut seen = std::collections::BTreeSet::new();
        for entry in entries {
            let key = entry.key.as_str();
            if key.split('.').next() != Some(app.aud.kind()) {
                return Err(validation(
                    "permissions",
                    "権限の名前の先頭は、アプリの種類と同じにしてください",
                ));
            }
            if !seen.insert(key) {
                return Err(validation("permissions", "同じ権限が重なっています"));
            }
            if !message_key(&entry.label_key) || !message_key(&entry.description_key) {
                return Err(validation("permissions", "表示のキーの形が違います"));
            }
        }
        // DB を読む前に分かる分（届いた一覧だけで載り切らない）。全体は、行を取った後に確かめる。
        if !assertion_budget_fits(&kind, entries.iter().map(|entry| entry.key.as_str())) {
            return Err(validation(
                "permissions",
                "権限の一覧が大きすぎます（全部を載せた証明が上限を超えます）",
            ));
        }
        // 発行元の登録簿の、この種類の権限（発行元と同じ種類のアプリが参加するとき）。
        let base: BTreeSet<String> = self
            .users
            .permission_catalog()
            .entries()
            .iter()
            .map(|entry| entry.key.as_str())
            .filter(|key| permission_kind(key) == kind)
            .map(str::to_owned)
            .collect();
        let dialect = self.db.dialect();
        // PostgreSQL は、この種類のアプリの行を全部（`aud` の順に）取ってから読む（予算は種類ごとなので、
        // 同じ種類のアプリの届けを直列にする）。SQLite は `BEGIN IMMEDIATE` が書き手を 1 つにしているので、
        // 行のロックの句は要らない（文法にも無い）。`LIKE` の `_` は 1 文字に当たるので、種類の名前に
        // `_` があると別の種類の行も取れる。取った後に、種類が同じものだけを使う。
        let lock_sql = kind_lock_sql(dialect);
        let siblings_sql = format!(
            "SELECT aud, permission FROM identity_app_permissions WHERE aud LIKE {} AND aud <> {}",
            dialect.placeholder(1),
            dialect.placeholder(2)
        );
        let held_sql = format!(
            "SELECT user_id, permission FROM user_permissions WHERE permission LIKE {}",
            dialect.placeholder(1)
        );
        let aud_pattern = format!("{kind}:%");
        let permission_pattern = format!("{kind}.%");
        let current_sql = format!(
            "SELECT permission, label_key, description_key FROM identity_app_permissions \
             WHERE aud = {} ORDER BY position",
            dialect.placeholder(1)
        );
        let delete_sql = format!(
            "DELETE FROM identity_app_permissions WHERE aud = {}",
            dialect.placeholder(1)
        );
        let insert_sql = format!(
            "INSERT INTO identity_app_permissions \
             (aud, position, permission, label_key, description_key) VALUES ({})",
            dialect.placeholders(5)
        );
        let aud_text = app.aud.to_string();
        let changed = in_transaction!(&self.db, |tx| {
            let locked: Vec<(String, Option<String>, i64)> =
                sqlx::query_as(sqlx::AssertSqlSafe(lock_sql))
                    .bind(&aud_pattern)
                    .fetch_all(&mut *tx)
                    .await
                    .map_err(banto_storage::storage_error)?;
            // 行を待っている間に、資格が作り直された・失効した・`igen` が進んだ（`igen` は今の値を
            // 読み直して、資格を照合したときの値と比べる）。
            let still_valid = self.igen() == authenticated_igen
                && locked
                    .into_iter()
                    .find(|(aud, _, _)| *aud == aud_text)
                    .is_some_and(|(_, stored, credential_igen)| {
                        credential_igen == signed(authenticated_igen)
                            && stored.is_some_and(|stored| {
                                constant_time_eq(stored.as_bytes(), secret_hash.as_bytes())
                            })
                    });
            if !still_valid {
                return Err(BantoError::Unauthorized);
            }
            // 予算: この種類で 1 人に付きうる最大の集合が、証明に載り切るか。
            let siblings: Vec<(String, String)> = sqlx::query_as(sqlx::AssertSqlSafe(siblings_sql))
                .bind(&aud_pattern)
                .bind(&aud_text)
                .fetch_all(&mut *tx)
                .await
                .map_err(banto_storage::storage_error)?;
            let held: Vec<(i64, String)> = sqlx::query_as(sqlx::AssertSqlSafe(held_sql))
                .bind(&permission_pattern)
                .fetch_all(&mut *tx)
                .await
                .map_err(banto_storage::storage_error)?;
            let mut grantable = base.clone();
            grantable.extend(entries.iter().map(|entry| entry.key.as_str().to_owned()));
            grantable.extend(
                siblings
                    .into_iter()
                    .filter(|(aud, _)| aud.split(':').next() == Some(kind.as_str()))
                    .map(|(_, permission)| permission),
            );
            if !assertion_budget_fits(&kind, grantable.iter().map(String::as_str)) {
                return Err(validation(
                    "permissions",
                    "権限の一覧が大きすぎます（同じ種類のアプリの一覧・発行元の登録簿と合わせた証明が上限を超えます）",
                ));
            }
            // 一覧に無い権限を持つ利用者（一覧から消えた権限は付いたまま証明に載る）は、1 人ずつ。
            let mut held_outside: BTreeMap<i64, BTreeSet<String>> = BTreeMap::new();
            for (user_id, permission) in held {
                if permission_kind(&permission) == kind && !grantable.contains(&permission) {
                    held_outside.entry(user_id).or_default().insert(permission);
                }
            }
            let outside: BTreeSet<BTreeSet<String>> = held_outside.into_values().collect();
            if outside.iter().any(|extra| {
                !assertion_budget_fits(&kind, grantable.iter().chain(extra).map(String::as_str))
            }) {
                return Err(validation(
                    "permissions",
                    "権限の一覧が大きすぎます（利用者に付与済みの権限と合わせた証明が上限を超えます）",
                ));
            }
            let current: Vec<(String, String, String)> =
                sqlx::query_as(sqlx::AssertSqlSafe(current_sql))
                    .bind(&aud_text)
                    .fetch_all(&mut *tx)
                    .await
                    .map_err(banto_storage::storage_error)?;
            let same = current.len() == entries.len()
                && current.iter().zip(entries).all(|(row, entry)| {
                    row.0 == entry.key.as_str()
                        && row.1 == entry.label_key
                        && row.2 == entry.description_key
                });
            if !same {
                sqlx::query(sqlx::AssertSqlSafe(delete_sql))
                    .bind(&aud_text)
                    .execute(&mut *tx)
                    .await
                    .map_err(banto_storage::storage_error)?;
                for (position, entry) in entries.iter().enumerate() {
                    sqlx::query(sqlx::AssertSqlSafe(insert_sql.clone()))
                        .bind(&aud_text)
                        .bind(i64::try_from(position).unwrap_or(i64::MAX))
                        .bind(entry.key.as_str())
                        .bind(&entry.label_key)
                        .bind(&entry.description_key)
                        .execute(&mut *tx)
                        .await
                        .map_err(banto_storage::storage_error)?;
                }
            }
            !same
        });
        if !changed {
            return Ok(None);
        }
        let keys: Vec<&str> = entries.iter().map(|entry| entry.key.as_str()).collect();
        Ok(Some(
            IssuerAuditEvent::new("permissions_deliver", AUDIT_RESOURCE_APPS, aud_text.clone())
                .detail(json!({ "aud": aud_text, "permissions": keys })),
        ))
    }

    /// 参加のアプリごとの、届いた権限の一覧（`aud` の順。失効したアプリ・まだ届けていないアプリも含む）。
    /// 発行元の利用者の画面が、アプリごとにまとめて出す。
    pub async fn app_permission_catalogs(&self) -> Result<Vec<AppPermissionCatalog>, BantoError> {
        let mut catalogs = Vec::new();
        for app in self.list_apps().await? {
            let entries = self.entries_of(&app.aud).await?;
            catalogs.push(AppPermissionCatalog { app, entries });
        }
        Ok(catalogs)
    }

    /// `base`（発行元のアプリ自身の登録簿）に、資格の有効なアプリが届けた権限を足した登録簿。
    /// 権限を付ける口が `users.clone().with_permission_catalog(..)` に渡して使う
    /// （届いていない・失効したアプリの権限は、新しくは付けられない。付いているものは残せる）。
    /// 同じ名前は先のものが勝つ（`base`、次に `aud` の順）。
    ///
    /// 返す登録簿は、**載せられない付与を断る**（[`PermissionCatalog::with_grant_check`]）: 権限を付けた後の
    /// 集合のうち、登録されたアプリ（資格の有効・無効を問わない）の種類ごとの分が、証明に載り切らなければ
    /// `Validation`（欄 `permissions`）で、何も書かない。確かめは [`assertion_budget_fits`]（一覧の
    /// 受け取り・証明の発行と同じ関数）。登録されたアプリの無い種類の権限には、上限を掛けない。
    pub async fn permission_catalog_with_apps(
        &self,
        base: &PermissionCatalog,
    ) -> Result<PermissionCatalog, BantoError> {
        catalog_with_apps(base, self.app_permission_catalogs().await?)
    }
}

/// [`IssuerService::permission_catalog_with_apps`] の中身（`apps` は `aud` の順）。権限を付ける
/// トランザクションの中で読んだ行からも、同じ規則で作る（[`IssuerService::set_app_permissions`]）。
fn catalog_with_apps(
    base: &PermissionCatalog,
    apps: Vec<AppPermissionCatalog>,
) -> Result<PermissionCatalog, BantoError> {
    let mut catalog = base.clone();
    let mut kinds = BTreeSet::new();
    for app in apps {
        kinds.insert(app.app.aud.kind().to_owned());
        if !app.app.active {
            continue;
        }
        for entry in app.entries {
            if !catalog.contains(&entry.key) {
                catalog = catalog.register(
                    entry.key.as_str(),
                    &entry.label_key,
                    &entry.description_key,
                )?;
            }
        }
    }
    Ok(catalog.with_grant_check(move |desired| {
        let fits = kinds.iter().all(|kind| {
            assertion_budget_fits(
                kind,
                desired
                    .iter()
                    .map(PermissionKey::as_str)
                    .filter(|key| permission_kind(key) == kind),
            )
        });
        if fits {
            Ok(())
        } else {
            Err(validation(
                "permissions",
                "権限が多すぎます（同じ種類のアプリの権限を全部載せた証明が上限を超えます）",
            ))
        }
    }))
}

impl IssuerService {
    /// 参加のアプリ `aud` が届けた権限の一覧（届いた順）。登録されていない `aud` は `NotFound`。
    /// 失効したアプリの一覧も返す（付いている権限を見るため。新しくは付けられない）。読み取りなので監査しない。
    pub async fn app_permissions(
        &self,
        aud: &Audience,
    ) -> Result<Vec<PermissionEntry>, BantoError> {
        if self.app_by_aud(aud).await?.is_none() {
            return Err(BantoError::NotFound {
                resource: AUDIT_RESOURCE_APPS.to_string(),
                id: aud.to_string().chars().take(128).collect(),
            });
        }
        self.entries_of(aud).await
    }

    /// 利用者 `user_id` の、種類 `kind`（権限名の先頭の区切り。`aud` の種類）の権限を `permissions` に
    /// 入れ替える。**ほかの種類の権限は変えない**。届いた一覧を足した登録簿
    /// （[`IssuerService::permission_catalog_with_apps`]）で [`UsersService::set_permissions`] を呼ぶので、
    /// 届いていない名前・載せられない付与は断る（`Validation`、欄 `permissions`。何も書かない）。
    ///
    /// - `kind` は、登録された参加のアプリのどれかの種類でなければ `Validation`（欄 `kind`）。
    /// - `permissions` の名前は、どれも先頭の区切りが `kind` でなければ `Validation`（欄 `permissions`）。
    /// - `expected_version` は**必須**（`users.version` の楽観ロック）。違えば `Conflict`。
    ///
    /// **一覧の読み取りと、付与の確かめ・保存は、1 つのトランザクションの中**
    /// （[`UsersService::write_permissions`]）。`version` が守るのは利用者の行だけなので、一覧と資格は
    /// 行のロックで守る: 書き手を取った後（SQLite は `BEGIN IMMEDIATE`、PostgreSQL は `users` の表の
    /// ロック）、その種類の `identity_apps` の行を [`IssuerService::deliver_permissions`] と同じ文
    /// （[`kind_lock_sql`]。PostgreSQL は `FOR UPDATE`）で取ってから、アプリ・届いた一覧・利用者の今の
    /// 権限を読み、登録簿を作って確かめ、書く。一覧の差し替え（同じ行を `FOR UPDATE` で取る）も資格の
    /// 失効・作り直し（同じ行の `UPDATE`）も、この読み取りの前に確定しているか、この書き込みの確定を
    /// 待つ。古い一覧・失効する前の資格に基づく**新しい付与**は保存されない。既に付いている権限は
    /// 残せる（減らすだけの書き込みは確かめない。[`PermissionCatalog::with_grant_check`] の規則）。
    /// `igen` は DB の外にあるので、行を取った後に今の値を読む。**読んだ `igen` は、確定まで変わらない**:
    /// `igen` を進める操作（[`IssuerService::advance_igen`]）は `identity_apps` の書き手を取っている間に
    /// だけ進めるので、この書き込みの確定を待つか、行を取る前に終わっている。一括失効が先に終われば、
    /// 古い世代の資格・一覧に基づく新しい付与は保存されない。
    ///
    /// 監査の行は `users` の `update`（利用者の管理の権限変更と同じ形の `changes`）。
    pub async fn set_app_permissions(
        &self,
        user_id: i64,
        kind: &str,
        permissions: &[PermissionKey],
        expected_version: i64,
        actor: &str,
    ) -> Result<Audited<PermissionDiff>, BantoError> {
        let dialect = self.db.dialect();
        let reads = PermissionWriteReads {
            lock_sql: kind_lock_sql(dialect),
            lock_bind: format!("{kind}:%"),
            sources_sql: format!("SELECT {APP_COLUMNS} FROM identity_apps ORDER BY aud"),
            entries_sql: "SELECT aud, permission, label_key, description_key \
                          FROM identity_app_permissions ORDER BY aud, position"
                .to_string(),
        };
        let base = self.users.permission_catalog();
        let plan = |rows: Option<PermissionWriteRows>, before: &[PermissionKey]| {
            let rows = rows.ok_or_else(|| {
                BantoError::Other("identity: 権限の付与が一覧を読まずに呼ばれた".to_string())
            })?;
            // 行を取った後の `igen`（資格の有効・無効は、今の世代で決める）。ここから確定まで、`igen` は
            // 進まない（進める操作は `identity_apps` の書き手を取ってから。`advance_igen_serialized`）。
            let igen = self.igen();
            let mut entries: BTreeMap<String, Vec<PermissionEntry>> = BTreeMap::new();
            for (aud, permission, label_key, description_key) in rows.entries {
                if let Some(key) = PermissionKey::parse(&permission) {
                    entries.entry(aud).or_default().push(PermissionEntry {
                        key,
                        label_key,
                        description_key,
                    });
                }
            }
            let mut apps = Vec::with_capacity(rows.sources.len());
            for row in rows.sources {
                let app = app_from_row(row, igen)?;
                let entries = entries.remove(&app.aud.to_string()).unwrap_or_default();
                apps.push(AppPermissionCatalog { app, entries });
            }
            if !apps.iter().any(|app| app.app.aud.kind() == kind) {
                return Err(validation(
                    "kind",
                    "登録された参加のアプリの種類ではありません",
                ));
            }
            if permissions
                .iter()
                .any(|key| permission_kind(key.as_str()) != kind)
            {
                return Err(validation(
                    "permissions",
                    "権限の名前の先頭は、アプリの種類と同じにしてください",
                ));
            }
            let catalog = catalog_with_apps(base, apps)?;
            // ほかの種類の権限は、同じトランザクションで読んだ今のものを残す。
            let mut desired: BTreeSet<PermissionKey> = before
                .iter()
                .filter(|key| permission_kind(key.as_str()) != kind)
                .cloned()
                .collect();
            desired.extend(permissions.iter().cloned());
            Ok((catalog, desired))
        };
        let (diff, account) = self
            .users
            .write_permissions(user_id, Some(expected_version), actor, Some(reads), plan)
            .await?;
        let username = account.username;
        let audit = IssuerAuditEvent::new("update", "users", user_id.to_string()).detail(json!({
            "username": username,
            "changes": [{
                "field": "permissions",
                "added": diff.added,
                "removed": diff.removed,
            }],
        }));
        Ok(Audited { value: diff, audit })
    }

    /// 利用者 `user` の、宛先 `aud` でのロールと権限。
    ///
    /// ロールは全アプリ共通の `users.role`。権限は、保存されているもののうち、先頭の区切りが `aud` の
    /// 種類のものだけ（発行元の登録簿では絞らない。参加のアプリが自分の登録簿に無いものを捨てる）。
    pub async fn grants_for(
        &self,
        user: &UserIdentity,
        aud: &Audience,
    ) -> Result<AppGrants, BantoError> {
        let perms = self
            .users
            .permissions_of(user.id)
            .await?
            .into_iter()
            .filter(|key| permission_kind(key.as_str()) == aud.kind())
            .map(|key| key.as_str().to_owned())
            .collect();
        Ok(AppGrants {
            role: user.role.as_str().to_owned(),
            perms,
        })
    }

    /// [`IssuerService::grants_for`] の権限が、証明に載り切るか。載り切らなければ断る（`Validation`、欄
    /// `permissions`。権限を黙って捨てない）。確かめは、一覧の受け取り・権限の付与と同じ
    /// [`assertion_budget_fits`]。
    fn ensure_issuable(aud: &Audience, grants: &AppGrants) -> Result<(), BantoError> {
        if assertion_budget_fits(aud.kind(), grants.perms.iter().map(String::as_str)) {
            Ok(())
        } else {
            Err(grants_too_long())
        }
    }

    // ---- 証明を出す・見直す -------------------------------------------------

    /// 証明を出す（参加のアプリが中継したログイン）。
    ///
    /// 順序: 資格（無ければ `Err(Unauthorized)`）→ 失敗の上限 → パスワードの確かめ → 証明。
    /// 上限に掛かった要求は、パスワードのハッシュを走らせない（conventions §6）。
    /// `client_ip` が IP の形でなければ `BadRequest`。
    ///
    /// **資格を照合した後に `igen` が進んだ要求には、証明を出さない**: 鍵・`igen` は、DB の処理
    /// （パスワード・権限）が全部済んでから取り直し、資格を照合したときの `igen` と違えば
    /// `Err(Unauthorized)`（資格の無い要求と同じ）。そこから署名までは待ちを挟まない。
    ///
    /// **パスワードを確かめた後に無効・削除・世代の変更があった要求にも、証明を出さない**（Issue #1351）:
    /// 権限を読んだ後にアカウントを読み直し、いない（無効を含む）か、確かめたときと `auth_epoch` が
    /// 違えば、パスワード違いと同じ答えを返す（監査の理由は `account_changed`）。
    ///
    /// **証明を出したときだけ、最終ログイン（`users.last_login_at`）を書く**（Issue #1351）: 署名の後で書き、
    /// 書けなくても証明は出す。
    ///
    /// **「パスワードの変更が必要」の印があるアカウントには、証明を出さない**（Issue #1351、D6）:
    /// [`LoginOutcome::PasswordChangeRequired`] を返す（監査は `issue_failed`、理由は
    /// `password_change_required`。失敗には数えず、最終ログインも書かない）。印は、上の読み直しと同じ 1 回の
    /// 照会で読む。パスワードが違う・無効なアカウントは、それより前に「パスワード違い」と答えるので、印の
    /// 有無は、正しいパスワードを知らない相手には伝わらない。パスワードを確かめた後に付いた印は、付ける
    /// 操作が `auth_epoch` を進めるので、世代の違いとして断られる（`account_changed`）。
    ///
    /// アカウントの中身が証明に載せられないとき（証明の文法に合わない利用者名・表示名、載り切らない
    /// 権限）は `Validation`（欄 `username`・`displayName`・`permissions`）。
    pub async fn login(&self, request: LoginRequest<'_>) -> Result<LoginOutcome, BantoError> {
        let Authenticated {
            app,
            igen: authenticated_igen,
            ..
        } = self.require_app(request.app_secret).await?;
        let client_ip = IpAddr::from_str(request.client_ip)
            .map_err(|_| BantoError::BadRequest("client ip is not an IP address".to_string()))?
            .to_string();
        let aud = app.aud.to_string();

        let reservation =
            match self
                .throttle
                .reserve((self.monotonic)(), &aud, &client_ip, request.username)
            {
                Ok(reservation) => reservation,
                Err(retry_after) => return Ok(LoginOutcome::Throttled { retry_after }),
            };
        // エラー（保存先が答えない）は失敗に数えない。予約は落とせば戻る。
        // 無効なアカウント（Issue #1351）は、パスワード違いと同じ答え・同じ数え方。理由は監査だけに残す。
        let user = match self
            .users
            .verify_login(request.username, request.password)
            .await?
        {
            LoginCheck::Accepted(user) => user,
            refused => {
                reservation.fail((self.monotonic)());
                let mut detail = json!({ "aud": aud, "clientIp": client_ip });
                if refused == LoginCheck::AccountDisabled {
                    detail["reason"] = json!(LOGIN_FAILED_ACCOUNT_DISABLED);
                }
                let mut audit =
                    IssuerAuditEvent::new("issue_failed", AUDIT_RESOURCE_IDENTITY, aud.clone())
                        .detail(detail);
                audit.tried_username =
                    Some(bound_username_for_audit(request.username).into_owned());
                audit.result = "failed";
                return Ok(LoginOutcome::InvalidCredentials { audit });
            }
        };
        reservation.succeed();

        let sub = user.account_uid.clone().ok_or_else(|| {
            BantoError::Other("identity: アカウントに account_uid がありません".to_string())
        })?;
        let grants = self.grants_for(&user, &app.aud).await?;
        // 最後の DB の照会: パスワードを確かめた後に無効にされた・世代が進んだ人には出さない。
        // 同じ照会で、「パスワードの変更が必要」の印も読む（Issue #1351）。
        let refused = |reason: &str| {
            let mut audit =
                IssuerAuditEvent::new("issue_failed", AUDIT_RESOURCE_IDENTITY, aud.clone())
                    .detail(json!({ "aud": aud, "clientIp": client_ip, "reason": reason }));
            audit.tried_username = Some(bound_username_for_audit(request.username).into_owned());
            audit.result = "failed";
            audit
        };
        match self.recheck_account(&sub).await? {
            Some((current, must_change)) if current.auth_epoch == user.auth_epoch => {
                if must_change {
                    return Ok(LoginOutcome::PasswordChangeRequired {
                        audit: refused(ISSUE_FAILED_PASSWORD_CHANGE_REQUIRED),
                    });
                }
            }
            _ => {
                return Ok(LoginOutcome::InvalidCredentials {
                    audit: refused("account_changed"),
                })
            }
        }
        Self::ensure_issuable(&app.aud, &grants)?;
        // 鍵・`igen`・時刻は、DB の処理の後に取り直す。ここから署名までは待ちを挟まない。
        let secrets = self.secrets();
        if secrets.igen() != authenticated_igen {
            return Err(BantoError::Unauthorized);
        }
        let key = secrets.signing_key();
        let now = self.now();
        let max_session_secs = if request.remember {
            self.config.remembered_max_secs
        } else {
            self.config.session_max_secs
        };
        let claims = Claims {
            iss: secrets.iss().to_owned(),
            kid: key.kid(),
            aud: app.aud.clone(),
            nonce: request.nonce,
            sub: sub.clone(),
            name: user.username.clone(),
            dn: user.display_name.clone(),
            role: grants.role,
            perms: grants.perms,
            generation: unsigned(user.auth_epoch, "auth_epoch")?,
            igen: secrets.igen(),
            auth_time: now,
            sx: Claims::initial_sx(now, max_session_secs),
            iat: now,
            ttl: self.config.ttl_secs,
            remember: request.remember,
        };
        let assertion = issue(&key, &claims).map_err(issue_error)?;
        // 最終ログイン（Issue #1351）は、署名が済んでから書く（読み直しから署名までは待ちを挟まない）。
        // 書けなくても証明は出す（警告の行だけ残す）。断った要求・署名できなかった要求では書かない。
        self.users.record_login_or_warn(user.id).await;
        let audit = IssuerAuditEvent::new("issue", AUDIT_RESOURCE_IDENTITY, aud.clone())
            .detail(json!({
                "aud": aud,
                "clientIp": client_ip,
                "sub": sub,
                "remember": request.remember,
                "kid": claims.kid.to_string(),
            }))
            .with_actor(AuditActor::account(
                &user.username,
                user.id,
                Some(&sub),
                user.role.as_str(),
            ));
        Ok(LoginOutcome::Issued { assertion, audit })
    }

    /// `sub`（`users.account_uid`）の今のアカウントと、「パスワードの変更が必要」の印（Issue #1351）。
    /// いなければ `None`。無効なアカウントも「いない」と答える。
    async fn account_with_mark(
        &self,
        sub: &str,
    ) -> Result<Option<(UserIdentity, bool)>, BantoError> {
        let sql = format!(
            "SELECT id, username, display_name, role, auth_epoch, must_change_password FROM users \
             WHERE account_uid = {} AND kind = 'account' AND disabled_at IS NULL",
            self.db.dialect().placeholder(1)
        );
        let row: Option<(i64, String, String, String, i64, bool)> = on_pool!(&self.db, |pool| {
            sqlx::query_as(sqlx::AssertSqlSafe(sql))
                .bind(sub)
                .fetch_optional(pool)
                .await
        })?;
        row.map(
            |(id, username, display_name, role, auth_epoch, must_change)| {
                Ok((
                    UserIdentity {
                        id,
                        username,
                        display_name,
                        role: crate::rbac::Role::from_str(&role)?,
                        auth_epoch,
                        account_uid: Some(sub.to_owned()),
                    },
                    must_change,
                ))
            },
        )
        .transpose()
    }

    /// `sub` の、**見直しで証明を出してよい**今のアカウント。いなければ `None`。無効なアカウント
    /// （Issue #1351）も、「パスワードの変更が必要」の印のあるアカウント（同）も「いない」と答える:
    /// 見直しは `Revoked::Account` で失効になる（新しい理由の値は増やさない。古い参加のアプリは、
    /// 知らない値を「確かめられない」と扱う）。
    async fn account_by_uid(&self, sub: &str) -> Result<Option<UserIdentity>, BantoError> {
        Ok(self
            .account_with_mark(sub)
            .await?
            .and_then(|(user, must_change)| (!must_change).then_some(user)))
    }

    /// 見直しの、署名の前の読み直し: `sub` の今の `auth_epoch`。いない・無効・印つきなら `None`。
    async fn current_epoch(&self, sub: &str) -> Result<Option<i64>, BantoError> {
        #[cfg(test)]
        if let Some(wait) = &self.before_recheck {
            wait().await;
        }
        Ok(self.account_by_uid(sub).await?.map(|user| user.auth_epoch))
    }

    /// ログインの、署名の前の読み直し: `sub` の今のアカウントと印。いない・無効なら `None`。
    async fn recheck_account(&self, sub: &str) -> Result<Option<(UserIdentity, bool)>, BantoError> {
        #[cfg(test)]
        if let Some(wait) = &self.before_recheck {
            wait().await;
        }
        self.account_with_mark(sub).await
    }

    fn revoked(aud: &Audience, sub: Option<&str>, reason: Revoked) -> ReviewOutcome {
        let aud = aud.to_string();
        let mut audit =
            IssuerAuditEvent::new("review_revoked", AUDIT_RESOURCE_IDENTITY, aud.clone()).detail(
                json!({
                    "aud": aud,
                    "sub": sub,
                    "reason": revoked_reason_code(&reason),
                }),
            );
        audit.result = "failed";
        ReviewOutcome::Revoked { reason, audit }
    }

    /// 見直す: 前の証明（`ttl` を過ぎていてよい）と新しい `nonce` から、今のロール・権限の証明を出す。
    ///
    /// 照合は ADR-0042 決定 §4・§6 のとおり: 署名（今の鍵か、退いてから最長の `sx` の内の鍵）・`iss`・
    /// `aud`（**この資格の登録と一致**。ほかのアプリの証明は断る）・`sub` のアカウントがいること・
    /// `gen`・`igen`・`sx`。1 つでも外れたら失効（理由つき）。**`sx` は延長しない**: 新しい証明は
    /// `auth_time`・`sx`・`remember` を前のまま引き継ぎ、今の鍵で署名する。
    ///
    /// **`sx`・`igen`・署名の鍵は署名の直前の値で比べる**: 発行元の時刻・`igen`・鍵は、DB の照会
    /// （アカウントと権限）が全部済んでから取り直し、そこから署名までは待ちを挟まない。前の証明の署名も、
    /// 取り直した鍵の一覧（今の鍵と、見直しに使ってよい退いた鍵）で確かめ直す: 照会の間に鍵を作り直した
    /// （[`IssuerService::replace_key`]）見直しは失効を返す。照会の間に `sx` を過ぎた・
    /// `igen` が進んだ見直しは、証明を出さない（`sx` を過ぎた `iat` の証明は出ない）。`sx` を過ぎたものは
    /// 失効を返す。資格を照合した後に `igen` が進んだものは `Err(Unauthorized)`（資格は `igen` に結んで
    /// あるので、進んだ後に届いた見直しと同じ答え。[`IssuerService::login`] と同じ）。
    ///
    /// 資格の無い要求は `Err(Unauthorized)`。保存先が答えないときは `Err`（失効とは答えない）。
    /// アカウントの中身が証明に載せられないときは、[`IssuerService::login`] と同じ `Validation`。
    pub async fn review(
        &self,
        app_secret: &str,
        previous: &str,
        nonce: Nonce,
    ) -> Result<ReviewOutcome, BantoError> {
        let Authenticated {
            app,
            igen: authenticated_igen,
            ..
        } = self.require_app(app_secret).await?;
        let candidate = {
            let secrets = self.secrets();
            let keys = secrets.review_keys(self.now(), self.config.retired_key_window_secs());
            match open_for_review(previous, secrets.iss(), &keys, &app.aud) {
                Ok(candidate) => candidate,
                Err(reason) => return Ok(Self::revoked(&app.aud, None, reason)),
            }
        };
        let sub = candidate.sub().to_owned();
        // DB の照会は、判定の前に全部済ませる。
        let account = self.account_by_uid(&sub).await?;
        let grants = match &account {
            Some(user) => Some(self.grants_for(user, &app.aud).await?),
            None => None,
        };
        // 判定に使う世代は、権限を読んだ後に読み直す（その間に無効・世代の変更があれば失効になる）。
        let auth_epoch = self
            .current_epoch(&sub)
            .await?
            .map(|epoch| unsigned(epoch, "auth_epoch"))
            .transpose()?;
        // 判定と署名は、照会の後に取り直した鍵・`igen`・時刻で、間に待ちを挟まずに行う。
        let now = self.now();
        let secrets = self.secrets();
        if secrets.igen() != authenticated_igen {
            return Err(BantoError::Unauthorized);
        }
        // 前の証明を、取り直した鍵の一覧で開き直す: 照会の間に鍵を作り直した（`replace_key`。`igen` は
        // 進まない）なら、前の証明の鍵はもう信頼されず、ここで失効になる（古い鍵の証明を、新しい鍵で
        // 署名し直さない）。予定した更新（`rotate_key`）で退いた鍵は一覧に残るので、通る。
        let keys = secrets.review_keys(now, self.config.retired_key_window_secs());
        let candidate = match open_for_review(previous, secrets.iss(), &keys, &app.aud) {
            Ok(candidate) => candidate,
            Err(reason) => return Ok(Self::revoked(&app.aud, Some(&sub), reason)),
        };
        let renewal = match candidate.decide(IssuerState {
            auth_epoch,
            igen: secrets.igen(),
            now,
        }) {
            Ok(renewal) => renewal,
            Err(reason) => return Ok(Self::revoked(&app.aud, Some(&sub), reason)),
        };
        // `decide` が通ったので、アカウントはいる。
        let (Some(user), Some(grants)) = (account, grants) else {
            return Ok(Self::revoked(&app.aud, Some(&sub), Revoked::Account));
        };
        // 失効の判定が先（失効するものは、権限が載り切らなくても失効と答える）。
        Self::ensure_issuable(&app.aud, &grants)?;
        let assertion = renewal
            .issue(
                &secrets.signing_key(),
                Fresh {
                    nonce,
                    name: user.username,
                    dn: user.display_name,
                    role: grants.role,
                    perms: grants.perms,
                    iat: now,
                    ttl: self.config.ttl_secs,
                },
            )
            .map_err(issue_error)?;
        Ok(ReviewOutcome::Renewed { assertion })
    }
}

#[cfg(test)]
mod tests;
