//! 参加のアプリの `AuthState`（ADR-0042 決定 §3・§6・§7、Issue #1195 の段 B3）。feature `identity`。
//!
//! 利用者とパスワードを持つのは発行元のアプリで、参加のアプリは、発行元が署名した**証明**を確かめて
//! セッションを作る。公開の名前は `banto_server::identity` から出す（[`JoinerRole`] など）。
//! テンプレートのアプリには配線しない（ADR-0042「オーナーの決定」3）。
//!
//! ## 組み立て
//!
//! ```text
//! JoinerConfig（固定した鍵の一覧・自分の aud・ロールの一覧・権限の登録簿・監査・見直しの規則）
//!   ＋ 通信の口（IssuerTransport。アプリが差し込む）
//!   → JoinerRole::open → JoinerRole::auth_state() → 今までと同じ auth_routes・require_auth
//! ```
//!
//! ## 通信の口（決定 §3）
//!
//! banto は TLS も HTTP のクライアントも持たない。アプリが、発行元への **1 往復**（[`IssuerRequest`] →
//! [`IssuerReply`]）を行う非同期の関数を渡す。要求の本文（JSON）と応答の解釈は banto が持つので、
//! アプリは中身を読まずに運ぶだけでよい。**関数の約束**:
//!
//! - 相手が固定した発行元であると確かめた、暗号化された通信であること（同じ PC でも）。
//! - [`IssuerRequest::credential`] が `true` の要求には、アプリごとの資格を
//!   `Authorization: Bearer bis1_…` で付ける（資格はアプリが持ち、banto には渡さない）。
//! - 発行元の応答が来たら、状態が何であっても [`IssuerReply::Response`] で返す（中継が作った 502 も）。
//!   [`IssuerReply::Unreachable`] は、**接続できない・時間切れ**のときだけ。接続先の身元（TLS の
//!   証明書）が合わないときは `Unreachable` にしない: [`IssuerReply::Response`] に、発行元が返さない
//!   状態（例えば 495）を入れて返す（「確かめられない」になり、その要求は断られる）。
//! - 本文をログに出さない（パスワード・証明が入っている）。
//!
//! ## 応答から結果の 4 通りへ（決定 §6）
//!
//! | 発行元の応答                                         | ログイン                         | 見直し                             |
//! | ---------------------------------------------------- | -------------------------------- | ---------------------------------- |
//! | 200 `issued`／`renewed` で、証明を確かめられた       | ① セッションを作る               | ① ロール・権限を入れ替える         |
//! | 200 `revoked` と、知っている `reason`                | （来ない。来たら ④）             | ② セッションを切る                 |
//! | 200 `invalid_credentials`                            | 違う資格情報（失敗を数える）     | （来ない。来たら ④）               |
//! | 200 `password_change_required`（Issue #1351）        | 断る（発行元で変えるよう案内。失敗に数えない） | （来ない。来たら ④）  |
//! | 429                                                  | 上限（`Retry-After` を写す）     | ④                                  |
//! | 届かない（[`IssuerReply::Unreachable`]・時間切れ）   | ③ 503（`IdentityUnreachable`）   | ③ 最後の証明のまま通す（上限まで） |
//! | 401・そのほかの状態・読めない本文・確かめられない証明 | ④ 503（`IdentityUnverified`）＋知らせる | ④ その要求を断る＋知らせる  |
//!
//! ④ は ③ と混ぜない（偽の応答や取り違えを通す穴になる）。④ のとき、権限は更新せず、見直しの時刻も
//! 進めない。**自分の利用者の表へ戻ることは、どの場合もしない**。`revoked` でも、`reason` が欠けている・
//! 知らない値の応答は、発行元の応答の形（段 B2b）ではないので ④（セッションは切らない）。
//!
//! ## 画面へ伝えること（段 B5a）
//!
//! ③ と ④ を、画面が区別できる形で返す（2026-12-12 のオーナーの決定）。どれも秘密は含まない。
//!
//! - **ログイン**: ③ は `LoginOutcome::IdentityUnreachable`、④ は `LoginOutcome::IdentityUnverified`。
//!   `POST /api/auth/login` はどちらも 503 で、本文は `{kind,message}`（`kind` は `identity_unreachable`・
//!   `identity_unverified`）。`nonce` の表がいっぱい・認証モードの切り替えと重なった、は今までどおり
//!   `LoginOutcome::Unavailable`（自前のアカウントの 503 と同じ本文）。
//! - **ログイン済みのセッション**: `GET /api/auth/identity` の応答に `identityLink`（[`IdentityLink`]）が
//!   付く。③ で最後の証明のまま通している間は `state` が `unreachable`、確かめられた応答で `verified` に
//!   戻る。④ はその要求を断るので 200 には現れず、この口は 503 と `kind` = `identity_unverified` を返す
//!   （`require_auth` の 500 は変えない）。
//! - **利用者の管理先**: [`JoinerConfig::user_management`] に設定したときだけ、`GET /api/auth/status` に
//!   `userManagement`（[`UserManagement`]）を出す（[`JoinerRole::fill_status_extras`]・
//!   `banto_server::identity::joiner_auth_status_router`）。資格なしで読める口なので、出すのは設定した
//!   表示名と人向けの URL だけ（`iss`・`aud`・通信の宛先・資格は出さない）。
//!   キー `userManagement` は予約で、アプリの欄の同じ名前のキーは先に除く（未設定なら出ない）。
//!
//! ## 監査（決定 §8、段 B4）
//!
//! ログインとログアウトを、自前のアカウントの `audited_credential_verifier`・`audit_logout_middleware` と
//! 同じ形で、参加のアプリの `audit_log` に書く（`origin` は `rest`、`resource` は `auth`）。
//!
//! | 起きたこと                                   | 行                                                                 |
//! | -------------------------------------------- | ------------------------------------------------------------------ |
//! | 発行元が証明を出し、確かめられた             | `login`（主体は証明の写し。`actor_uid` = `sub`、`actor_id` は NULL） |
//! | 発行元が「違う資格情報」と答えた             | `login_failed`（`actor_username` は試した名前を切り詰めたもの。主体のほかの列は NULL） |
//! | 自分の上限（429）・発行元の上限（429）       | 書かない（自前のログインの 429 と同じ。conventions §1）            |
//! | ③ 届かない・④ 確かめられない・控えがいっぱい | 書かない（下の理由）                                               |
//! | ログアウト                                   | `audit_logout_middleware` が、切ったセッションの主体で `logout`    |
//!
//! ③・④ を書かないのは、資格情報が判定されていないので失敗の数に入らず（上限が掛からない）、発行元が
//! 止まっている間、資格情報なしで叩ける口から監査の行をいくらでも増やせてしまうため（conventions §1
//! 「資格情報なしで叩ける認証系は監査を増幅させない」）。④ は知らせ（[`JoinerAlertSink`]）に出る。
//! `login` を書くのは、自前のログインと同じく「資格情報が正しいと確かめた」時点で、その後に認証モードの
//! 切り替えでトークンを出さなかったときも行は残る。
//!
//! ログアウトの口は今までと同じ `audit_logout_middleware` で包む（[`LogoutAuditState`] の `auth` に
//! [`JoinerRole::auth_state`] を渡す）。主体は `AuthState::audit_actor` が、切る前の束ねから作る。
//!
//! [`LogoutAuditState`]: crate::routes::LogoutAuditState
//!
//! ## 守っていること
//!
//! - `nonce` は要求ごとの控え（`PendingRequest`）に結び付け、その控えを応答の確かめ（鍵の追いつきの
//!   後の確かめ直しを含む）まで持ち続ける。並行するログイン・見直しの応答を取り違えても、別の要求には
//!   結び付かない。控えは、**どの終わり方でも**表から外す（違う資格情報・確かめられない応答・届かない・
//!   要求の future が捨てられた、のどれでも。`nonce` の表が、終わった要求の値で埋まらない）。
//! - 見直しの結果を当てはめる時刻は、**応答を受けた時刻**（単調時計）。上限の直前に出した見直しの
//!   応答が、期限の後に届いても、切れたセッションは生き返らない。
//! - 同じセッションの見直しは同時に 1 本だけ。見直しの時期に来た、同じセッションのほかの要求は、その
//!   1 本の**結果を待ち**、同じ結果で判断する（①新しい権限 ②切れている ③最後の証明で通す ④断る）。
//!   結果が出る前に、古い権限で通すことはしない。見直しの時期でない要求は待たない。待ち時間には上限が
//!   ある（1 往復ごとに [`JoinerConfig::request_timeout`]。過ぎたら ③）。見直しを出した要求が途中で
//!   捨てられたら、待っていた要求の 1 つが出し直す。
//! - 見直しは待つので、結果は**待った後のトークンの状態**に当てはめる（待つ間にログアウト・期限切れ・
//!   認証モードの切り替えがあったトークンは通さない）。
//! - 証明・`nonce`・パスワードは、ログ・知らせ・`Debug` に出さない。

use std::net::{IpAddr, Ipv4Addr};
use std::ops::Deref;
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use banto_admin_services::audit::{AuditActor, AuditLogService};
use banto_admin_services::permissions::{PermissionCatalog, PermissionKey};
use banto_admin_services::settings::{AuthSettings, SettingsService};
use banto_core::BantoError;
use banto_identity::{
    Audience, Claims, Joiner, KeyList, MonotonicTime, Nonce, NonceTable, NonceTableFull,
    PendingRequest, RefreshAction, RefreshDecision, RefreshOutcome, RefreshPolicy, RefreshState,
    VerifyError, DEFAULT_TTL_SECS,
};
use futures_util::future::BoxFuture;
use serde::Deserialize;
use tokio::sync::watch;
use uuid::Uuid;

use super::*;

#[cfg(test)]
mod tests;

const LOGIN_PATH: &str = "/api/identity/login";
const REVIEW_PATH: &str = "/api/identity/review";
const KEYS_PATH: &str = "/api/identity/keys";
const CHAIN_PATH: &str = "/api/identity/keys/chain";

/// 出した `nonce` を覚えておく間（応答を待つ間。証明の `ttl` の既定と同じ）。
const NONCE_LIFETIME: Duration = Duration::from_secs(DEFAULT_TTL_SECS);

/// 既定の知らせ（標準エラー）を、続けて出さない間。
const ALERT_LOG_INTERVAL: Duration = Duration::from_secs(60);

// ---- 通信の口 ---------------------------------------------------------------

/// 発行元への要求のメソッド。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IssuerMethod {
    Get,
    Post,
}

/// 発行元への 1 つの要求。アプリの通信の口が、そのまま運ぶ。
///
/// `Debug` に本文は出ない（パスワード・証明が入っている）。
#[derive(Clone)]
pub struct IssuerRequest {
    pub method: IssuerMethod,
    /// 発行元の待ち受けの中のパス（問い合わせの文字列つき）。例 `/api/identity/login`。
    pub path: String,
    /// 本文（`application/json`）。`Get` では空。
    pub body: Vec<u8>,
    /// アプリごとの資格（`Authorization: Bearer bis1_…`）を付ける要求か。鍵の一覧と鎖は付けない。
    pub credential: bool,
}

impl std::fmt::Debug for IssuerRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IssuerRequest")
            .field("method", &self.method)
            .field("path", &self.path)
            .field("credential", &self.credential)
            .finish_non_exhaustive()
    }
}

/// 発行元（または途中の中継）が返した HTTP の応答。`Debug` に本文は出ない。
#[derive(Clone)]
pub struct IssuerResponse {
    /// HTTP の状態。
    pub status: u16,
    pub body: Vec<u8>,
    /// 見出し `Retry-After` の秒（あれば）。429 のときに、利用者への応答に写す。
    pub retry_after: Option<Duration>,
}

impl std::fmt::Debug for IssuerResponse {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IssuerResponse")
            .field("status", &self.status)
            .finish_non_exhaustive()
    }
}

/// 1 往復の結果。「応答が来た」と「届かない」を分ける（決定 §6 の ③ と ④ を混ぜないため）。
#[derive(Debug, Clone)]
pub enum IssuerReply {
    /// 応答が来た（状態は何でも）。
    Response(IssuerResponse),
    /// 接続できない・時間切れ。**これだけ**が「届かない」（③）。
    Unreachable,
}

/// アプリが差し込む、発行元への 1 往復（決定 §3。`CredentialVerifier` と同じ、クロージャの形）。
/// 約束はモジュールの「通信の口」。
pub type IssuerTransport =
    Arc<dyn Fn(IssuerRequest) -> BoxFuture<'static, IssuerReply> + Send + Sync>;

// ---- 運用への知らせ ---------------------------------------------------------

/// どのやり取りの応答か。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JoinerExchange {
    /// ログインの引き換え。
    Login,
    /// セッションの見直し。
    Review,
}

/// 応答を確かめられなかった理由（決定 §6 の ④）。秘密は含まない。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnverifiableCause {
    /// 想定していない状態（401 = アプリごとの資格が通らない、など）。
    Status(u16),
    /// 200 だが本文が読めない・知らない `result`。
    Body,
    /// 証明・鍵の一覧・引き継ぎの確かめに失敗した（署名・`iss`・`aud`・`nonce`・`ttl` など）。
    Verify(VerifyError),
    /// 証明は確かめられたが、要求と合わない欄がある（中身は欄の名前）。
    Mismatch(&'static str),
}

impl std::fmt::Display for UnverifiableCause {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Status(401) => {
                f.write_str("状態 401（アプリごとの資格が通りません。資格を確かめてください）")
            }
            Self::Status(status) => write!(f, "想定していない状態 {status}"),
            Self::Body => f.write_str("本文を読めません"),
            Self::Verify(err) => write!(f, "確かめに失敗しました（{err}）"),
            Self::Mismatch(field) => write!(f, "要求と合わない欄があります（{field}）"),
        }
    }
}

/// 運用への知らせ（④）: 発行元の応答を確かめられず、要求を断った。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JoinerAlert {
    pub exchange: JoinerExchange,
    pub cause: UnverifiableCause,
}

/// 知らせの受け口。既定（[`JoinerConfig::alert`] が `None`）は標準エラーへの 1 行で、60 秒に 1 行まで
/// （省いた件数を次の行に書く。ADR-0004 の `eprintln!` の流儀）。アプリが監査・通知に流すなら差し替える。
/// 要求の処理の中で呼ぶので、待たない・重い処理をしないこと。
pub type JoinerAlertSink = Arc<dyn Fn(&JoinerAlert) + Send + Sync>;

fn stderr_alert_sink() -> JoinerAlertSink {
    let state = Mutex::new((None::<Instant>, 0u64));
    Arc::new(move |alert| {
        let mut state = state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if state.0.is_some_and(|at| at.elapsed() < ALERT_LOG_INTERVAL) {
            state.1 += 1;
            return;
        }
        let exchange = match alert.exchange {
            JoinerExchange::Login => "ログイン",
            JoinerExchange::Review => "見直し",
        };
        eprintln!(
            "banto-server: 発行元の応答を確かめられないため、要求を断りました（{exchange}: {}。この前に省いた知らせ {} 件）",
            alert.cause, state.1
        );
        *state = (Some(Instant::now()), 0);
    })
}

// ---- 組み立て ---------------------------------------------------------------

/// 参加のアプリが固定する値と、規則の設定。
#[derive(Clone)]
pub struct JoinerConfig {
    /// 固定した鍵の一覧（アプリが、参加のときに指紋を見比べて確かめたもの）。`iss` はこの中の値を使う。
    pub key_list: KeyList,
    /// 自分の宛先。発行元に登録した `aud` と同じ値。
    pub aud: Audience,
    /// このアプリが知っているロール。一覧に無いロールの証明は断る（④）。
    pub roles: Vec<String>,
    /// このアプリの権限の登録簿。証明の `perms` のうち、ここにあるものだけをセッションが持つ。
    pub permissions: PermissionCatalog,
    /// このアプリの監査（`audit_log`）。ログインの成功・失敗をここに書く（モジュールの「監査」。
    /// ログアウトは `audit_logout_middleware`）。
    pub audit: AuditLogService,
    /// 見直しの時期（60 秒）・届かなかった後の間（10 秒）・「保持」の上限（24 時間）。
    pub refresh: RefreshPolicy,
    /// 発行元への 1 往復を待つ上限。過ぎたら「届かない」（③）。既定 10 秒。
    pub request_timeout: Duration,
    /// 応答を待っている `nonce` の数の上限。既定 4096。いっぱいの間、新しいログインは 503、
    /// 見直しの要る要求は失敗する（状態は変えない）。
    pub nonce_capacity: usize,
    /// ④ の知らせの受け口。`None` なら標準エラー（[`JoinerAlertSink`]）。
    pub alert: Option<JoinerAlertSink>,
    /// 利用者の管理先（画面の「利用者は〈発行元〉で管理しています」の案内）。既定は `None`（出さない）。
    /// 設定したときだけ、`GET /api/auth/status` に `userManagement` として出る
    /// （[`JoinerRole::status_extras`]）。**資格なしで読める口に出る値**なので、ここに書いたものだけが
    /// 出る（`iss`・`aud`・通信の宛先からは作らない）。
    pub user_management: Option<UserManagement>,
}

impl JoinerConfig {
    /// 規則は既定（ADR-0042「オーナーの決定」8）で組み立てる。
    pub fn new<R: Into<String>>(
        key_list: KeyList,
        aud: Audience,
        roles: impl IntoIterator<Item = R>,
        permissions: PermissionCatalog,
        audit: AuditLogService,
    ) -> Self {
        Self {
            key_list,
            aud,
            roles: roles.into_iter().map(Into::into).collect(),
            permissions,
            audit,
            refresh: RefreshPolicy::default(),
            request_timeout: Duration::from_secs(10),
            nonce_capacity: 4096,
            alert: None,
            user_management: None,
        }
    }
}

/// [`UserManagement`] に入れられない値。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UserManagementError {
    /// 表示名が空・長すぎる（[`UserManagement::NAME_MAX_CHARS`] 文字まで）・制御文字を含む。
    Name,
    /// URL が `https://`・`http://` で始まらない、ホストが無い、利用者名・パスワードの部分（`@`）を
    /// 持つ、空白・制御文字を含む、長すぎる（[`UserManagement::URL_MAX_BYTES`] バイトまで）。
    Url,
}

impl std::fmt::Display for UserManagementError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Name => "利用者の管理先の表示名が正しくありません",
            Self::Url => "利用者の管理先の URL が正しくありません",
        })
    }
}

impl std::error::Error for UserManagementError {}

/// 利用者の管理先: 参加のアプリの画面が「利用者は〈表示名〉で管理しています」と出すための値
/// （`GET /api/auth/status` の `userManagement`）。
///
/// **資格なしで読める口に出る**ので、入れられるのは、人に見せる表示名と、人がブラウザで開く URL だけ。
/// 通信の口の宛先（発行元の API の URL）や資格を入れる所ではない: URL は、利用者名・パスワードの部分
/// （`user:pass@`）を持つものを断る。欄は外から書けず、[`UserManagement::new`]・
/// [`UserManagement::with_url`] の確かめを通った値だけを持つ。
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct UserManagement {
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    url: Option<String>,
}

impl UserManagement {
    /// 表示名の長さの上限（文字数）。
    pub const NAME_MAX_CHARS: usize = 100;
    /// URL の長さの上限（バイト数）。
    pub const URL_MAX_BYTES: usize = 2048;

    /// 表示名だけの管理先（前後の空白は落とす）。
    pub fn new(name: impl Into<String>) -> Result<Self, UserManagementError> {
        let name = name.into().trim().to_owned();
        if name.is_empty()
            || name.chars().count() > Self::NAME_MAX_CHARS
            || name.chars().any(char::is_control)
        {
            return Err(UserManagementError::Name);
        }
        Ok(Self { name, url: None })
    }

    /// 人がブラウザで開く URL（発行元の利用者の画面など）を足す。`https://`・`http://` だけ。
    pub fn with_url(mut self, url: impl Into<String>) -> Result<Self, UserManagementError> {
        let url = url.into();
        let rest = url
            .strip_prefix("https://")
            .or_else(|| url.strip_prefix("http://"))
            .ok_or(UserManagementError::Url)?;
        let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
        if authority.is_empty()
            || authority.contains('@')
            || authority.contains('\\')
            || url.len() > Self::URL_MAX_BYTES
            || url.chars().any(|c| c.is_control() || c.is_whitespace())
        {
            return Err(UserManagementError::Url);
        }
        self.url = Some(url);
        Ok(self)
    }

    /// 表示名。
    pub fn name(&self) -> &str {
        &self.name
    }

    /// 人向けの URL（設定していれば）。
    pub fn url(&self) -> Option<&str> {
        self.url.as_deref()
    }
}

/// `GET /api/auth/status` の、利用者の管理先のキー。
pub const USER_MANAGEMENT_STATUS_KEY: &str = "userManagement";

/// 参加のセッションと発行元のつながり（[`IdentityLink::state`]）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum IdentityLinkState {
    /// 最後の見直し（または引き換え）は、確かめられた応答で終わった。
    Verified,
    /// ③ 最後の試みは発行元に届かず、最後の証明のまま通している（権限の変更は反映されていない）。
    /// 確かめられた応答で [`IdentityLinkState::Verified`] に戻る。
    Unreachable,
}

/// 参加のセッションの、発行元とのつながり（`GET /api/auth/identity` の `identityLink`、段 B5a）。
///
/// ④（確かめられない）は、その要求を断るのでここには現れない（`GET /api/auth/identity` は 503 と
/// `kind` = `identity_unverified`）。時刻は、壁の時計ではなく**経過**で返す（アプリの単調時計で数えた
/// 値。サーバーとブラウザの時計のずれに左右されない）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IdentityLink {
    pub state: IdentityLinkState,
    /// 最後に**確かめられた応答**（引き換え・成功した見直し）を得てからの秒数。
    pub verified_seconds_ago: u64,
}

/// 鍵の一覧の追いつき（[`JoinerRole::catch_up_keys`]）の失敗。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyCatchUpError {
    /// 発行元に届かない。
    Unreachable,
    /// 最後に信じた鍵が、発行元の鎖に無い（漏れた・失ったときの作り直しで鎖が切れた）。
    /// アプリが、指紋の見比べから固定をやり直す。
    ChainBroken,
    /// 応答は来たが確かめられない。
    Unverifiable(UnverifiableCause),
}

struct Shared {
    iss: String,
    aud: Audience,
    roles: Vec<String>,
    permissions: PermissionCatalog,
    audit: AuditLogService,
    refresh: RefreshPolicy,
    request_timeout: Duration,
    transport: IssuerTransport,
    /// 今、信じている鍵の一覧（固定したもの、または鎖で追いついたもの）。
    keys: RwLock<KeyList>,
    nonces: Mutex<NonceTable>,
    /// 署名が通らなかったときの、自動の追いつきを最後に試みた時刻（続けて試みない）。
    catch_up_tried: Mutex<Option<Instant>>,
    alert: JoinerAlertSink,
    user_management: Option<UserManagement>,
}

/// 参加の役の 1 まとまり（発行元の側の `IssuerRole` の対）。
///
/// 参加のアプリは、起動のときにこれを 1 つ作り、[`JoinerRole::auth_state`] の `AuthState` を今までと同じ
/// `auth_routes`・`require_auth` に渡す。`users_router`・`extra_auth_router`（パスワードの変更など）は
/// 載せない（利用者を持つのは発行元）。写しは同じ中身（鍵の一覧・`nonce` の表）を共有する。
#[derive(Clone)]
pub struct JoinerRole {
    shared: Arc<Shared>,
    login_origin: &'static str,
}

impl JoinerRole {
    /// `transport` は、発行元への 1 往復（約束はモジュールの「通信の口」）。
    pub fn open(
        config: JoinerConfig,
        transport: impl Fn(IssuerRequest) -> BoxFuture<'static, IssuerReply> + Send + Sync + 'static,
    ) -> Self {
        Self {
            login_origin: "rest",
            shared: Arc::new(Shared {
                iss: config.key_list.iss.clone(),
                aud: config.aud,
                roles: config.roles,
                permissions: config.permissions,
                audit: config.audit,
                refresh: config.refresh,
                request_timeout: config.request_timeout,
                transport: Arc::new(transport),
                keys: RwLock::new(config.key_list),
                nonces: Mutex::new(NonceTable::new(config.nonce_capacity)),
                catch_up_tried: Mutex::new(None),
                alert: config.alert.unwrap_or_else(stderr_alert_sink),
                user_management: config.user_management,
            }),
        }
    }

    /// 参加のアプリの `AuthState`（既定の `TokenPolicy`・`RateLimitPolicy`）。
    ///
    /// ログイン（`POST /api/auth/login`）は発行元との引き換えになり、セッションは見直しの規則で
    /// 発行元と照合する。grant（ADR-0017）・認証モードの世代（ADR-0034 §6）・無操作の期限・ログアウトは
    /// 今のまま効く。ログインの失敗の上限（`RateLimitPolicy`）は、発行元へ中継する**前**に掛かる
    /// （決定 §6。発行元は別に `aud`＋利用者の IP で数える）。
    ///
    /// ログインの成功・失敗は [`JoinerConfig::audit`] に書く。ログアウトの監査は、自前のアカウントの
    /// アプリと同じく、`auth_routes` を `audit_logout_middleware` で包んで付ける（モジュールの「監査」）。
    pub fn auth_state(&self) -> AuthState {
        self.auth_state_with_policies(
            TokenPolicy::default(),
            TokenPolicy::remembered_default(),
            RateLimitPolicy::default(),
        )
    }

    /// [`JoinerRole::auth_state`] を、期限と上限を指定して。セッションの期限（`absolute_ttl`）は、
    /// 通常のセッションの「止まっている間の上限」でもある（決定 §6）。
    pub fn auth_state_with_policies(
        &self,
        token_policy: TokenPolicy,
        remembered_policy: TokenPolicy,
        rate_limit: RateLimitPolicy,
    ) -> AuthState {
        AuthState::with_policies(
            // 呼ばれない: 参加の状態のログインは、発行元との引き換えだけ。
            |_, _| Box::pin(async { None }),
            SessionValidation::External(self.clone()),
            token_policy,
            remembered_policy,
            rate_limit,
        )
    }

    /// Build once alongside the live auth state. Its private sessions and
    /// persistent rate limiter serve only the switch to issuer login (#1212).
    /// Supply the permission keys required by this app's auth-mode guard in
    /// addition to the admin role (empty for a role-only guard). Set the
    /// audit origin in trusted wiring ("rest", "tauri" or "cli").
    pub fn admin_login_probe(
        &self,
        required_permissions: Vec<PermissionKey>,
        origin: &'static str,
    ) -> JoinerAdminLoginProbe {
        let role = Self {
            login_origin: origin,
            shared: self.shared.clone(),
        };
        JoinerAdminLoginProbe {
            auth: role.auth_state(),
            required_permissions,
        }
    }

    /// 設定した利用者の管理先（[`JoinerConfig::user_management`]）。
    pub fn user_management(&self) -> Option<&UserManagement> {
        self.shared.user_management.as_ref()
    }

    /// `GET /api/auth/status` に足す欄: 利用者の管理先を設定していれば
    /// `{"userManagement":{"name":…,"url":…}}`、していなければ空。
    ///
    /// 自分で `status` の口を持つアプリは、アプリの欄にこれを重ねるのではなく、
    /// [`JoinerRole::fill_status_extras`] を使う（未設定のときに、アプリの欄の同じ名前のキーを残さない）。
    pub fn status_extras(&self) -> serde_json::Map<String, serde_json::Value> {
        let mut extras = serde_json::Map::new();
        self.fill_status_extras(&mut extras);
        extras
    }

    /// `GET /api/auth/status` のアプリの欄に、利用者の管理先を当てはめる。
    ///
    /// キー `userManagement`（[`USER_MANAGEMENT_STATUS_KEY`]）は参加の側が予約している: **先に**
    /// アプリの欄からそのキーを除き、**その後に**、設定した管理先だけを足す。未設定なら、アプリの欄に
    /// 同じ名前のキーがあっても応答には出ない（資格なしで読める口に、検査を通っていない値を
    /// 管理先として出さない）。
    ///
    /// `banto_server::identity::joiner_auth_status_router` が使う。自分で `status` の口を持つアプリも、
    /// 自分の欄を作った最後にこれを呼ぶ（`AuthStatusExtras` の中から呼べる。待たない）。
    pub fn fill_status_extras(&self, extras: &mut serde_json::Map<String, serde_json::Value>) {
        extras.remove(USER_MANAGEMENT_STATUS_KEY);
        if let Some(management) = &self.shared.user_management {
            let value = serde_json::to_value(management).expect("plain strings serialize");
            extras.insert(USER_MANAGEMENT_STATUS_KEY.to_owned(), value);
        }
    }

    /// 今、信じている鍵の一覧。追いついた後の値を、アプリが置き場に書き戻すのに使える
    /// （書き戻さなくても、次の起動で固定した一覧から同じ鎖をたどり直す）。
    pub fn key_list(&self) -> KeyList {
        self.shared.trusted_keys()
    }

    /// 予定した鍵の更新に追いつく（決定 §5）: 発行元の `GET /api/identity/keys/chain?from=<今の kid>` と
    /// `GET /api/identity/keys` を通信の口で取り、最後に信じた鍵から引き継ぎの鎖を 1 段ずつ確かめ、
    /// 着いた鍵で一覧を確かめて、信じる一覧を入れ替える。
    ///
    /// 証明の署名が、信じている鍵（今の鍵と次の鍵）のどれでも通らなかったときに、中で 1 回だけ呼ぶ
    /// （続けては試みない）ので、アプリが呼ばなくても更新をまたげる。アプリが周期で呼んでもよい。
    pub async fn catch_up_keys(&self) -> Result<KeyList, KeyCatchUpError> {
        self.shared.catch_up_keys().await
    }
}

/// The joining app's checked save for requiring login (ADR-0042, #1212).
/// Clones share the same login-attempt limits and issuer configuration.
#[derive(Clone)]
pub struct JoinerAdminLoginProbe {
    auth: AuthState,
    required_permissions: Vec<PermissionKey>,
}

impl JoinerAdminLoginProbe {
    /// Save through the service built with `without_local_accounts()`. The
    /// caller authorizes and audits the settings mutation as on its other
    /// transports. The supplied credentials are only for proving that a
    /// new administrator session will work after the switch.
    pub async fn require_login(
        &self,
        settings: &SettingsService,
        config: &AuthSettings,
        disabled_permissions: Option<&[PermissionKey]>,
        ip: Option<IpAddr>,
        username: &str,
        password: &str,
    ) -> Result<(), BantoError> {
        settings
            .require_joiner_login(
                config,
                disabled_permissions,
                self.check(ip, username, password),
            )
            .await
    }

    async fn check(
        &self,
        ip: Option<IpAddr>,
        username: &str,
        password: &str,
    ) -> Result<(), BantoError> {
        let token = match self
            .auth
            .login_rate_limited(ip, username, password, false)
            .await
        {
            LoginOutcome::Success(token) => token,
            // Issue #1351: 変更が済むまで、発行元の管理者とは確かめられない。
            LoginOutcome::InvalidCredentials | LoginOutcome::PasswordChangeRequired => {
                return Err(BantoError::Unauthorized)
            }
            LoginOutcome::IdentityUnreachable => {
                return Err(BantoError::Other("発行元に接続できません".into()))
            }
            LoginOutcome::IdentityUnverified => return Err(ExternalRefusal::Unverifiable.into()),
            LoginOutcome::RateLimited { retry_after } => {
                return Err(BantoError::BadRequest(format!(
                    "ログイン試行の上限に達しました。{} 秒後にお試しください",
                    retry_after.as_secs()
                )))
            }
            LoginOutcome::Unavailable | LoginOutcome::LoginDisabled => {
                return Err(ExternalRefusal::Busy.into())
            }
        };
        // Destroy the private token even when a recheck is cancelled at an await.
        struct TrialSession<'a>(&'a AuthState, String);
        impl Drop for TrialSession<'_> {
            fn drop(&mut self) {
                self.0.logout(&self.1);
            }
        }
        let trial = TrialSession(&self.auth, token);
        let (session, permissions, link) = self
            .auth
            .authenticate_external_with_link(&trial.1)
            .await
            .expect("probe always holds an external auth state")?
            .ok_or(BantoError::Unauthorized)?;
        if !link.is_some_and(|link| link.state == IdentityLinkState::Verified) {
            return Err(BantoError::Other("発行元に接続できません".into()));
        }
        if session.identity.role != banto_admin_services::Role::Admin.as_str()
            || !self
                .required_permissions
                .iter()
                .all(|key| permissions.has(key))
        {
            return Err(BantoError::Forbidden);
        }
        Ok(())
    }
}

// ---- 発行元とのやり取り -----------------------------------------------------

#[derive(Deserialize)]
#[serde(tag = "result", rename_all = "snake_case")]
enum LoginAnswer {
    Issued {
        assertion: String,
    },
    InvalidCredentials,
    /// パスワードは合っているが、変えるまで使えないアカウント（Issue #1351、D6）。証明は来ない。
    PasswordChangeRequired,
}

#[derive(Deserialize)]
#[serde(tag = "result", rename_all = "snake_case")]
enum ReviewAnswer {
    Renewed {
        assertion: String,
    },
    /// `reason` は、発行元の応答の形（段 B2b の `revoked_reason_code`）であることを確かめるためだけに
    /// 読む（欠けている・知らない値の応答は、失効として扱わない）。値そのものは使わない（発行元の監査にある）。
    Revoked {
        #[serde(rename = "reason")]
        _reason: RevokedReason,
    },
}

/// 発行元が失効の応答に入れる理由（`banto_admin_services::identity::revoked_reason_code` の値の一覧）。
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum RevokedReason {
    Invalid,
    Audience,
    Account,
    Generation,
    IssuerGeneration,
    Expired,
}

#[derive(Deserialize)]
#[serde(tag = "result", rename_all = "snake_case")]
enum ChainAnswer {
    Chain { handovers: Vec<String> },
    UnknownKey,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct KeysAnswer {
    key_list: String,
}

/// 見直しの 1 往復の結果。
enum Reviewed {
    Renewed {
        assertion: String,
        claims: Box<Claims>,
    },
    Revoked,
    Unreachable,
    Unverifiable(UnverifiableCause),
    /// `nonce` の表がいっぱいで、要求を出せなかった。
    Busy,
}

/// 出した `nonce` の控えと、その後始末。要求を出した処理が、応答の確かめを終えるまで持つ。
///
/// drop で、控えを `nonce` の表から外す（確かめに通って使い切った後なら何もしない）。早い `return`・
/// 確かめられない応答・届かない・要求の future が捨てられた、のどの終わり方でも、表に値を残さない。
struct HeldNonce<'a> {
    shared: &'a Shared,
    request: PendingRequest,
}

impl Deref for HeldNonce<'_> {
    type Target = PendingRequest;

    fn deref(&self) -> &PendingRequest {
        &self.request
    }
}

impl Drop for HeldNonce<'_> {
    fn drop(&mut self) {
        self.shared
            .nonces
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .release(&self.request);
    }
}

fn mono(elapsed: Duration) -> MonotonicTime {
    MonotonicTime::from_elapsed(elapsed)
}

impl Shared {
    fn trusted_keys(&self) -> KeyList {
        self.keys.read().expect("joiner key lock poisoned").clone()
    }

    fn alert(&self, exchange: JoinerExchange, cause: UnverifiableCause) {
        (self.alert)(&JoinerAlert { exchange, cause });
    }

    /// 新しい `nonce` を覚え、その要求の控えを返す。乱数は `uuid` v4 の 16 バイト（予測できない
    /// 122 ビット。セッションのトークンと同じ源）。控えは、drop で表から外れる（[`HeldNonce`]）。
    fn remember_nonce(&self, now: Duration) -> Result<HeldNonce<'_>, NonceTableFull> {
        let nonce = Nonce::from_bytes(*Uuid::new_v4().as_bytes());
        let request = self
            .nonces
            .lock()
            .expect("joiner nonce lock poisoned")
            .remember(nonce, mono(now), NONCE_LIFETIME)?;
        Ok(HeldNonce {
            shared: self,
            request,
        })
    }

    /// 1 往復。待ち時間の上限を過ぎたら「届かない」。
    async fn round_trip(&self, request: IssuerRequest) -> IssuerReply {
        match tokio::time::timeout(self.request_timeout, (self.transport)(request)).await {
            Ok(reply) => reply,
            Err(_) => IssuerReply::Unreachable,
        }
    }

    fn post(path: &str, body: serde_json::Value) -> IssuerRequest {
        IssuerRequest {
            method: IssuerMethod::Post,
            path: path.to_owned(),
            body: body.to_string().into_bytes(),
            credential: true,
        }
    }

    /// 返った証明を、その要求の控えで確かめる。`previous` があれば見直し（引き継ぐ欄も見る）。
    fn verify_once(
        &self,
        token: &str,
        previous: Option<&Claims>,
        request: &PendingRequest,
        received_at: Duration,
        now: Duration,
    ) -> Result<Claims, VerifyError> {
        let keys = self.trusted_keys().keys();
        let roles: Vec<&str> = self.roles.iter().map(String::as_str).collect();
        let joiner = Joiner {
            iss: &self.iss,
            aud: &self.aud,
            keys: &keys,
            roles: &roles,
        };
        let mut nonces = self.nonces.lock().expect("joiner nonce lock poisoned");
        match previous {
            Some(previous) => joiner.verify_refresh(
                token,
                previous,
                request,
                &mut nonces,
                mono(received_at),
                mono(now),
            ),
            None => {
                joiner.verify_exchange(token, request, &mut nonces, mono(received_at), mono(now))
            }
        }
    }

    /// [`Shared::verify_once`]。署名が通らないときだけ、鍵の一覧の追いつきを 1 回試みて確かめ直す
    /// （署名で落ちた証明は `nonce` を使い切らないので、同じ控えで確かめ直せる）。
    async fn verify(
        &self,
        token: &str,
        previous: Option<&Claims>,
        request: &PendingRequest,
        received_at: Duration,
        clock: &Clock,
    ) -> Result<Claims, VerifyError> {
        match self.verify_once(token, previous, request, received_at, clock.now()) {
            Err(VerifyError::BadSignature) if self.try_catch_up().await => {
                self.verify_once(token, previous, request, received_at, clock.now())
            }
            verdict => verdict,
        }
    }

    /// 自動の追いつき。前の試みから間（`retry_after`）を置いていなければ試みない。
    async fn try_catch_up(&self) -> bool {
        {
            let mut tried = self
                .catch_up_tried
                .lock()
                .expect("joiner catch-up lock poisoned");
            if tried.is_some_and(|at| at.elapsed() < self.refresh.retry_after) {
                return false;
            }
            *tried = Some(Instant::now());
        }
        let before = self.trusted_keys();
        self.catch_up_keys()
            .await
            .is_ok_and(|after| after != before)
    }

    async fn get<T: for<'de> Deserialize<'de>>(&self, path: String) -> Result<T, KeyCatchUpError> {
        let request = IssuerRequest {
            method: IssuerMethod::Get,
            path,
            body: Vec::new(),
            credential: false,
        };
        let response = match self.round_trip(request).await {
            IssuerReply::Unreachable => return Err(KeyCatchUpError::Unreachable),
            IssuerReply::Response(response) => response,
        };
        if response.status != 200 {
            return Err(KeyCatchUpError::Unverifiable(UnverifiableCause::Status(
                response.status,
            )));
        }
        serde_json::from_slice(&response.body)
            .map_err(|_| KeyCatchUpError::Unverifiable(UnverifiableCause::Body))
    }

    async fn catch_up_keys(&self) -> Result<KeyList, KeyCatchUpError> {
        let trusted = self.trusted_keys();
        let chain = self
            .get::<ChainAnswer>(format!("{CHAIN_PATH}?from={}", trusted.current.kid()))
            .await?;
        let ChainAnswer::Chain { handovers } = chain else {
            return Err(KeyCatchUpError::ChainBroken);
        };
        let keys = self.get::<KeysAnswer>(KEYS_PATH.to_owned()).await?;
        let list =
            KeyList::verify_with_chain(&keys.key_list, &self.iss, &trusted.current, &handovers)
                .map_err(|err| KeyCatchUpError::Unverifiable(UnverifiableCause::Verify(err)))?;
        let mut current = self.keys.write().expect("joiner key lock poisoned");
        // 並んだ追いつきが、先に進んだ一覧を戻さない: 出発点が今も同じときだけ入れ替える。
        if *current == trusted {
            *current = list;
        }
        Ok(current.clone())
    }

    /// 見直しの 1 往復。返すのは結果と、**応答を受けた時刻**。
    async fn review(
        &self,
        assertion: &str,
        previous: &Claims,
        clock: &Clock,
    ) -> (Reviewed, Duration) {
        // 控えは、応答の確かめ（鍵の追いつきの後の確かめ直しを含む）までここで持ち続ける。この関数を
        // どう抜けても（future が捨てられても）、drop で表から外れる。
        let Ok(request) = self.remember_nonce(clock.now()) else {
            return (Reviewed::Busy, clock.now());
        };
        let body = serde_json::json!({
            "assertion": assertion,
            "nonce": request.nonce().to_hex(),
        });
        let reply = self.round_trip(Self::post(REVIEW_PATH, body)).await;
        let received_at = clock.now();
        let response = match reply {
            IssuerReply::Unreachable => return (Reviewed::Unreachable, received_at),
            IssuerReply::Response(response) => response,
        };
        let unverifiable = |cause| (Reviewed::Unverifiable(cause), received_at);
        if response.status != 200 {
            return unverifiable(UnverifiableCause::Status(response.status));
        }
        let Ok(answer) = serde_json::from_slice::<ReviewAnswer>(&response.body) else {
            return unverifiable(UnverifiableCause::Body);
        };
        match answer {
            ReviewAnswer::Revoked { .. } => (Reviewed::Revoked, received_at),
            ReviewAnswer::Renewed { assertion } => {
                match self
                    .verify(&assertion, Some(previous), &request, received_at, clock)
                    .await
                {
                    Ok(claims) => (
                        Reviewed::Renewed {
                            assertion,
                            claims: Box::new(claims),
                        },
                        received_at,
                    ),
                    Err(err) => unverifiable(UnverifiableCause::Verify(err)),
                }
            }
        }
    }

    /// 証明の `perms` のうち、このアプリの登録簿にあるもの。
    fn permissions_of(&self, claims: &Claims) -> SessionPermissions {
        let held: Vec<PermissionKey> = claims
            .perms
            .iter()
            .filter_map(|raw| PermissionKey::parse(raw))
            .collect();
        SessionPermissions::new(self.permissions.effective(held.iter()))
    }
}

// ---- セッションの束ね -------------------------------------------------------

/// 参加のセッションの束ね（決定 §7）: 最後の証明・その権限・見直しの状態。`sub` は証明の中にある。
pub(super) struct ExternalBinding {
    /// 最後に確かめた証明（次の見直しで、前の証明として発行元へ出す）。ブラウザへは出さない。
    assertion: String,
    claims: Claims,
    permissions: SessionPermissions,
    refresh: RefreshState,
    /// 見直しを 1 本、出している間 `Some`: その結果を待つための受け口（[`ReviewVerdict`]）。
    reviewing: Option<VerdictReceiver>,
}

/// 飛んでいる見直しの結果を、同じセッションの待っている要求へ伝える値。
#[derive(Clone, Copy)]
enum ReviewVerdict {
    /// 結果をトークンの記録に当てはめた（①入れ替えた ②切った ③最後の証明のまま）。待っていた要求は、
    /// **今の**記録で判断する（記録が無ければ通さない）。
    Settled,
    /// ④ 確かめられない: 待っていた要求も断る（知らせは、見直しを出した要求が 1 回だけ出す）。
    Unverifiable,
    /// `nonce` の表がいっぱいで、見直しを出せなかった。
    Busy,
}

type VerdictSender = watch::Sender<Option<ReviewVerdict>>;
type VerdictReceiver = watch::Receiver<Option<ReviewVerdict>>;

/// 参加の状態の照合が、要求を断った理由（`Err`）。SSE の再確認が ④ を見分けるのに使う。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExternalRefusal {
    /// ④ 発行元の応答を確かめられない。
    Unverifiable,
    /// 発行元への確かめが混んでいて、今は確かめられなかった（`nonce` の表がいっぱい・待ちの上限）。
    Busy,
}

impl From<ExternalRefusal> for BantoError {
    fn from(refusal: ExternalRefusal) -> Self {
        BantoError::Other(
            match refusal {
                ExternalRefusal::Unverifiable => {
                    "発行元の応答を確かめられないため、この要求を断りました"
                }
                ExternalRefusal::Busy => {
                    "発行元への確かめが混み合っています。少し待って、もう一度お試しください"
                }
            }
            .to_string(),
        )
    }
}

/// 証明 → セッションの identity。`id` は利用者名、`account_id` は `sub`（発行元の `account_uid`）。
fn identity_of(claims: &Claims) -> Identity {
    Identity {
        id: claims.name.clone(),
        name: claims.dn.clone(),
        role: claims.role.clone(),
        account_id: Some(claims.sub.clone()),
    }
}

/// 通した要求へ返す 1 組: セッション・その束ねの権限・発行元とのつながり（参加のアカウントの
/// セッションだけ `Some`。grant のセッションは `None`）。
///
/// 3 つは**トークンの表の同じロックの中で、同じ記録から**読む。
/// 別々に読むと、間に入ったほかの要求の見直しの結果（権限の縮小と ③ からの復旧）が片方にだけ
/// 映り、1 つの応答に古い権限と新しい `verified` が混ざる。
pub type LinkedSession = (
    AuthenticatedSession,
    SessionPermissions,
    Option<IdentityLink>,
);

/// 見直しの状態から読む、発行元とのつながり（[`IdentityLink`]）。
fn link_of(refresh: &RefreshState, now: Duration) -> IdentityLink {
    IdentityLink {
        state: if refresh.last_unreachable.is_some() {
            IdentityLinkState::Unreachable
        } else {
            IdentityLinkState::Verified
        },
        verified_seconds_ago: mono(now).saturating_since(refresh.last_verified).as_secs(),
    }
}

/// 今の記録の [`LinkedSession`]（呼び出し側が、トークンの表のロックを持ったまま呼ぶ）。
fn passed_of(record: &TokenRecord, now: Duration) -> LinkedSession {
    (
        session_of(record),
        record_permissions(record),
        record
            .external
            .as_ref()
            .map(|binding| link_of(&binding.refresh, now)),
    )
}

fn session_of(record: &TokenRecord) -> AuthenticatedSession {
    AuthenticatedSession {
        identity: record.identity.clone(),
        grant: record.grant.clone(),
        stamp: None,
        audit_as_builtin_admin: record.audit_as_builtin_admin,
    }
}

/// 要求が来たときの、トークンの記録の見立て。
enum Look {
    /// 通さない（記録を消す）。
    Gone,
    /// 今の束ねのまま通す。
    Pass(LinkedSession),
    /// 見直しに出す（前の証明とその中身、結果を待つ要求へ伝える口）。
    Review(String, Box<Claims>, VerdictSender),
    /// 同じセッションの見直しが飛んでいる: その結果を待つ。
    Wait(VerdictReceiver),
}

fn first_look(record: &mut TokenRecord, policy: &RefreshPolicy, now: Duration) -> Look {
    if record.grant.is_some() {
        // grant のセッション（ADR-0017）は発行元を通らない。権限は持たない。
        return Look::Pass((session_of(record), SessionPermissions::none(), None));
    }
    let session = session_of(record);
    // 束ねを持たないアカウントのトークンは断る（世代を持たないトークンと同じ向き）。
    let Some(binding) = record.external.as_mut() else {
        return Look::Gone;
    };
    match policy.decide(&binding.refresh, mono(now)) {
        RefreshDecision::End => Look::Gone,
        RefreshDecision::Pass => Look::Pass((
            session,
            binding.permissions.clone(),
            Some(link_of(&binding.refresh, now)),
        )),
        RefreshDecision::Refresh => match &binding.reviewing {
            // 同じセッションの見直しは 1 本だけ。見直しの時期に来たほかの要求は、その結果を待つ
            // （結果が出る前に、古い権限で通さない）。
            Some(verdict) => Look::Wait(verdict.clone()),
            None => {
                let (sender, receiver) = watch::channel(None);
                binding.reviewing = Some(receiver);
                Look::Review(
                    binding.assertion.clone(),
                    Box::new(binding.claims.clone()),
                    sender,
                )
            }
        },
    }
}

/// 見直しの結果を当てはめた後の扱い。
enum Settle {
    Gone,
    Pass(LinkedSession),
    Reject(UnverifiableCause),
    Busy,
}

fn settle_review(
    record: &mut TokenRecord,
    shared: &Shared,
    reviewed: Reviewed,
    received_at: Duration,
    now: Duration,
) -> Settle {
    let Some(binding) = record.external.as_mut() else {
        return Settle::Gone;
    };
    binding.reviewing = None;
    let mut renewed = None;
    let mut cause = None;
    let outcome = match reviewed {
        Reviewed::Renewed { assertion, claims } => {
            renewed = Some((assertion, claims));
            RefreshOutcome::Renewed
        }
        Reviewed::Revoked => RefreshOutcome::Revoked,
        Reviewed::Unreachable => RefreshOutcome::Unreachable,
        Reviewed::Unverifiable(why) => {
            cause = Some(why);
            RefreshOutcome::Unverifiable
        }
        Reviewed::Busy => return Settle::Busy,
    };
    // 期限は、応答を受けた時刻でもう一度確かめられる（`apply` の中）。
    match shared
        .refresh
        .apply(&mut binding.refresh, outcome, mono(received_at))
    {
        RefreshAction::End => Settle::Gone,
        RefreshAction::Replace => {
            let (assertion, claims) = renewed.expect("a renewal carries its assertion");
            binding.permissions = shared.permissions_of(&claims);
            record.identity = identity_of(&claims);
            binding.assertion = assertion;
            binding.claims = *claims;
            Settle::Pass(passed_of(record, now))
        }
        RefreshAction::PassWithLast => Settle::Pass(passed_of(record, now)),
        RefreshAction::Reject => {
            Settle::Reject(cause.expect("only an unverifiable answer is rejected"))
        }
    }
}

fn record_permissions(record: &TokenRecord) -> SessionPermissions {
    record
        .external
        .as_ref()
        .map_or_else(SessionPermissions::none, |binding| {
            binding.permissions.clone()
        })
}

/// 見直しを出している印を、要求の future が途中で捨てられても（接続が切れた・時間切れ）下ろす。
/// そのとき、結果を伝える口は値を出さずに閉じるので、待っていた要求は見立てからやり直す（1 つが
/// 見直しを出し直す）。
struct ReviewingGuard {
    inner: Arc<Inner>,
    token: String,
    verdict: VerdictSender,
    /// 結果を当てはめた（印はそこで下ろした）。
    settled: bool,
}

impl Drop for ReviewingGuard {
    fn drop(&mut self) {
        if self.settled {
            return;
        }
        let mut tokens = self
            .inner
            .tokens
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(binding) = tokens
            .records
            .get_mut(&self.token)
            .and_then(|record| record.external.as_mut())
        {
            binding.reviewing = None;
        }
    }
}

/// 待っていた要求の、待ちの上限（見直しの 1 往復と、署名が通らないときの鍵の追いつきの 2 往復の分。
/// 見直しを出した要求は 1 往復ごとに `request_timeout` で切れるので、ふつうはここまで待たない）。
const VERDICT_WAIT_ROUND_TRIPS: u32 = 4;

/// SSE の再確認の上限（[`AuthState::external_recheck_limit`]）が、照合の待ちの上限に足す余裕。
const EXTERNAL_RECHECK_MARGIN: Duration = Duration::from_secs(5);

impl AuthState {
    /// トークンが今、生きているか（期限・認証モード）。生きていなければ消す。
    fn external_token_is_live(&self, tokens: &mut TokenTable, token: &str, now: Duration) -> bool {
        let live = tokens.records.get(token).map(|record| {
            !record.is_expired(now, &self.inner.policy_for(record)) && tokens.mode_admits(record)
        });
        if live == Some(false) {
            tokens.records.remove(token);
        }
        live == Some(true)
    }

    /// 参加の状態の、要求ごとの照合（決定 §6・§7）。返すのはセッションと、その束ねの権限。
    ///
    /// - `Ok(Some(_))`: 通す（最後の証明のまま、または見直しで入れ替えた後の値）。
    /// - `Ok(None)`: 知らない・期限の切れたトークン、束ねの無いアカウントのトークン、発行元が失効と
    ///   答えた、止まっている間の上限を過ぎた（トークンは消す）。
    /// - `Err`: 発行元の応答を確かめられない（④）、または今は確かめられなかった（混んでいる）。その
    ///   要求は断り、トークンと権限はそのまま。
    ///
    /// 同じセッションの見直しが飛んでいる間に、見直しの時期に来た要求は、その結果を待って同じ結果で
    /// 判断する（古い権限で先に通さない）。
    pub(super) async fn authenticate_external(
        &self,
        role: &JoinerRole,
        token: &str,
        idle: IdleWindow,
    ) -> Result<Option<(AuthenticatedSession, SessionPermissions)>, ExternalRefusal> {
        let passed = self.authenticate_external_linked(role, token, idle).await?;
        Ok(passed.map(|(session, permissions, _link)| (session, permissions)))
    }

    /// [`AuthState::authenticate_external`] の本体。通した要求には、セッション・権限と**同じロックの
    /// 中で読んだ**発行元とのつながりを添える（[`LinkedSession`]。通常の通過・見直しの完了・見直し待ちの
    /// どの経路でも）。
    async fn authenticate_external_linked(
        &self,
        role: &JoinerRole,
        token: &str,
        idle: IdleWindow,
    ) -> Result<Option<LinkedSession>, ExternalRefusal> {
        let shared = &role.shared;
        // 回り直すのは、待っていた見直しが結果を出さずに捨てられたときだけ（見立てからやり直す）。
        loop {
            let look = {
                let now = self.inner.clock.now();
                let mut tokens = self.inner.tokens.write().expect("auth token lock poisoned");
                if !self.external_token_is_live(&mut tokens, token, now) {
                    return Ok(None);
                }
                let record = tokens
                    .records
                    .get_mut(token)
                    .expect("token was just confirmed present");
                if idle == IdleWindow::Slide {
                    record.last_used = now;
                }
                let look = first_look(record, &shared.refresh, now);
                if matches!(look, Look::Gone) {
                    tokens.records.remove(token);
                }
                look
            };
            return match look {
                Look::Gone => Ok(None),
                Look::Pass(passed) => Ok(Some(passed)),
                Look::Review(assertion, previous, verdict) => {
                    self.review_external(shared, token, &assertion, &previous, verdict)
                        .await
                }
                Look::Wait(mut verdict) => {
                    let limit = shared.request_timeout * VERDICT_WAIT_ROUND_TRIPS;
                    let waited =
                        tokio::time::timeout(limit, verdict.wait_for(Option::is_some)).await;
                    match waited {
                        // 見直しを出した要求が捨てられた: 見立てからやり直す。
                        Ok(Err(_closed)) => continue,
                        Ok(Ok(settled)) => match *settled {
                            Some(ReviewVerdict::Settled) => Ok(self.settled_session(token)),
                            Some(ReviewVerdict::Unverifiable) => Err(ExternalRefusal::Unverifiable),
                            Some(ReviewVerdict::Busy) | None => Err(ExternalRefusal::Busy),
                        },
                        // 結果が出ないまま上限を過ぎた: 通さずに断る（古い権限では通さない）。
                        Err(_elapsed) => Err(ExternalRefusal::Busy),
                    }
                }
            };
        }
    }

    /// 見直しの結果が当てはまった後の、待っていた要求の判断: **今の**記録のセッションと権限（①なら
    /// 新しい権限、③なら最後の証明の権限）と、同じロックの中で読んだ発行元とのつながり。記録が無い
    /// （②・期限切れ・ログアウト）なら通さない。
    fn settled_session(&self, token: &str) -> Option<LinkedSession> {
        let now = self.inner.clock.now();
        let mut tokens = self.inner.tokens.write().expect("auth token lock poisoned");
        if !self.external_token_is_live(&mut tokens, token, now) {
            return None;
        }
        let record = tokens.records.get(token)?;
        record.external.as_ref()?;
        Some(passed_of(record, now))
    }

    /// 見直しを 1 本出し、結果をトークンの記録に当てはめ、待っている要求へ伝える。
    async fn review_external(
        &self,
        shared: &Shared,
        token: &str,
        assertion: &str,
        previous: &Claims,
        verdict: VerdictSender,
    ) -> Result<Option<LinkedSession>, ExternalRefusal> {
        let mut reviewing = ReviewingGuard {
            inner: self.inner.clone(),
            token: token.to_owned(),
            verdict,
            settled: false,
        };

        let (reviewed, received_at) = shared.review(assertion, previous, &self.inner.clock).await;

        // 見直しは待った。結果は、**今の**トークンの状態に当てはめる（1 つのロックの中。この後は待たない）。
        let settle = {
            let now = self.inner.clock.now();
            let mut tokens = self.inner.tokens.write().expect("auth token lock poisoned");
            reviewing.settled = true;
            if self.external_token_is_live(&mut tokens, token, now) {
                let record = tokens
                    .records
                    .get_mut(token)
                    .expect("token was just confirmed present");
                let settle = settle_review(record, shared, reviewed, received_at, now);
                if matches!(settle, Settle::Gone) {
                    tokens.records.remove(token);
                }
                settle
            } else {
                Settle::Gone
            }
        };
        // 待っている要求へ（受け手がいなければ何も起きない）。記録は、上のロックの中でもう決まっている。
        let (told, outcome) = match settle {
            Settle::Gone => (ReviewVerdict::Settled, Ok(None)),
            Settle::Pass(passed) => (ReviewVerdict::Settled, Ok(Some(passed))),
            Settle::Reject(cause) => {
                shared.alert(JoinerExchange::Review, cause);
                (
                    ReviewVerdict::Unverifiable,
                    Err(ExternalRefusal::Unverifiable),
                )
            }
            Settle::Busy => (ReviewVerdict::Busy, Err(ExternalRefusal::Busy)),
        };
        let _ = reviewing.verdict.send(Some(told));
        outcome
    }

    /// 開いている SSE の再確認（[`crate::sse`]）のための照合。参加の状態でなければ `None`。
    /// [`AuthState::revalidate_with_permissions`] と同じ 1 回の照合（無操作の期限は延ばさない）だが、
    /// 断った理由を [`ExternalRefusal`] のまま返す（④ を、保存先の一時的なエラーと見分けるため）。
    pub(crate) async fn revalidate_external(
        &self,
        token: &str,
    ) -> Option<Result<Option<(AuthenticatedSession, SessionPermissions)>, ExternalRefusal>> {
        let role = self.inner.external.clone()?;
        Some(
            self.authenticate_external(&role, token, IdleWindow::Keep)
                .await,
        )
    }

    /// REST・Tauri 共通の identity の照合（ADR-0042、#1212）。参加の状態でなければ外側は `None`。
    /// 参加の状態で無効・失効したトークンは `Some(Ok(None))`。grant には接続の状態が付かない。
    /// [`AuthState::authenticate_with_permissions`] と同じ 1 回の照合（無操作の期限を延ばす）で、
    /// 通ったセッションに発行元とのつながり（[`IdentityLink`]）を添え、断った理由は
    /// [`ExternalRefusal`] のまま返す（④ を、ほかの失敗と見分けるため）。
    ///
    /// セッション・権限・つながりは、照合が**同じロックの中で**読んだ 1 組（[`LinkedSession`]）。照合の後で
    /// 記録を読み直さない: 読み直すと、間に入ったほかの要求の見直し（復旧と権限の縮小）が
    /// つながりにだけ映り、古い権限と `verified` が 1 つの応答に混ざる。
    pub async fn authenticate_external_with_link(
        &self,
        token: &str,
    ) -> Option<Result<Option<LinkedSession>, ExternalRefusal>> {
        let role = self.inner.external.clone()?;
        let checked = self
            .authenticate_external_linked(&role, token, IdleWindow::Slide)
            .await;
        // 試験だけ: 照合が返ってから応答を組み立てるまでの間に、ほかの要求を差し込む口。
        #[cfg(test)]
        tests::after_linked_check().await;
        Some(checked)
    }

    /// トークンの参加のセッションの、発行元とのつながり（段 B5a）。参加のセッションでない（自前の
    /// アカウント・grant・知らないトークン）なら `None`。**照合はしない**（記録を読むだけ。見直しに
    /// 出さず、無操作の期限も延ばさない）ので、認可の代わりには使わない: 照合の済んだ要求の中で呼ぶ。
    /// 返すのは**呼んだ時点**の値で、先に済ませた照合の権限と同じ時点とは限らない（間にほかの要求の
    /// 見直しが入ることがある）。`GET /api/auth/identity` は、照合と同じロックの中で読んだ値を返す。
    ///
    /// **照合と並べて 1 つの応答を作るのには使わない**（Tauri のセッションを自分で持つ下流のアプリも）。
    /// 照合の後に読むと、復旧と権限の縮小で古い権限と `verified` が並び、先に読むと、正常 → 初めての
    /// タイムアウトで古い `verified` が並ぶ（切断の始まりを見逃す）。同じ時点の 1 組には
    /// [`Self::authenticate_external_with_link`] を使う。
    pub fn identity_link(&self, token: &str) -> Option<IdentityLink> {
        self.inner.external.as_ref()?;
        let now = self.inner.clock.now();
        let tokens = self.inner.tokens.read().expect("auth token lock poisoned");
        let refresh = &tokens.records.get(token)?.external.as_ref()?.refresh;
        Some(link_of(refresh, now))
    }

    /// 開いている SSE の再確認（[`crate::sse`]）が、参加のセッションの照合の結論を待つ上限。参加の
    /// 状態でなければ `None`。
    ///
    /// 照合は、自分で結論を出す: 見直しを出した要求は 1 往復ごとに `request_timeout` で切れ（③）、
    /// 待つ側は `request_timeout × VERDICT_WAIT_ROUND_TRIPS` で断る。この上限はそれより長いので、
    /// ふつうは使われない（照合が結論を出さずに居座るときの、最後の歯止め）。
    pub(crate) fn external_recheck_limit(&self) -> Option<Duration> {
        let role = self.inner.external.as_ref()?;
        Some(
            role.shared
                .request_timeout
                .saturating_mul(VERDICT_WAIT_ROUND_TRIPS)
                .saturating_add(EXTERNAL_RECHECK_MARGIN),
        )
    }

    /// 参加の状態のログイン（決定 §6 の「引き換え」）。失敗の上限の予約と数え上げは呼び出し側
    /// （`login_rate_limited`）。`entered` は入口で読んだ認証モードの世代。
    ///
    /// `ip` が分からない（`ConnectInfo` なしで動かした・上限なしの `login`）ときは、発行元へ
    /// `0.0.0.0` を申告する（発行元の IP ごとの枠は、その分が 1 つにまとまる）。
    pub(super) async fn external_login(
        &self,
        role: &JoinerRole,
        ip: Option<IpAddr>,
        username: &str,
        password: &str,
        remember: bool,
        entered: u64,
    ) -> LoginOutcome {
        let shared = &role.shared;
        let clock = &self.inner.clock;
        // 控えは、応答の確かめまでここで持ち続ける（並行するログインの応答を取り違えない）。この関数を
        // どう抜けても（違う資格情報・確かめられない応答・届かない・future が捨てられた）、drop で
        // 表から外れる。
        // 表がいっぱい（混んでいる）は ③ でも ④ でもない: 今までどおりの 503（少し待てば通る）。
        let Ok(request) = shared.remember_nonce(clock.now()) else {
            return LoginOutcome::Unavailable;
        };
        let body = serde_json::json!({
            "username": username,
            "password": password,
            "nonce": request.nonce().to_hex(),
            "clientIp": ip.unwrap_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED)).to_string(),
            "remember": remember,
        });
        let reply = shared.round_trip(Shared::post(LOGIN_PATH, body)).await;
        let received_at = clock.now();
        let response = match reply {
            // ③ 届かない: 503（理由つき）。自分の利用者の表へは戻らない。
            IssuerReply::Unreachable => return LoginOutcome::IdentityUnreachable,
            IssuerReply::Response(response) => response,
        };
        // ④ 確かめられない: 503（理由つき。③ とは別の `kind`）と、運用への知らせ。
        let unverifiable = |cause| {
            shared.alert(JoinerExchange::Login, cause);
            LoginOutcome::IdentityUnverified
        };
        match response.status {
            200 => {}
            429 => {
                return LoginOutcome::RateLimited {
                    retry_after: response
                        .retry_after
                        .unwrap_or(self.inner.rate_limit.lockout),
                }
            }
            status => return unverifiable(UnverifiableCause::Status(status)),
        }
        let Ok(answer) = serde_json::from_slice::<LoginAnswer>(&response.body) else {
            return unverifiable(UnverifiableCause::Body);
        };
        let assertion = match answer {
            LoginAnswer::InvalidCredentials => {
                // 自前のログインの `login_failed` と同じ行（試した名前は切り詰める。Issue #278）。
                crate::routes::record_login_failed_as(
                    &shared.audit,
                    role.login_origin,
                    username,
                    None,
                )
                .await;
                return LoginOutcome::InvalidCredentials;
            }
            // Issue #1351（D6）: 参加のアプリにはパスワードを変える口が無い。セッションを作らずに
            // 断り、発行元で変えるよう案内する。監査は、試した名前と理由だけ（主体は無い: 証明が
            // 無いので、誰であるかを確かめられていない）。
            LoginAnswer::PasswordChangeRequired => {
                crate::routes::record_login_failed_as(
                    &shared.audit,
                    role.login_origin,
                    username,
                    Some(serde_json::json!({ "reason": PASSWORD_CHANGE_REQUIRED_KIND })),
                )
                .await;
                return LoginOutcome::PasswordChangeRequired;
            }
            LoginAnswer::Issued { assertion } => assertion,
        };
        let claims = match shared
            .verify(&assertion, None, &request, received_at, clock)
            .await
        {
            Ok(claims) => claims,
            Err(err) => return unverifiable(UnverifiableCause::Verify(err)),
        };
        if claims.remember != remember {
            return unverifiable(UnverifiableCause::Mismatch("remember"));
        }
        // 自前のログインの `login` と同じ行を、資格情報が正しいと確かめた所で書く。主体は証明の写し
        // （決定 §8: `actor_uid` = `sub`、`actor_id` は無い）。この後に作るセッションの主体と同じ列になる。
        let actor = AuditActor::shared_account(&claims.name, &claims.sub, &claims.role);
        crate::routes::record_write_as(
            &shared.audit,
            Some(&actor),
            role.login_origin,
            "login",
            "auth",
            None,
            None,
        )
        .await;
        let token = self.issue_external_token(
            shared,
            assertion,
            claims,
            remember,
            entered,
            received_at,
            ip,
        );
        match token {
            Ok(token) => LoginOutcome::Success(token),
            Err(IssueRefusal::NoLogin) => LoginOutcome::LoginDisabled,
            Err(IssueRefusal::Switched) => LoginOutcome::Unavailable,
        }
    }

    /// 確かめた証明の束ねを持つトークンを入れる（`issue_token_with` と同じ規則: 認証モードがログイン必須で、
    /// 世代が入口と同じときだけ）。`login_ip` はログインの接続元（Issue #1363。一覧に出すだけ）。
    #[allow(clippy::too_many_arguments)]
    fn issue_external_token(
        &self,
        shared: &Shared,
        assertion: String,
        claims: Claims,
        remembered: bool,
        observed: u64,
        verified_at: Duration,
        login_ip: Option<IpAddr>,
    ) -> Result<String, IssueRefusal> {
        let token = Uuid::new_v4().to_string();
        let now = self.inner.clock.now();
        let mut tokens = self.inner.tokens.write().expect("auth token lock poisoned");
        if tokens.mode == AuthMode::NoLogin {
            return Err(IssueRefusal::NoLogin);
        }
        let mode_generation = tokens.mode_generation;
        if observed != mode_generation {
            return Err(IssueRefusal::Switched);
        }
        self.inner.sweep_expired(&mut tokens, now);
        let policy = if remembered {
            self.inner.remembered_policy
        } else {
            self.inner.token_policy
        };
        let refresh = RefreshState::new(
            mono(verified_at),
            mono(now.saturating_add(policy.absolute_ttl)),
            remembered,
        );
        tokens.records.insert(
            token.clone(),
            TokenRecord {
                identity: identity_of(&claims),
                issued_at: now,
                last_used: now,
                remembered,
                grant: None,
                bound_peer: None,
                policy: None,
                stamp: None,
                audit_as_builtin_admin: false,
                mode_generation,
                external: Some(ExternalBinding {
                    permissions: shared.permissions_of(&claims),
                    assertion,
                    claims,
                    refresh,
                    reviewing: None,
                }),
                list_id: Uuid::new_v4().to_string(),
                login_ip: login_ip.map(|ip| ip.to_canonical()),
            },
        );
        Ok(token)
    }
}
