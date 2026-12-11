//! 参加のアプリの `AuthState`（ADR-0042 決定 §3・§6・§7、Issue #1195 の段 B3）。feature `identity`。
//!
//! 利用者とパスワードを持つのは発行元のアプリで、参加のアプリは、発行元が署名した**証明**を確かめて
//! セッションを作る。公開の名前は `banto_server::identity` から出す（[`JoinerRole`] など）。
//! テンプレートのアプリには配線しない（ADR-0042「オーナーの決定」3）。
//!
//! ## 組み立て
//!
//! ```text
//! JoinerConfig（固定した鍵の一覧・自分の aud・ロールの一覧・権限の登録簿・見直しの規則）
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
//! | 200 `revoked`                                        | （来ない。来たら ④）             | ② セッションを切る                 |
//! | 200 `invalid_credentials`                            | 違う資格情報（失敗を数える）     | （来ない。来たら ④）               |
//! | 429                                                  | 上限（`Retry-After` を写す）     | ④                                  |
//! | 届かない（[`IssuerReply::Unreachable`]・時間切れ）   | ③ 503（`Unavailable`）           | ③ 最後の証明のまま通す（上限まで） |
//! | 401・そのほかの状態・読めない本文・確かめられない証明 | ④ 503（`Unavailable`）＋知らせる | ④ その要求を断る＋知らせる         |
//!
//! ④ は ③ と混ぜない（偽の応答や取り違えを通す穴になる）。④ のとき、権限は更新せず、見直しの時刻も
//! 進めない。**自分の利用者の表へ戻ることは、どの場合もしない**。
//!
//! ## 守っていること
//!
//! - `nonce` は要求ごとの控え（`PendingRequest`）に結び付け、その控えを応答の確かめまで持ち続ける。
//!   並行するログイン・見直しの応答を取り違えても、別の要求には結び付かない。
//! - 見直しの結果を当てはめる時刻は、**応答を受けた時刻**（単調時計）。上限の直前に出した見直しの
//!   応答が、期限の後に届いても、切れたセッションは生き返らない。
//! - 同じセッションの見直しは同時に 1 本だけ。待っている間の、同じセッションのほかの要求は、今の束ねで
//!   判断する（待たせない）。待ち時間には上限がある（[`JoinerConfig::request_timeout`]）。
//! - 見直しは待つので、結果は**待った後のトークンの状態**に当てはめる（待つ間にログアウト・期限切れ・
//!   認証モードの切り替えがあったトークンは通さない）。
//! - 証明・`nonce`・パスワードは、ログ・知らせ・`Debug` に出さない。

use std::net::{IpAddr, Ipv4Addr};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use banto_admin_services::permissions::{PermissionCatalog, PermissionKey};
use banto_core::BantoError;
use banto_identity::{
    Audience, Claims, Joiner, KeyList, MonotonicTime, Nonce, NonceTable, NonceTableFull,
    PendingRequest, RefreshAction, RefreshDecision, RefreshOutcome, RefreshPolicy, RefreshState,
    VerifyError, DEFAULT_TTL_SECS,
};
use futures_util::future::BoxFuture;
use serde::Deserialize;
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
    /// 見直しの時期（60 秒）・届かなかった後の間（10 秒）・「保持」の上限（24 時間）。
    pub refresh: RefreshPolicy,
    /// 発行元への 1 往復を待つ上限。過ぎたら「届かない」（③）。既定 10 秒。
    pub request_timeout: Duration,
    /// 応答を待っている `nonce` の数の上限。既定 4096。いっぱいの間、新しいログインは 503、
    /// 見直しの要る要求は失敗する（状態は変えない）。
    pub nonce_capacity: usize,
    /// ④ の知らせの受け口。`None` なら標準エラー（[`JoinerAlertSink`]）。
    pub alert: Option<JoinerAlertSink>,
}

impl JoinerConfig {
    /// 規則は既定（ADR-0042「オーナーの決定」8）で組み立てる。
    pub fn new<R: Into<String>>(
        key_list: KeyList,
        aud: Audience,
        roles: impl IntoIterator<Item = R>,
        permissions: PermissionCatalog,
    ) -> Self {
        Self {
            key_list,
            aud,
            roles: roles.into_iter().map(Into::into).collect(),
            permissions,
            refresh: RefreshPolicy::default(),
            request_timeout: Duration::from_secs(10),
            nonce_capacity: 4096,
            alert: None,
        }
    }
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
    refresh: RefreshPolicy,
    request_timeout: Duration,
    transport: IssuerTransport,
    /// 今、信じている鍵の一覧（固定したもの、または鎖で追いついたもの）。
    keys: RwLock<KeyList>,
    nonces: Mutex<NonceTable>,
    /// 署名が通らなかったときの、自動の追いつきを最後に試みた時刻（続けて試みない）。
    catch_up_tried: Mutex<Option<Instant>>,
    alert: JoinerAlertSink,
}

/// 参加の役の 1 まとまり（発行元の側の `IssuerRole` の対）。
///
/// 参加のアプリは、起動のときにこれを 1 つ作り、[`JoinerRole::auth_state`] の `AuthState` を今までと同じ
/// `auth_routes`・`require_auth` に渡す。`users_router`・`extra_auth_router`（パスワードの変更など）は
/// 載せない（利用者を持つのは発行元）。写しは同じ中身（鍵の一覧・`nonce` の表）を共有する。
#[derive(Clone)]
pub struct JoinerRole {
    shared: Arc<Shared>,
}

impl JoinerRole {
    /// `transport` は、発行元への 1 往復（約束はモジュールの「通信の口」）。
    pub fn open(
        config: JoinerConfig,
        transport: impl Fn(IssuerRequest) -> BoxFuture<'static, IssuerReply> + Send + Sync + 'static,
    ) -> Self {
        Self {
            shared: Arc::new(Shared {
                iss: config.key_list.iss.clone(),
                aud: config.aud,
                roles: config.roles,
                permissions: config.permissions,
                refresh: config.refresh,
                request_timeout: config.request_timeout,
                transport: Arc::new(transport),
                keys: RwLock::new(config.key_list),
                nonces: Mutex::new(NonceTable::new(config.nonce_capacity)),
                catch_up_tried: Mutex::new(None),
                alert: config.alert.unwrap_or_else(stderr_alert_sink),
            }),
        }
    }

    /// 参加のアプリの `AuthState`（既定の `TokenPolicy`・`RateLimitPolicy`）。
    ///
    /// ログイン（`POST /api/auth/login`）は発行元との引き換えになり、セッションは見直しの規則で
    /// 発行元と照合する。grant（ADR-0017）・認証モードの世代（ADR-0034 §6）・無操作の期限・ログアウトは
    /// 今のまま効く。ログインの失敗の上限（`RateLimitPolicy`）は、発行元へ中継する**前**に掛かる
    /// （決定 §6。発行元は別に `aud`＋利用者の IP で数える）。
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

// ---- 発行元とのやり取り -----------------------------------------------------

#[derive(Deserialize)]
#[serde(tag = "result", rename_all = "snake_case")]
enum LoginAnswer {
    Issued { assertion: String },
    InvalidCredentials,
}

#[derive(Deserialize)]
#[serde(tag = "result", rename_all = "snake_case")]
enum ReviewAnswer {
    Renewed {
        assertion: String,
    },
    /// `reason` は読まない（発行元の監査にある）。
    Revoked {},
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
    /// 122 ビット。セッションのトークンと同じ源）。
    fn remember_nonce(&self, now: Duration) -> Result<PendingRequest, NonceTableFull> {
        let nonce = Nonce::from_bytes(*Uuid::new_v4().as_bytes());
        self.nonces
            .lock()
            .expect("joiner nonce lock poisoned")
            .remember(nonce, mono(now), NONCE_LIFETIME)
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
        // 控えは、応答の確かめまでここで持ち続ける。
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
            ReviewAnswer::Revoked {} => (Reviewed::Revoked, received_at),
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
    /// 見直しを 1 本、出している間 `true`。
    reviewing: bool,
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
    Pass(AuthenticatedSession, SessionPermissions),
    /// 見直しに出す（前の証明とその中身）。
    Review(String, Claims),
}

fn first_look(record: &mut TokenRecord, policy: &RefreshPolicy, now: Duration) -> Look {
    if record.grant.is_some() {
        // grant のセッション（ADR-0017）は発行元を通らない。権限は持たない。
        return Look::Pass(session_of(record), SessionPermissions::none());
    }
    let session = session_of(record);
    // 束ねを持たないアカウントのトークンは断る（世代を持たないトークンと同じ向き）。
    let Some(binding) = record.external.as_mut() else {
        return Look::Gone;
    };
    match policy.decide(&binding.refresh, mono(now)) {
        RefreshDecision::End => Look::Gone,
        RefreshDecision::Pass => Look::Pass(session, binding.permissions.clone()),
        // 同じセッションの見直しは 1 本だけ。待っている間のほかの要求は、今の束ねで判断する。
        RefreshDecision::Refresh if binding.reviewing => {
            Look::Pass(session, binding.permissions.clone())
        }
        RefreshDecision::Refresh => {
            binding.reviewing = true;
            Look::Review(binding.assertion.clone(), binding.claims.clone())
        }
    }
}

/// 見直しの結果を当てはめた後の扱い。
enum Settle {
    Gone,
    Pass(AuthenticatedSession, SessionPermissions),
    Reject(UnverifiableCause),
    Busy,
}

fn settle_review(
    record: &mut TokenRecord,
    shared: &Shared,
    reviewed: Reviewed,
    received_at: Duration,
) -> Settle {
    let Some(binding) = record.external.as_mut() else {
        return Settle::Gone;
    };
    binding.reviewing = false;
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
            Settle::Pass(session_of(record), record_permissions(record))
        }
        RefreshAction::PassWithLast => Settle::Pass(session_of(record), record_permissions(record)),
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
struct ReviewingGuard {
    inner: Arc<Inner>,
    token: String,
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
            binding.reviewing = false;
        }
    }
}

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
    /// - `Err`: 発行元の応答を確かめられない（④）。その要求は断り、トークンと権限はそのまま。
    pub(super) async fn authenticate_external(
        &self,
        role: &JoinerRole,
        token: &str,
        idle: IdleWindow,
    ) -> Result<Option<(AuthenticatedSession, SessionPermissions)>, BantoError> {
        let shared = &role.shared;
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
        let (assertion, previous) = match look {
            Look::Gone => return Ok(None),
            Look::Pass(session, permissions) => return Ok(Some((session, permissions))),
            Look::Review(assertion, previous) => (assertion, previous),
        };
        let mut reviewing = ReviewingGuard {
            inner: self.inner.clone(),
            token: token.to_owned(),
            settled: false,
        };

        let (reviewed, received_at) = shared
            .review(&assertion, &previous, &self.inner.clock)
            .await;

        // 見直しは待った。結果は、**今の**トークンの状態に当てはめる（1 つのロックの中。この後は待たない）。
        let settle = {
            let now = self.inner.clock.now();
            let mut tokens = self.inner.tokens.write().expect("auth token lock poisoned");
            reviewing.settled = true;
            if !self.external_token_is_live(&mut tokens, token, now) {
                return Ok(None);
            }
            let record = tokens
                .records
                .get_mut(token)
                .expect("token was just confirmed present");
            let settle = settle_review(record, shared, reviewed, received_at);
            if matches!(settle, Settle::Gone) {
                tokens.records.remove(token);
            }
            settle
        };
        match settle {
            Settle::Gone => Ok(None),
            Settle::Pass(session, permissions) => Ok(Some((session, permissions))),
            Settle::Reject(cause) => {
                shared.alert(JoinerExchange::Review, cause);
                Err(BantoError::Other(
                    "発行元の応答を確かめられないため、この要求を断りました".to_string(),
                ))
            }
            Settle::Busy => Err(BantoError::Other(
                "発行元への確かめが混み合っています。少し待って、もう一度お試しください"
                    .to_string(),
            )),
        }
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
        // 控えは、応答の確かめまでここで持ち続ける（並行するログインの応答を取り違えない）。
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
            // ③ 届かない: 503。自分の利用者の表へは戻らない。
            IssuerReply::Unreachable => return LoginOutcome::Unavailable,
            IssuerReply::Response(response) => response,
        };
        // ④ 確かめられない: 503 と、運用への知らせ。
        let unverifiable = |cause| {
            shared.alert(JoinerExchange::Login, cause);
            LoginOutcome::Unavailable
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
            LoginAnswer::InvalidCredentials => return LoginOutcome::InvalidCredentials,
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
        match self.issue_external_token(shared, assertion, claims, remember, entered, received_at) {
            Ok(token) => LoginOutcome::Success(token),
            Err(IssueRefusal::NoLogin) => LoginOutcome::LoginDisabled,
            Err(IssueRefusal::Switched) => LoginOutcome::Unavailable,
        }
    }

    /// 確かめた証明の束ねを持つトークンを入れる（`issue_token_with` と同じ規則: 認証モードがログイン必須で、
    /// 世代が入口と同じときだけ）。
    fn issue_external_token(
        &self,
        shared: &Shared,
        assertion: String,
        claims: Claims,
        remembered: bool,
        observed: u64,
        verified_at: Duration,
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
                policy: None,
                stamp: None,
                audit_as_builtin_admin: false,
                mode_generation,
                external: Some(ExternalBinding {
                    permissions: shared.permissions_of(&claims),
                    assertion,
                    claims,
                    refresh,
                    reviewing: false,
                }),
            },
        );
        Ok(token)
    }
}
