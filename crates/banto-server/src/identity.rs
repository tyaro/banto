//! 発行元の REST の口（ADR-0042 決定 §1・§3・§5・§6、Issue #1195 の段 B2b）。feature `identity`。
//!
//! 発行元のサービス（`banto_admin_services::identity::IssuerService`）を axum の `Router` に配線する。
//! `auth_routes` とは**別の `Router`** で、どの待ち受けに載せるかはアプリが決める（決定 §1）。TLS の
//! 待ち受けはアプリが持ち、ここは `Router` を返すだけ（決定 §3）。テンプレートのアプリには配線しない
//! （「オーナーの決定」3）。
//!
//! **参加のアプリの側**（段 B3）もここから出す: [`JoinerRole`]（`AuthState` の組み立て）・
//! [`JoinerConfig`]・通信の口 [`IssuerTransport`]。中身と規則は `auth/identity_joiner.rs` の
//! モジュールの説明（応答から結果の 4 通りへの写し方の表つき）。以下は発行元の側。
//!
//! ## 口の一覧
//!
//! **参加のアプリ（別のプロセス）が呼ぶ口** — [`issuer_app_router`]。セッションではなく、
//! **アプリごとの資格**で見分ける: `Authorization: Bearer bis1_…`（登録・作り直しのときに 1 度だけ返る
//! 秘密）。要求は `aud` を名乗らない（発行元が秘密から引く）。
//!
//! | メソッド | パス                        | 資格 | 主な応答                                                                     |
//! | -------- | --------------------------- | ---- | ---------------------------------------------------------------------------- |
//! | POST     | `/api/identity/login`       | 要る | 200 `{result:"issued",assertion}`／200 `{result:"invalid_credentials"}`／200 `{result:"password_change_required"}`／429 |
//! | POST     | `/api/identity/review`      | 要る | 200 `{result:"renewed",assertion}`／200 `{result:"revoked",reason}`          |
//! | PUT      | `/api/identity/permissions` | 要る | 200 `{changed}`                                                              |
//! | GET      | `/api/identity/keys`        | 不要 | 200 `{iss,keyList}`                                                          |
//! | GET      | `/api/identity/keys/chain`  | 不要 | 200 `{result:"chain",handovers}`／200 `{result:"unknown_key"}`               |
//!
//! **発行元の管理者の口** — [`issuer_admin_router`]。今のセッション（`require_auth`）と `admin` の床
//! （`RoleGuard`。利用者の管理 `/api/users/*` と同じ）で守る。
//!
//! | メソッド | パス                                   | 中身                                         |
//! | -------- | -------------------------------------- | -------------------------------------------- |
//! | GET      | `/api/identity/apps`                   | 参加のアプリの一覧                           |
//! | POST     | `/api/identity/apps`                   | 登録（秘密はこの応答だけ）                   |
//! | POST     | `/api/identity/apps/{aud}/credential`  | 資格の作り直し（秘密はこの応答だけ）         |
//! | DELETE   | `/api/identity/apps/{aud}/credential`  | 資格の失効                                   |
//! | POST     | `/api/identity/igen/advance`           | `igen` を進める（DB の復元・置き換えの後）   |
//! | POST     | `/api/identity/keys/prepare`           | 次の鍵を用意する（予定した更新の前）         |
//! | POST     | `/api/identity/keys/rotate`            | 予定した更新                                 |
//! | POST     | `/api/identity/keys/replace`           | 漏れた・失ったときの作り直し（鎖を切る）     |
//! | GET      | `/api/identity/accounts/not-fitting`   | 名前が証明の文法に合わない利用者の一覧       |
//! | GET      | `/api/identity/apps/{aud}/permissions` | そのアプリが届けた権限の一覧                 |
//! | PUT      | `/api/identity/accounts/{id}/permissions` | 利用者の、ある種類の権限を入れ替える（`{kind,permissions,version}`。ほかの種類は残る） |
//!
//! ## 応答の形の約束（参加の側＝段 B3 が、結果の 4 通りを区別するため。決定 §6）
//!
//! - **発行元がはっきり答えた結果は 200 と `result`**。失効（②）は `200 {result:"revoked",reason}` だけ。
//!   4xx・5xx を失効と読ませない: 途中の中継（リバースプロキシ）が作った 403・404・502 を「失効」と
//!   取り違えて、セッションを切らないため。
//! - **200 でない応答は、どれも「新しい証明」でも「失効」でもない**。参加の側は、接続できない・時間切れ
//!   （③ 届かない）とは混ぜず、④（確かめられない＝その要求を断り、権限は更新しない）として扱う。
//!   401 は資格が通らない（無い・形が違う・知らない・失効した・`igen` が進んだ。**どれも同じ本文**で、
//!   理由を外に出さない）、429 は失敗の上限（`Retry-After` つき）、422 はアカウントが証明に載せられない、
//!   400 は本文・`nonce`・IP の形が違う。
//! - 新しい証明（①）は、参加の側が署名・`aud`・`nonce` を確かめてから使う（ここの 200 だけでは信じない）。
//!
//! ## 秘密を出さない
//!
//! 資格の秘密・パスワード・証明は、ログにも監査にもエラーの本文にも出さない。本文の読み取りに失敗した
//! ときの文言は固定（serde の文言は、型の違う値をそのまま写すことがある）。秘密と証明を運ぶ応答は
//! `Cache-Control: no-store`。
//!
//! ## REST と Tauri（conventions §1）
//!
//! - 参加のアプリが呼ぶ口は、別のプロセスが通信で呼ぶもので、Tauri の窓からの操作に当たるものが無い
//!   （REST だけ。`POST /api/reach-check` と同じ考え方）。
//! - 管理者の口は mutating なので、Tauri の窓を持つ発行元のアプリは、同じ操作のコマンドを対で持つ。
//!   banto の Tauri のコマンドはテンプレートの `src-tauri` にしか無く、テンプレートには配線しない
//!   （「オーナーの決定」3）ので、コマンド自体は下流のアプリが書く。**同じ監査になるよう、操作の本体は
//!   [`IssuerAdmin`] に 1 つだけ置く**: REST の handler も、下流のコマンドも、認可（`admin` の床）の後に
//!   同じメソッドを呼び、違うのは `origin`（`"rest"`・`"tauri"`）だけ。
//!
//! ## 名前の規則の配線
//!
//! 発行元のアプリは、利用者を書く `UsersService` を**全部** [`issuer_users`] に通す（証明の文法に
//! 合わない利用者名・表示名を書かせない）。[`IssuerRole::open`] はこれを中で行い、規則つきの
//! `UsersService` を [`IssuerRole::users`] で返す。アプリは、REST の `users_router`・`user_auth_state`・
//! Tauri のコマンドの状態・起動時や CLI の作成の経路に、それを渡す。

use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::middleware;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use banto_admin_services::audit::{AuditActor, AuditLogService};
use banto_admin_services::identity::{
    self as issuer, revoked_reason_code, AppCredential, Audited, IssuerAuditEvent, IssuerConfig,
    IssuerKeyStore, IssuerService, RegisteredApp, AUDIT_RESOURCE_APPS, AUDIT_RESOURCE_KEYS,
};
use banto_admin_services::permissions::{PermissionDiff, PermissionEntry, PermissionKey};
use banto_admin_services::users::{Role, UsersService};
use banto_core::{BantoError, ErrorBody, FieldError};
use banto_identity::{Audience, Kid, Nonce};
use banto_storage::Db;
use serde::{Deserialize, Serialize};

use crate::routes::{bearer_token, require_role_at_least, RoleGuard};
use crate::{require_auth, ApiError, AuthState};

pub use crate::auth::identity_joiner::{
    ExternalRefusal, IdentityLink, IdentityLinkState, IssuerMethod, IssuerReply, IssuerRequest,
    IssuerResponse, IssuerTransport, JoinerAdminLoginProbe, JoinerAlert, JoinerAlertSink,
    JoinerConfig, JoinerExchange, JoinerRole, KeyCatchUpError, LinkedSession, UnverifiableCause,
    UserManagement, UserManagementError, USER_MANAGEMENT_STATUS_KEY,
};

#[cfg(test)]
pub(crate) mod tests;

/// 参加のアプリの `GET /api/auth/status`（段 B5a）: テンプレートの `extra_auth_router` と同じ応答
/// `{ grants, ...extras }` に、利用者の管理先 `userManagement`（[`JoinerConfig::user_management`] を
/// 設定したときだけ。[`JoinerRole::status_extras`]）を足す。
///
/// 参加のアプリは `extra_auth_router`（パスワードの変更つき。`UsersService` が要る）を載せないので、
/// `status` の口はこれで立てる。grant を出すアプリは、今までどおり `grant_router` を別に merge する
/// （ここは `status` だけ）。`status_extras` はアプリの欄（`AuthStatusExtras`）。キー `userManagement`
/// は参加の側が予約していて、アプリの欄の同じ名前のキーは**先に除く**（[`JoinerRole::fill_status_extras`]）。
/// その後に、設定した管理先だけを足す: 未設定なら、アプリの欄に同じ名前のキーがあっても応答に出ない。
/// 資格なしで読める口なので、管理先として出るのは設定した表示名と人向けの URL だけ。
///
/// 自前・発行元のアプリは呼ばない（`extra_auth_router` の応答は変わらない）。
pub fn joiner_auth_status_router(
    joiner: &JoinerRole,
    registry: std::sync::Arc<crate::grant::GrantRegistry>,
    status_extras: Option<crate::routes::AuthStatusExtras>,
) -> Router {
    let joiner = joiner.clone();
    crate::routes::auth_status_router(
        registry,
        Some(std::sync::Arc::new(move || {
            let mut extras = status_extras
                .as_ref()
                .map(|hook| hook())
                .unwrap_or_default();
            joiner.fill_status_extras(&mut extras);
            extras
        })),
    )
}

/// 発行元のアプリの `UsersService` に、証明の文法に合う名前だけを書かせる規則を配線する
/// （`identity::assertion_name_check`。ADR-0042「段 B2a で決めたこと」）。
///
/// 規則は**渡したサービス（とその写し）にだけ**効く。発行元のアプリは、利用者を書く経路の全部
/// （REST の `users_router`、Tauri のコマンド、起動時・CLI の作成）に、ここを通したサービスを使う。
/// [`IssuerRole::open`] を使えば、それが返す [`IssuerRole::users`] がこの形になっている。
/// 発行元でないアプリは呼ばない（feature `identity` を入れていても、書き込みは変わらない）。
pub fn issuer_users(users: UsersService) -> UsersService {
    users.with_account_name_check(issuer::assertion_name_check)
}

/// 発行元の役の 1 まとまり: 名前の規則つきの `UsersService` と、その上の `IssuerService`。
///
/// 発行元になるアプリは、起動のときにこれを 1 つ作り、[`IssuerRole::users`] を利用者の経路の全部に、
/// [`IssuerRole::app_router`]・[`IssuerRole::admin_router`] を自分の待ち受けに渡す。規則を配線し忘れた
/// `UsersService` が残らないよう、`open` は `UsersService` を値で受け取る。
#[derive(Clone)]
pub struct IssuerRole {
    users: UsersService,
    issuer: IssuerService,
    db: Db,
}

impl IssuerRole {
    /// `users` に名前の規則を配線し（[`issuer_users`]）、その `UsersService` で発行元のサービスを開く。
    ///
    /// 鍵の置き場が空なら断る（`IssuerService::open` と同じ）。その前に、規則に合わない利用者を
    /// 一覧して直すには [`issuer_accounts_router`] を使う（DB だけで動く）。
    pub fn open(
        db: Db,
        users: UsersService,
        store: Arc<dyn IssuerKeyStore>,
        config: IssuerConfig,
    ) -> Result<Self, BantoError> {
        let users = issuer_users(users);
        let issuer = IssuerService::open(db.clone(), users.clone(), store, config)?;
        Ok(Self { users, issuer, db })
    }

    /// 名前の規則つきの `UsersService`。**利用者を書く経路の全部に、これ（の写し）を使う。**
    pub fn users(&self) -> &UsersService {
        &self.users
    }

    pub fn issuer(&self) -> &IssuerService {
        &self.issuer
    }

    /// 管理の操作の本体（REST の handler と、下流の Tauri のコマンドが同じものを呼ぶ）。
    pub fn admin(&self, audit: AuditLogService) -> IssuerAdmin {
        IssuerAdmin::new(self.issuer.clone(), audit)
    }

    /// [`issuer_app_router`]。
    pub fn app_router(&self, audit: AuditLogService) -> Router {
        issuer_app_router(self.issuer.clone(), audit)
    }

    /// [`issuer_admin_router`] と [`issuer_accounts_router`] を合わせたもの。
    pub fn admin_router(&self, audit: AuditLogService, auth: AuthState) -> Router {
        issuer_admin_router(self.admin(audit.clone()), auth.clone()).merge(issuer_accounts_router(
            self.db.clone(),
            audit,
            auth,
        ))
    }
}

// ---- 共通 -----------------------------------------------------------------

/// 本文の読み取りに失敗したときの答え。文言は固定: serde の文言は、型の違う値（パスワード・秘密・
/// 証明かもしれない）をそのまま写すことがある。
fn parsed<T>(body: Result<Json<T>, JsonRejection>) -> Result<T, BantoError> {
    body.map(|Json(value)| value)
        .map_err(|_| BantoError::BadRequest("要求の本文を読めません".to_string()))
}

fn bad_field(field: &str) -> BantoError {
    BantoError::BadRequest(format!("{field} の形が違います"))
}

/// 秘密・証明を運ぶ応答。途中に溜めさせない。
fn no_store(body: impl IntoResponse) -> Response {
    ([(header::CACHE_CONTROL, "no-store")], body).into_response()
}

// ---- 参加のアプリが呼ぶ口 -------------------------------------------------

#[derive(Clone)]
struct AppRoutesState {
    issuer: IssuerService,
    audit: AuditLogService,
}

impl AppRoutesState {
    async fn record(&self, event: &IssuerAuditEvent) {
        self.audit.record(event.entry("rest")).await;
    }
}

/// アプリごとの資格（`Authorization: Bearer bis1_…`）。無ければ 401。形・中身の照合はサービスがする
/// （通らないものは、どれも同じ `Unauthorized`）。
fn app_secret(headers: &HeaderMap) -> Result<&str, BantoError> {
    bearer_token(headers).ok_or(BantoError::Unauthorized)
}

// `Debug` を持たせない（パスワードを含む）。
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct IssueRequest {
    username: String,
    password: String,
    /// 参加のアプリが出した使い捨ての値（16 進 32 桁）。
    nonce: String,
    /// 利用者の IP（参加のアプリの申告。失敗の上限の鍵）。
    client_ip: String,
    #[serde(default)]
    remember: bool,
}

#[derive(Serialize)]
#[serde(tag = "result", rename_all = "snake_case")]
enum IssueResponse {
    Issued {
        assertion: String,
    },
    InvalidCredentials,
    /// パスワードは合っているが、変えるまで証明を出さないアカウント（Issue #1351、D6）。
    /// 知らない参加のアプリ（古い版）は、この答えを「確かめられない」と扱う。
    PasswordChangeRequired,
}

/// `POST /api/identity/login`: 証明を頼む（参加のアプリが、利用者のログインを中継する）。
///
/// 順序はサービスのもの: 資格 → 失敗の上限（`aud`＋IP＋利用者名・`aud`＋IP・`aud` の全体）→
/// パスワード → 証明。上限の間は、正しいパスワードも 429（パスワードを確かめない）。
async fn login_handler(
    State(state): State<AppRoutesState>,
    headers: HeaderMap,
    body: Result<Json<IssueRequest>, JsonRejection>,
) -> Result<Response, ApiError> {
    let app_secret = app_secret(&headers)?;
    // 資格の照合が先: 通らない要求は、本文が壊れていても同じ 401（本文の検証はその後）。
    state.issuer.verify_app_secret(app_secret).await?;
    let body = parsed(body)?;
    let nonce = Nonce::parse(&body.nonce).map_err(|_| bad_field("nonce"))?;
    let outcome = state
        .issuer
        .login(issuer::LoginRequest {
            app_secret,
            username: &body.username,
            password: &body.password,
            nonce,
            client_ip: &body.client_ip,
            remember: body.remember,
        })
        .await?;
    Ok(match outcome {
        issuer::LoginOutcome::Issued { assertion, audit } => {
            state.record(&audit).await;
            no_store(Json(IssueResponse::Issued {
                assertion: assertion.into_string(),
            }))
        }
        issuer::LoginOutcome::InvalidCredentials { audit } => {
            state.record(&audit).await;
            no_store(Json(IssueResponse::InvalidCredentials))
        }
        issuer::LoginOutcome::PasswordChangeRequired { audit } => {
            state.record(&audit).await;
            no_store(Json(IssueResponse::PasswordChangeRequired))
        }
        // 今のログインの 429 と同じ形（`Retry-After` と `{kind,message}`）。監査はしない。
        issuer::LoginOutcome::Throttled { retry_after } => {
            let seconds = retry_after.as_secs().max(1);
            (
                StatusCode::TOO_MANY_REQUESTS,
                [(header::RETRY_AFTER, seconds.to_string())],
                Json(ErrorBody::Other {
                    message: format!(
                        "ログインの失敗が続いたため、一時的にロックされています。約{seconds}秒後にもう一度お試しください。"
                    ),
                }),
            )
                .into_response()
        }
    })
}

// `Debug` を持たせない（証明を含む）。
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReviewRequest {
    /// 前の証明（`ttl` を過ぎていてよい）。
    assertion: String,
    nonce: String,
}

#[derive(Serialize)]
#[serde(tag = "result", rename_all = "snake_case")]
enum ReviewResponse {
    Renewed { assertion: String },
    Revoked { reason: &'static str },
}

/// `POST /api/identity/review`: 見直す。発行元が答えた失効は **200** `{result:"revoked",reason}`
/// （モジュールの「応答の形の約束」）。通った見直しは監査しない。
async fn review_handler(
    State(state): State<AppRoutesState>,
    headers: HeaderMap,
    body: Result<Json<ReviewRequest>, JsonRejection>,
) -> Result<Response, ApiError> {
    let app_secret = app_secret(&headers)?;
    // 資格の照合が先: 通らない要求は、本文が壊れていても同じ 401（本文の検証はその後）。
    state.issuer.verify_app_secret(app_secret).await?;
    let body = parsed(body)?;
    let nonce = Nonce::parse(&body.nonce).map_err(|_| bad_field("nonce"))?;
    let outcome = state
        .issuer
        .review(app_secret, &body.assertion, nonce)
        .await?;
    Ok(no_store(Json(match outcome {
        issuer::ReviewOutcome::Renewed { assertion } => ReviewResponse::Renewed {
            assertion: assertion.into_string(),
        },
        issuer::ReviewOutcome::Revoked { reason, audit } => {
            state.record(&audit).await;
            ReviewResponse::Revoked {
                reason: revoked_reason_code(&reason),
            }
        }
    })))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DeliveredPermission {
    key: String,
    label_key: String,
    description_key: String,
}

#[derive(Deserialize)]
struct DeliverPermissionsRequest {
    permissions: Vec<DeliveredPermission>,
}

#[derive(Serialize)]
struct DeliverPermissionsResponse {
    /// 前に届いた一覧と違っていて、入れ替えたか。
    changed: bool,
}

/// `PUT /api/identity/permissions`: 参加のアプリが、自分の権限の一覧を届ける（前の一覧と入れ替える）。
/// 種類の違う名前・重なり・証明に載り切らない一覧は 422（欄 `permissions`）。
async fn permissions_handler(
    State(state): State<AppRoutesState>,
    headers: HeaderMap,
    body: Result<Json<DeliverPermissionsRequest>, JsonRejection>,
) -> Result<Json<DeliverPermissionsResponse>, ApiError> {
    let app_secret = app_secret(&headers)?;
    // 資格の照合が先: 通らない要求は、本文が壊れていても同じ 401（本文の検証はその後）。
    state.issuer.verify_app_secret(app_secret).await?;
    let body = parsed(body)?;
    let entries = body
        .permissions
        .into_iter()
        .map(|entry| {
            Ok(PermissionEntry {
                key: PermissionKey::parse(&entry.key).ok_or_else(|| BantoError::Validation {
                    field_errors: vec![FieldError {
                        field: "permissions".to_string(),
                        message: "権限の名前の形が違います".to_string(),
                    }],
                })?,
                label_key: entry.label_key,
                description_key: entry.description_key,
            })
        })
        .collect::<Result<Vec<_>, BantoError>>()?;
    let audit = state
        .issuer
        .deliver_permissions(app_secret, &entries)
        .await?;
    if let Some(event) = &audit {
        state.record(event).await;
    }
    Ok(Json(DeliverPermissionsResponse {
        changed: audit.is_some(),
    }))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct KeysResponse {
    iss: String,
    /// 今の鍵で署名した鍵の一覧 `bkl1.…`。参加のアプリが、固定した鍵で確かめる。
    key_list: String,
}

/// `GET /api/identity/keys`: 鍵の一覧。**資格は要らない**: 中身は公開の値（`iss`・公開鍵）で、
/// 署名つき。参加の前（資格を設定に書く前）の指紋の見比べにも使える。
async fn keys_handler(State(state): State<AppRoutesState>) -> Result<Json<KeysResponse>, ApiError> {
    // 秘密の写しを 1 度だけ取る（`iss` と鍵の一覧が同じ時点）。
    let snapshot = state.issuer.key_snapshot()?;
    Ok(Json(KeysResponse {
        iss: snapshot.iss,
        key_list: snapshot.key_list,
    }))
}

#[derive(Deserialize)]
struct ChainQuery {
    /// 参加のアプリが最後に信じた鍵の `kid`。
    from: String,
}

#[derive(Serialize)]
#[serde(tag = "result", rename_all = "snake_case")]
enum ChainResponse {
    /// `from` から今の鍵までの引き継ぎ（`bho1.…`）。`from` が今の鍵なら空。
    Chain { handovers: Vec<String> },
    /// 鎖に無い鍵（鎖を切った作り直しの前の鍵など）。参加のアプリは固定からやり直す。
    UnknownKey,
}

/// `GET /api/identity/keys/chain?from=<kid>`: 引き継ぎの鎖。資格は要らない（公開の値）。
/// 「鎖に無い」も発行元の答えなので 200（404 にしない。途中の中継の 404 と取り違えさせない）。
async fn chain_handler(
    State(state): State<AppRoutesState>,
    query: Result<Query<ChainQuery>, QueryRejection>,
) -> Result<Json<ChainResponse>, ApiError> {
    let Query(query) = query.map_err(|_| bad_field("from"))?;
    let kid = Kid::parse(&query.from).map_err(|_| bad_field("from"))?;
    Ok(Json(match state.issuer.key_chain_from(&kid) {
        Some(handovers) => ChainResponse::Chain { handovers },
        None => ChainResponse::UnknownKey,
    }))
}

/// 参加のアプリ（別のプロセス）が呼ぶ口（モジュールの表）。セッションのガードは付けない:
/// 見分けはアプリごとの資格（`Authorization: Bearer bis1_…`）で、handler がサービスに渡して照合する。
/// 資格の通らない要求・上限で断った要求は監査しない（ADR-0042「段 B2a で決めたこと」）。
///
/// 通信の守り（相手を固定した TLS）は、載せる待ち受けの仕事（決定 §3）。平文の待ち受けに載せない。
pub fn issuer_app_router(issuer: IssuerService, audit: AuditLogService) -> Router {
    Router::new()
        .route("/api/identity/login", post(login_handler))
        .route("/api/identity/review", post(review_handler))
        .route("/api/identity/permissions", put(permissions_handler))
        .route("/api/identity/keys", get(keys_handler))
        .route("/api/identity/keys/chain", get(chain_handler))
        .with_state(AppRoutesState { issuer, audit })
}

// ---- 管理の操作の本体（REST と Tauri が同じものを呼ぶ）----------------------

/// 今の鍵と `igen`（管理の操作の応答）。秘密の鍵は含まない。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct IssuerKeyState {
    pub iss: String,
    pub igen: u64,
    /// 今の鍵の `kid`。
    pub kid: String,
    /// 今の鍵（公開鍵、16 進）。参加のときの指紋の見比べに使う。
    pub key: String,
    /// 今の鍵で署名した鍵の一覧（次の鍵があれば載る）。
    pub key_list: String,
}

/// 登録・資格の作り直しの応答。`secret` はこの応答でしか手に入らない。`Debug` を持たせない。
#[derive(Clone, Serialize)]
#[non_exhaustive]
pub struct IssuedAppCredential {
    pub app: RegisteredApp,
    pub secret: String,
}

impl From<AppCredential> for IssuedAppCredential {
    fn from(credential: AppCredential) -> Self {
        Self {
            secret: credential.secret.expose().to_owned(),
            app: credential.app,
        }
    }
}

/// 証明の文法に合わない名前を持つ利用者の 1 件（`GET /api/identity/accounts/not-fitting`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct AccountNotFitting {
    pub id: i64,
    pub username: String,
    /// 合わない欄（`"username"`・`"displayName"`）。
    pub fields: Vec<&'static str>,
}

/// [`AccountNotFitting`] の一覧（id の順）。鍵の置き場が無くても読める（DB だけ）。REST の口と、
/// 下流の Tauri のコマンドが同じものを返す。
pub async fn accounts_not_fitting(db: &Db) -> Result<Vec<AccountNotFitting>, BantoError> {
    Ok(issuer::accounts_not_fitting_assertion(db)
        .await?
        .into_iter()
        .map(|account| AccountNotFitting {
            id: account.id,
            username: account.username,
            fields: account.fields,
        })
        .collect())
}

/// 発行元の管理の操作の本体。**認可はしない**（呼ぶ側が `admin` の床を通してから呼ぶ）。通った操作の
/// 監査の行を、`actor`（認可したときのスナップショット）と `origin`（`"rest"`・`"tauri"`）で書く。
///
/// REST の handler（[`issuer_admin_router`]）と、Tauri の窓を持つ発行元のアプリのコマンドが、同じ
/// メソッドを呼ぶ（conventions §1: 同じ認可・同じ監査。違うのは `origin` だけ）。失敗した操作は
/// 監査しない（利用者の管理と同じ）。
#[derive(Clone)]
pub struct IssuerAdmin {
    issuer: IssuerService,
    audit: AuditLogService,
}

impl IssuerAdmin {
    pub fn new(issuer: IssuerService, audit: AuditLogService) -> Self {
        Self { issuer, audit }
    }

    async fn recorded<T>(&self, actor: &AuditActor, origin: &str, done: Audited<T>) -> T {
        let event = done.audit.with_actor(actor.clone());
        self.audit.record(event.entry(origin)).await;
        done.value
    }

    /// 鍵の状態の応答。秘密の写しは 1 度だけ取る（取った写しから全部を組み立てる）。
    fn key_state(snapshot: issuer::IssuerKeySnapshot) -> IssuerKeyState {
        IssuerKeyState {
            iss: snapshot.iss,
            igen: snapshot.igen,
            kid: snapshot.kid,
            key: snapshot.key,
            key_list: snapshot.key_list,
        }
    }

    /// 参加のアプリの一覧（`aud` の順。失効したものも含む）。読み取りなので監査しない。
    pub async fn list_apps(&self) -> Result<Vec<RegisteredApp>, BantoError> {
        self.issuer.list_apps().await
    }

    /// 登録して、アプリごとの秘密を発行する。
    pub async fn register_app(
        &self,
        actor: &AuditActor,
        origin: &str,
        aud: &Audience,
        label: &str,
    ) -> Result<IssuedAppCredential, BantoError> {
        let done = self.issuer.register_app(aud, label).await?;
        Ok(self.recorded(actor, origin, done).await.into())
    }

    /// 参加のアプリ `aud` が届けた権限の一覧。読み取りなので監査しない。
    pub async fn app_permissions(
        &self,
        aud: &Audience,
    ) -> Result<Vec<PermissionEntry>, BantoError> {
        self.issuer.app_permissions(aud).await
    }

    /// 利用者の、種類 `kind` の権限を入れ替える（ほかの種類は変えない）。届いていない名前・載せられない
    /// 付与は断る。監査は利用者の管理の権限変更と同じ（`users` の `update`）。
    pub async fn set_app_permissions(
        &self,
        actor: &AuditActor,
        origin: &str,
        user_id: i64,
        kind: &str,
        permissions: &[PermissionKey],
        version: i64,
    ) -> Result<PermissionDiff, BantoError> {
        let done = self
            .issuer
            .set_app_permissions(user_id, kind, permissions, version, &actor.username)
            .await?;
        Ok(self.recorded(actor, origin, done).await)
    }

    /// 資格の作り直し。前の秘密はすぐに使えなくなる。
    pub async fn rotate_app_credential(
        &self,
        actor: &AuditActor,
        origin: &str,
        aud: &Audience,
    ) -> Result<IssuedAppCredential, BantoError> {
        let done = self.issuer.rotate_app_credential(aud).await?;
        Ok(self.recorded(actor, origin, done).await.into())
    }

    /// 資格の失効。
    pub async fn revoke_app_credential(
        &self,
        actor: &AuditActor,
        origin: &str,
        aud: &Audience,
    ) -> Result<RegisteredApp, BantoError> {
        let done = self.issuer.revoke_app_credential(aud).await?;
        Ok(self.recorded(actor, origin, done).await)
    }

    /// `igen` を進める（DB の復元・置き換えの後）。前に出した証明と資格は全部使えなくなる。
    pub async fn advance_igen(
        &self,
        actor: &AuditActor,
        origin: &str,
    ) -> Result<IssuerKeyState, BantoError> {
        // 操作が確定した時点の写しを返す（監査の書き込みを待ってから取り直さない）。
        let done = self.issuer.advance_igen_state().await?;
        Ok(Self::key_state(self.recorded(actor, origin, done).await))
    }

    /// 次の鍵を用意する（予定した更新の前に、鍵の一覧に載せて配る）。
    pub async fn prepare_next_key(
        &self,
        actor: &AuditActor,
        origin: &str,
    ) -> Result<IssuerKeyState, BantoError> {
        // 操作が確定した時点の写しを返す（監査の書き込みを待ってから取り直さない）。
        let done = self.issuer.prepare_next_key_state()?;
        Ok(Self::key_state(self.recorded(actor, origin, done).await))
    }

    /// 予定した更新（引き継ぎを鎖に足す）。
    pub async fn rotate_key(
        &self,
        actor: &AuditActor,
        origin: &str,
    ) -> Result<IssuerKeyState, BantoError> {
        // 操作が確定した時点の写しを返す（監査の書き込みを待ってから取り直さない）。
        let done = self.issuer.rotate_key_state()?;
        Ok(Self::key_state(self.recorded(actor, origin, done).await))
    }

    /// 漏れた・失ったときの作り直し（鎖を切る）。
    pub async fn replace_key(
        &self,
        actor: &AuditActor,
        origin: &str,
    ) -> Result<IssuerKeyState, BantoError> {
        // 操作が確定した時点の写しを返す（監査の書き込みを待ってから取り直さない）。
        let done = self.issuer.replace_key_state()?;
        Ok(Self::key_state(self.recorded(actor, origin, done).await))
    }
}

// ---- 発行元の管理者の口 ---------------------------------------------------

#[derive(Deserialize)]
struct RegisterAppRequest {
    /// 宛先 `<アプリの種類>:<インスタンスの id>`。
    aud: String,
    label: String,
}

/// パスの `{aud}`。形が違えば、知らない宛先と同じ 404。
fn aud_in_path(raw: &str) -> Result<Audience, BantoError> {
    Audience::parse(raw).map_err(|_| BantoError::NotFound {
        resource: AUDIT_RESOURCE_APPS.to_string(),
        id: raw.chars().take(128).collect(),
    })
}

async fn apps_list(State(admin): State<IssuerAdmin>) -> Result<Json<Vec<RegisteredApp>>, ApiError> {
    Ok(Json(admin.list_apps().await?))
}

async fn apps_register(
    State(admin): State<IssuerAdmin>,
    axum::Extension(actor): axum::Extension<AuditActor>,
    body: Result<Json<RegisterAppRequest>, JsonRejection>,
) -> Result<Response, ApiError> {
    let body = parsed(body)?;
    let aud = Audience::parse(&body.aud).map_err(|_| BantoError::Validation {
        field_errors: vec![FieldError {
            field: "aud".to_string(),
            message: "宛先は <アプリの種類>:<インスタンスの id> の形で入力してください".to_string(),
        }],
    })?;
    let credential = admin
        .register_app(&actor, "rest", &aud, &body.label)
        .await?;
    Ok(no_store(Json(credential)))
}

async fn app_credential_rotate(
    State(admin): State<IssuerAdmin>,
    axum::Extension(actor): axum::Extension<AuditActor>,
    Path(aud): Path<String>,
) -> Result<Response, ApiError> {
    let aud = aud_in_path(&aud)?;
    let credential = admin.rotate_app_credential(&actor, "rest", &aud).await?;
    Ok(no_store(Json(credential)))
}

async fn app_credential_revoke(
    State(admin): State<IssuerAdmin>,
    axum::Extension(actor): axum::Extension<AuditActor>,
    Path(aud): Path<String>,
) -> Result<Json<RegisteredApp>, ApiError> {
    let aud = aud_in_path(&aud)?;
    Ok(Json(
        admin.revoke_app_credential(&actor, "rest", &aud).await?,
    ))
}

async fn app_permissions_list(
    State(admin): State<IssuerAdmin>,
    Path(aud): Path<String>,
) -> Result<Json<Vec<PermissionEntry>>, ApiError> {
    let aud = aud_in_path(&aud)?;
    Ok(Json(admin.app_permissions(&aud).await?))
}

#[derive(Deserialize)]
struct SetAppPermissionsRequest {
    /// 権限名の先頭の区切り（参加のアプリの種類）。
    kind: String,
    /// その種類の権限の全部（外すものは含めない）。
    permissions: Vec<String>,
    /// 利用者の `version`（楽観ロック。必須）。
    version: i64,
}

async fn account_permissions_set(
    State(admin): State<IssuerAdmin>,
    axum::Extension(actor): axum::Extension<AuditActor>,
    Path(id): Path<i64>,
    body: Result<Json<SetAppPermissionsRequest>, JsonRejection>,
) -> Result<Json<PermissionDiff>, ApiError> {
    let body = parsed(body)?;
    let permissions = PermissionKey::parse_all(&body.permissions)?;
    Ok(Json(
        admin
            .set_app_permissions(&actor, "rest", id, &body.kind, &permissions, body.version)
            .await?,
    ))
}

async fn igen_advance(
    State(admin): State<IssuerAdmin>,
    axum::Extension(actor): axum::Extension<AuditActor>,
) -> Result<Json<IssuerKeyState>, ApiError> {
    Ok(Json(admin.advance_igen(&actor, "rest").await?))
}

async fn key_prepare(
    State(admin): State<IssuerAdmin>,
    axum::Extension(actor): axum::Extension<AuditActor>,
) -> Result<Json<IssuerKeyState>, ApiError> {
    Ok(Json(admin.prepare_next_key(&actor, "rest").await?))
}

async fn key_rotate(
    State(admin): State<IssuerAdmin>,
    axum::Extension(actor): axum::Extension<AuditActor>,
) -> Result<Json<IssuerKeyState>, ApiError> {
    Ok(Json(admin.rotate_key(&actor, "rest").await?))
}

async fn key_replace(
    State(admin): State<IssuerAdmin>,
    axum::Extension(actor): axum::Extension<AuditActor>,
) -> Result<Json<IssuerKeyState>, ApiError> {
    Ok(Json(admin.replace_key(&actor, "rest").await?))
}

async fn accounts_not_fitting_handler(
    State(db): State<Db>,
) -> Result<Json<Vec<AccountNotFitting>>, ApiError> {
    Ok(Json(accounts_not_fitting(&db).await?))
}

/// `require_auth` と `admin` の床（利用者の管理 `users_router` と同じ守り）。拒否の監査の
/// `resource` は、通ったときの監査の行と同じ名前にする（conventions §1）。
fn admin_only(
    router: Router,
    auth: &AuthState,
    audit: &AuditLogService,
    resource: &'static str,
) -> Router {
    router
        .layer(middleware::from_fn_with_state(
            RoleGuard {
                auth: auth.clone(),
                min: Role::Admin,
                resource,
                audit: audit.clone(),
            },
            require_role_at_least,
        ))
        .layer(middleware::from_fn_with_state(auth.clone(), require_auth))
}

/// 発行元の管理者の口（モジュールの表のうち、アプリ・資格・鍵・`igen`）。`auth` は発行元のアプリ自身の
/// セッションの状態（`user_auth_state`）。床は `admin`。操作の本体と監査は [`IssuerAdmin`]。
pub fn issuer_admin_router(admin: IssuerAdmin, auth: AuthState) -> Router {
    let audit = admin.audit.clone();
    let apps = Router::new()
        .route("/api/identity/apps", get(apps_list).post(apps_register))
        .route(
            "/api/identity/apps/{aud}/credential",
            post(app_credential_rotate).delete(app_credential_revoke),
        )
        .with_state(admin.clone());
    let app_permissions = Router::new()
        .route(
            "/api/identity/apps/{aud}/permissions",
            get(app_permissions_list),
        )
        .with_state(admin.clone());
    let account_permissions = Router::new()
        .route(
            "/api/identity/accounts/{id}/permissions",
            put(account_permissions_set),
        )
        .with_state(admin.clone());
    let keys = Router::new()
        .route("/api/identity/igen/advance", post(igen_advance))
        .route("/api/identity/keys/prepare", post(key_prepare))
        .route("/api/identity/keys/rotate", post(key_rotate))
        .route("/api/identity/keys/replace", post(key_replace))
        .with_state(admin);
    admin_only(apps, &auth, &audit, AUDIT_RESOURCE_APPS)
        .merge(admin_only(
            app_permissions,
            &auth,
            &audit,
            AUDIT_RESOURCE_APPS,
        ))
        .merge(admin_only(account_permissions, &auth, &audit, "users"))
        .merge(admin_only(keys, &auth, &audit, AUDIT_RESOURCE_KEYS))
}

/// `GET /api/identity/accounts/not-fitting`: 名前が証明の文法に合わない利用者の一覧（床は `admin`）。
///
/// **発行元を有効にする前から載せられる**（鍵の置き場が要らない。DB だけ）: 一覧 → 管理者が
/// `/api/users/{id}` で表示名を直す（利用者名は変えられないので、作り直す）→ 一覧が空、を確かめてから
/// 発行元を開く。[`IssuerRole::admin_router`] には入っているので、そちらを載せるときは重ねて載せない。
pub fn issuer_accounts_router(db: Db, audit: AuditLogService, auth: AuthState) -> Router {
    let router = Router::new()
        .route(
            "/api/identity/accounts/not-fitting",
            get(accounts_not_fitting_handler),
        )
        .with_state(db);
    admin_only(router, &auth, &audit, "users")
}
