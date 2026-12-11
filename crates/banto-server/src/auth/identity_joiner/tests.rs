//! 参加のアプリの `AuthState` の試験（ADR-0042 段 B3）。
//!
//! 発行元は本物（段 B2a/B2b の `IssuerRole` と REST の口。SQLite `:memory:`）を同じプロセスで立て、
//! 通信の口には、その `Router` を直接呼ぶ偽物（[`Wire`]）を差し込む（決定 §3: 通信なし）。偽物は、
//! 届かない・想定外の状態・壊れた本文・遅れ・取り違えを作れる。参加の側の時計は止めて手で進める。

use std::net::{IpAddr, Ipv4Addr};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use banto_admin_services::users::Role;
use http_body_util::BodyExt;
use serde_json::json;
use tokio::sync::{Barrier, Notify};
use tower::ServiceExt;

use super::*;
use crate::identity::tests::{call, Bench, PASSWORD, SCADA};

const IP: IpAddr = IpAddr::V4(Ipv4Addr::new(192, 0, 2, 10));
const READ: &str = "scada.read";

/// 偽の通信の口の振る舞い（資格つきの要求＝ログイン・見直しに掛かる。鍵の口は `Unreachable` 以外は通す）。
#[derive(Clone)]
enum Mode {
    /// 発行元の `Router` をそのまま呼ぶ。
    Through,
    /// 届かない。
    Unreachable,
    /// 答えない（時間切れになる）。
    Hang,
    /// 発行元を呼ばずに、この状態と本文を返す。
    Fixed(u16, &'static str, Option<Duration>),
    /// 知らせが来るまで待ってから、発行元を呼ぶ。
    Hold(Arc<Notify>),
    /// 参加の側の時計をこれだけ進めてから、発行元を呼ぶ（応答が遅れて届く）。
    Late(Duration),
    /// 並行する 2 つの要求の応答を入れ替えて返す。
    Cross(Arc<CrossState>),
}

struct CrossState {
    barrier: Barrier,
    next: AtomicUsize,
    slots: Mutex<[Option<IssuerResponse>; 2]>,
}

struct Wire {
    router: axum::Router,
    secret: Mutex<String>,
    mode: Mutex<Mode>,
    /// 呼ばれた要求のパス（古い順）。
    calls: Mutex<Vec<String>>,
    auth: OnceLock<AuthState>,
}

impl Wire {
    fn set(&self, mode: Mode) {
        *self.mode.lock().unwrap() = mode;
    }

    fn count(&self, path: &str) -> usize {
        let calls = self.calls.lock().unwrap();
        calls.iter().filter(|call| call.starts_with(path)).count()
    }

    async fn forward(&self, request: &IssuerRequest) -> IssuerResponse {
        let method = match request.method {
            IssuerMethod::Get => Method::GET,
            IssuerMethod::Post => Method::POST,
        };
        let mut builder = Request::builder().method(method).uri(&request.path);
        if request.credential {
            let secret = self.secret.lock().unwrap().clone();
            builder = builder.header(header::AUTHORIZATION, format!("Bearer {secret}"));
        }
        let http = builder
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(request.body.clone()))
            .unwrap();
        let response = self.router.clone().oneshot(http).await.unwrap();
        let status = response.status().as_u16();
        let retry_after = response
            .headers()
            .get(header::RETRY_AFTER)
            .and_then(|value| value.to_str().ok()?.parse().ok())
            .map(Duration::from_secs);
        let body = response.into_body().collect().await.unwrap().to_bytes();
        IssuerResponse {
            status,
            body: body.to_vec(),
            retry_after,
        }
    }

    async fn send(&self, request: IssuerRequest) -> IssuerReply {
        self.calls.lock().unwrap().push(request.path.clone());
        let mode = self.mode.lock().unwrap().clone();
        if !request.credential {
            return match mode {
                Mode::Unreachable => IssuerReply::Unreachable,
                _ => IssuerReply::Response(self.forward(&request).await),
            };
        }
        match mode {
            Mode::Through => IssuerReply::Response(self.forward(&request).await),
            Mode::Unreachable => IssuerReply::Unreachable,
            Mode::Hang => std::future::pending().await,
            Mode::Fixed(status, body, retry_after) => IssuerReply::Response(IssuerResponse {
                status,
                body: body.as_bytes().to_vec(),
                retry_after,
            }),
            Mode::Hold(release) => {
                release.notified().await;
                IssuerReply::Response(self.forward(&request).await)
            }
            Mode::Late(by) => {
                self.auth.get().expect("auth state").advance(by);
                IssuerReply::Response(self.forward(&request).await)
            }
            Mode::Cross(cross) => {
                let mine = self.forward(&request).await;
                let index = cross.next.fetch_add(1, Ordering::SeqCst);
                cross.slots.lock().unwrap()[index] = Some(mine);
                cross.barrier.wait().await;
                let other = cross.slots.lock().unwrap()[1 - index].take();
                IssuerReply::Response(other.expect("the other answer"))
            }
        }
    }
}

/// 発行元（本物）と、それに参加したアプリ `scada` の `AuthState`。
struct Rig {
    hub: Bench,
    wire: Arc<Wire>,
    role: JoinerRole,
    auth: AuthState,
    alerts: Arc<Mutex<Vec<JoinerAlert>>>,
    /// 発行元の壁の時計に足す秒（`sx` を過ぎさせるのに使う）。
    issuer_wall_offset: Arc<AtomicU64>,
}

fn long_idle(absolute: Duration) -> TokenPolicy {
    TokenPolicy {
        absolute_ttl: absolute,
        idle_ttl: absolute,
    }
}

impl Rig {
    async fn start() -> Self {
        Self::start_with(Bench::start().await, RateLimitPolicy::default(), None).await
    }

    async fn start_with(
        hub: Bench,
        rate_limit: RateLimitPolicy,
        timeout: Option<Duration>,
    ) -> Self {
        let secret = hub.register(SCADA).await;
        let delivered = hub.deliver(Some(&secret), &[READ]).await;
        assert_eq!(delivered.status, StatusCode::OK, "{}", delivered.text);
        // 参加のアプリが呼ぶ口を、壁の時計を進められる写しのサービスで立てる（鍵・DB・上限は同じもの）。
        let issuer_wall_offset = Arc::new(AtomicU64::new(0));
        let (offset, started) = (issuer_wall_offset.clone(), Instant::now());
        let issuer = hub.role.issuer().clone().with_clocks(
            move || {
                let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
                now.as_secs() + offset.load(Ordering::SeqCst)
            },
            move || started.elapsed(),
        );
        let wire = Arc::new(Wire {
            router: crate::identity::issuer_app_router(issuer, hub.audit.clone()),
            secret: Mutex::new(secret),
            mode: Mutex::new(Mode::Through),
            calls: Mutex::new(Vec::new()),
            auth: OnceLock::new(),
        });
        // 参加のときの固定: 発行元の鍵の一覧を、見比べた今の鍵で確かめる。
        let snapshot = hub.role.issuer().key_snapshot().unwrap();
        let key_list = KeyList::verify(
            &snapshot.key_list,
            &snapshot.iss,
            &hub.role.issuer().current_key(),
        )
        .unwrap();
        let alerts = Arc::new(Mutex::new(Vec::new()));
        let mut config = JoinerConfig::new(
            key_list,
            Audience::parse(SCADA).unwrap(),
            ["admin", "editor", "viewer"],
            PermissionCatalog::empty()
                .register(READ, "perm.label", "perm.desc")
                .unwrap(),
        );
        let sink = alerts.clone();
        config.alert = Some(Arc::new(move |alert: &JoinerAlert| {
            sink.lock().unwrap().push(alert.clone());
        }));
        if let Some(timeout) = timeout {
            config.request_timeout = timeout;
        }
        let transport = wire.clone();
        let role = JoinerRole::open(config, move |request| {
            let wire = transport.clone();
            Box::pin(async move { wire.send(request).await })
        });
        // 無操作の期限で切れないよう、期限は絶対の値だけにする（通常 8 時間・保持 30 日）。
        let auth = AuthState::with_frozen_clock(
            |_, _| Box::pin(async { None }),
            SessionValidation::External(role.clone()),
            long_idle(Duration::from_secs(8 * 60 * 60)),
            long_idle(Duration::from_secs(30 * 24 * 60 * 60)),
            rate_limit,
        );
        wire.auth.set(auth.clone()).ok().expect("set once");
        Self {
            hub,
            wire,
            role,
            auth,
            alerts,
            issuer_wall_offset,
        }
    }

    async fn login_with(&self, password: &str, remember: bool) -> LoginOutcome {
        self.auth
            .login_rate_limited(Some(IP), "alice", password, remember)
            .await
    }

    async fn login(&self, remember: bool) -> String {
        match self.login_with(PASSWORD, remember).await {
            LoginOutcome::Success(token) => token,
            other => panic!("login failed: {other:?}"),
        }
    }

    async fn check(
        &self,
        token: &str,
    ) -> Result<Option<(AuthenticatedSession, SessionPermissions)>, BantoError> {
        self.auth.authenticate_with_permissions(token).await
    }

    /// 通るはずの要求。セッションと、`scada.read` を持つか。
    async fn pass(&self, token: &str) -> (AuthenticatedSession, bool) {
        let (session, permissions) = self
            .check(token)
            .await
            .expect("no error")
            .expect("a valid session");
        let key = PermissionKey::parse(READ).unwrap();
        (session, permissions.has(&key))
    }

    fn advance(&self, secs: u64) {
        self.auth.advance(Duration::from_secs(secs));
    }

    fn reviews(&self) -> usize {
        self.wire.count(REVIEW_PATH)
    }

    fn alerts(&self) -> Vec<JoinerAlert> {
        self.alerts.lock().unwrap().clone()
    }

    async fn alice_id(&self) -> i64 {
        let users = self.hub.role.users();
        users.get_by_username("alice").await.unwrap().unwrap().id
    }

    /// 発行元で、`alice` に `scada.read` を付ける（`auth_epoch` は進まない）。
    async fn grant_read(&self) {
        let issuer = self.hub.role.issuer();
        let catalog = issuer
            .permission_catalog_with_apps(&PermissionCatalog::empty())
            .await
            .unwrap();
        let users = self
            .hub
            .role
            .users()
            .clone()
            .with_permission_catalog(catalog);
        users
            .set_permissions(
                self.alice_id().await,
                &[PermissionKey::parse(READ).unwrap()],
                None,
                "boss",
            )
            .await
            .unwrap();
    }
}

fn review_alert(cause: UnverifiableCause) -> JoinerAlert {
    JoinerAlert {
        exchange: JoinerExchange::Review,
        cause,
    }
}

fn login_alert(cause: UnverifiableCause) -> JoinerAlert {
    JoinerAlert {
        exchange: JoinerExchange::Login,
        cause,
    }
}

// ---- ログインの引き換え -----------------------------------------------------

/// 資格情報を発行元で引き換えて、証明の束ねを持つセッションを作る。違うパスワードは発行元の答え。
#[tokio::test]
async fn login_exchanges_credentials_for_a_session_bound_to_an_assertion() {
    let rig = Rig::start().await;
    let token = rig.login(false).await;
    let (session, can_read) = rig.pass(&token).await;
    assert_eq!(session.identity.id, "alice");
    assert_eq!(session.identity.role, "viewer");
    assert!(session.grant.is_none() && session.stamp.is_none());
    // `account_id` は証明の `sub`（発行元の `account_uid`）。
    let users = rig.hub.role.users();
    let alice = users.get_by_username("alice").await.unwrap().unwrap();
    assert_eq!(session.identity.account_id, alice.account_uid);
    assert!(session.identity.account_id.is_some());
    assert!(!can_read);
    // 監査の主体: 利用者の行の id は持たない（参加のアプリに利用者の表は無い）。
    let actor = rig.auth.audit_actor(&session);
    assert_eq!(actor.id, None);

    assert!(matches!(
        rig.login_with("wrong password", false).await,
        LoginOutcome::InvalidCredentials
    ));
    // 上限なしの `login` も同じ引き換えを通る。
    assert!(rig.auth.login("alice", PASSWORD).await.is_some());
    assert!(rig.auth.login("alice", "wrong password").await.is_none());
    assert!(rig.alerts().is_empty());
}

/// 束ねを持たないアカウントのトークン（`issue_token`）は、参加の状態では通らない。
#[tokio::test]
async fn account_token_without_an_assertion_is_rejected() {
    let rig = Rig::start().await;
    let token = rig.auth.issue_token(Identity {
        id: "alice".to_string(),
        name: "alice".to_string(),
        role: "admin".to_string(),
        account_id: None,
    });
    assert!(rig.check(&token).await.unwrap().is_none());
    assert_eq!(rig.auth.session_count(), 0);
    assert_eq!(rig.wire.calls.lock().unwrap().len(), 0);
}

/// 発行元に届かない間の新しいログインは 503（`Unavailable`）。知らせは出さない（④ ではない）。
#[tokio::test]
async fn login_is_503_while_the_issuer_is_unreachable() {
    let rig = Rig::start().await;
    rig.wire.set(Mode::Unreachable);
    assert!(matches!(
        rig.login_with(PASSWORD, false).await,
        LoginOutcome::Unavailable
    ));
    // REST の口でも 503。
    let reply = call(
        &crate::auth_routes(rig.auth.clone()),
        Method::POST,
        "/api/auth/login",
        None,
        Some(&json!({ "username": "alice", "password": PASSWORD }).to_string()),
    )
    .await;
    assert_eq!(
        reply.status,
        StatusCode::SERVICE_UNAVAILABLE,
        "{}",
        reply.text
    );
    assert!(rig.alerts().is_empty());
    assert_eq!(rig.auth.session_count(), 0);
}

/// 答えが待ち時間の上限までに来なければ「届かない」。
#[tokio::test]
async fn an_answer_that_does_not_come_in_time_counts_as_unreachable() {
    let rig = Rig::start_with(
        Bench::start().await,
        RateLimitPolicy::default(),
        Some(Duration::from_millis(50)),
    )
    .await;
    rig.wire.set(Mode::Hang);
    assert!(matches!(
        rig.login_with(PASSWORD, false).await,
        LoginOutcome::Unavailable
    ));
    assert!(rig.alerts().is_empty());
}

/// 401（アプリごとの資格が通らない）・想定外の状態・読めない本文は ④: 503 にして運用に知らせる。
/// 「届かない」とは混ぜない。失敗の回数にも数えない。
#[tokio::test]
async fn login_answers_that_cannot_be_verified_are_refused_and_alerted() {
    let rig = Rig::start().await;
    // 本物の発行元が返す 401（資格が違う）。
    let good = std::mem::replace(
        &mut *rig.wire.secret.lock().unwrap(),
        format!("bis1_{}", "0".repeat(64)),
    );
    assert!(matches!(
        rig.login_with(PASSWORD, false).await,
        LoginOutcome::Unavailable
    ));
    *rig.wire.secret.lock().unwrap() = good;
    // 途中の中継が作った 502、読めない本文、知らない `result`、見直しの答え。
    for (status, body) in [
        (502, "bad gateway"),
        (200, "not json"),
        (200, r#"{"result":"something_else"}"#),
        (200, r#"{"result":"revoked","reason":"account"}"#),
    ] {
        rig.wire.set(Mode::Fixed(status, body, None));
        assert!(matches!(
            rig.login_with(PASSWORD, false).await,
            LoginOutcome::Unavailable
        ));
    }
    // 形だけ合っていて、署名の無い「証明」。
    rig.wire.set(Mode::Fixed(
        200,
        r#"{"result":"issued","assertion":"bia1.e30.AAAA"}"#,
        None,
    ));
    assert!(matches!(
        rig.login_with(PASSWORD, false).await,
        LoginOutcome::Unavailable
    ));
    let alerts = rig.alerts();
    assert_eq!(alerts.len(), 6);
    assert_eq!(alerts[0], login_alert(UnverifiableCause::Status(401)));
    assert_eq!(alerts[1], login_alert(UnverifiableCause::Status(502)));
    assert_eq!(alerts[2], login_alert(UnverifiableCause::Body));
    assert_eq!(alerts[3], login_alert(UnverifiableCause::Body));
    assert_eq!(alerts[4], login_alert(UnverifiableCause::Body));
    assert!(matches!(alerts[5].cause, UnverifiableCause::Verify(_)));
    assert_eq!(rig.auth.session_count(), 0);
    // 6 回の「確かめられない」は失敗に数えていない: 正しいログインはすぐ通る。
    rig.wire.set(Mode::Through);
    rig.login(false).await;
}

/// 発行元の 429（発行元の側の失敗の上限）は、`Retry-After` を写して 429 にする。
#[tokio::test]
async fn the_issuers_lockout_is_relayed_as_rate_limited() {
    let rig = Rig::start().await;
    rig.wire
        .set(Mode::Fixed(429, "{}", Some(Duration::from_secs(7))));
    match rig.login_with(PASSWORD, false).await {
        LoginOutcome::RateLimited { retry_after } => {
            assert_eq!(retry_after, Duration::from_secs(7));
        }
        other => panic!("unexpected: {other:?}"),
    }
    assert!(rig.alerts().is_empty());
}

/// 参加の側の失敗の上限は、発行元へ中継する前に掛かる（決定 §6）: 上限の間は発行元を呼ばない。
#[tokio::test]
async fn the_joiners_own_throttle_runs_before_the_relay() {
    let rate_limit = RateLimitPolicy {
        max_failures: 2,
        ..RateLimitPolicy::default()
    };
    let rig = Rig::start_with(Bench::start().await, rate_limit, None).await;
    for _ in 0..2 {
        assert!(matches!(
            rig.login_with("wrong password", false).await,
            LoginOutcome::InvalidCredentials
        ));
    }
    let relayed = rig.wire.count(LOGIN_PATH);
    assert_eq!(relayed, 2);
    assert!(matches!(
        rig.login_with(PASSWORD, false).await,
        LoginOutcome::RateLimited { .. }
    ));
    assert_eq!(rig.wire.count(LOGIN_PATH), relayed);
}

/// 並行する 2 つのログインの応答を取り違えても、別のログインには結び付かない（`nonce` は要求の控えに
/// 結び付いている）。どちらも ④ で、セッションはできない。
#[tokio::test]
async fn concurrent_logins_do_not_accept_each_others_answer() {
    let rig = Rig::start().await;
    rig.wire.set(Mode::Cross(Arc::new(CrossState {
        barrier: Barrier::new(2),
        next: AtomicUsize::new(0),
        slots: Mutex::new([None, None]),
    })));
    let (first, second) = tokio::join!(
        rig.login_with(PASSWORD, false),
        rig.login_with(PASSWORD, false)
    );
    assert!(matches!(first, LoginOutcome::Unavailable), "{first:?}");
    assert!(matches!(second, LoginOutcome::Unavailable), "{second:?}");
    let nonce = login_alert(UnverifiableCause::Verify(VerifyError::Nonce));
    assert_eq!(rig.alerts(), vec![nonce.clone(), nonce]);
    assert_eq!(rig.auth.session_count(), 0);
}

// ---- 要求ごとの照合（見直し）-------------------------------------------------

/// ① 見直しの時期（60 秒）を過ぎた要求で発行元に見直しを出し、権限と表示名を入れ替える。
/// 60 秒の内は発行元を呼ばない。
#[tokio::test]
async fn a_due_review_replaces_the_permissions() {
    let rig = Rig::start().await;
    let token = rig.login(false).await;
    rig.grant_read().await;
    let users = rig.hub.role.users();
    users
        .update_user(rig.alice_id().await, "Alice A.", Role::Viewer)
        .await
        .unwrap();

    rig.advance(59);
    let (session, can_read) = rig.pass(&token).await;
    assert_eq!((session.identity.name.as_str(), can_read), ("alice", false));
    assert_eq!(rig.reviews(), 0);

    rig.advance(2);
    let (session, can_read) = rig.pass(&token).await;
    assert_eq!(
        (session.identity.name.as_str(), can_read),
        ("Alice A.", true)
    );
    assert_eq!(rig.reviews(), 1);
    // 見直しの時刻が進んだ: 次の 60 秒は呼ばない。SSE の確かめ直し（`revalidate`）も同じ道。
    rig.advance(30);
    rig.pass(&token).await;
    assert!(rig.auth.revalidate(&token).await.unwrap().is_some());
    assert_eq!(rig.reviews(), 1);
    assert!(rig.alerts().is_empty());
}

/// 場面 ③ 明示的な失効: ロールの変更（`gen` が進む）・`igen` が進む・漏れたときの鍵の作り直し。
/// 次の見直しで失効が返り、セッションを切る。
#[tokio::test]
async fn an_explicit_revocation_ends_the_session_at_the_next_review() {
    let rig = Rig::start().await;
    let issuer = rig.hub.role.issuer();

    let by_role = rig.login(false).await;
    let users = rig.hub.role.users();
    users
        .update_user(rig.alice_id().await, "alice", Role::Editor)
        .await
        .unwrap();
    rig.advance(61);
    assert!(rig.check(&by_role).await.unwrap().is_none());
    assert_eq!(rig.auth.session_count(), 0);

    // 漏れたときの作り直しは鎖を切る: 前の鍵の証明は見直せない。
    let by_key = rig.login(false).await;
    issuer.replace_key().unwrap();
    rig.advance(61);
    assert!(rig.check(&by_key).await.unwrap().is_none());
    assert_eq!(rig.auth.session_count(), 0);
    assert!(rig.alerts().is_empty());
}

/// 場面 ③ の続き: `igen` が進むと、アプリごとの資格も通らなくなる（401）。資格を作り直すまでは ④
/// （セッションは切らずに要求を断り、運用に知らせる）。資格を作り直した後の見直しは失効。
#[tokio::test]
async fn an_advanced_issuer_generation_is_unverifiable_until_the_credential_is_reissued() {
    let rig = Rig::start().await;
    let token = rig.login(false).await;
    rig.hub.role.issuer().advance_igen().unwrap();
    rig.advance(61);
    assert!(rig.check(&token).await.is_err());
    assert_eq!(
        rig.alerts(),
        vec![review_alert(UnverifiableCause::Status(401))]
    );
    assert_eq!(rig.auth.session_count(), 1);

    let reissued = rig
        .hub
        .role
        .issuer()
        .rotate_app_credential(&Audience::parse(SCADA).unwrap())
        .await
        .unwrap();
    *rig.wire.secret.lock().unwrap() = reissued.value.secret.expose().to_owned();
    assert!(rig.check(&token).await.unwrap().is_none());
    assert_eq!(rig.auth.session_count(), 0);
}

/// 場面 ④ `sx` を過ぎる: 見直しは失効（期限）で、セッションを切る（ログインし直し）。
#[tokio::test]
async fn a_session_past_sx_ends_at_the_next_review() {
    let rig = Rig::start().await;
    let token = rig.login(false).await;
    rig.advance(61);
    rig.pass(&token).await;
    assert_eq!(rig.reviews(), 1);
    // 発行元の時計が、`sx`（ログインから 8 時間）を過ぎる。参加の側のセッションの期限はまだ。
    rig.issuer_wall_offset
        .store(8 * 60 * 60 + 1, Ordering::SeqCst);
    rig.advance(61);
    assert!(rig.check(&token).await.unwrap().is_none());
    assert_eq!(rig.auth.session_count(), 0);
    assert!(rig.alerts().is_empty());
}

/// 場面 ① 予定した鍵の更新をまたぐ: 前の証明は退いた鍵で見直され、新しい証明は今の鍵で出る。
/// 参加の側は引き継ぎの鎖で鍵の一覧に追いつき、セッションは続く。2 回の更新をまとめて逃しても追いつく。
#[tokio::test]
async fn a_planned_key_rotation_is_crossed_without_ending_the_session() {
    let rig = Rig::start().await;
    let issuer = rig.hub.role.issuer();
    let pinned = rig.role.key_list();
    let token = rig.login(false).await;

    for _ in 0..2 {
        issuer.prepare_next_key().unwrap();
        issuer.rotate_key().unwrap();
    }
    assert_ne!(issuer.current_key(), pinned.current);
    rig.advance(61);
    rig.pass(&token).await;
    assert_eq!(rig.reviews(), 1);
    assert_eq!(rig.wire.count(CHAIN_PATH), 1);
    assert_eq!(rig.role.key_list().current, issuer.current_key());
    // 追いついた後は、新しいログインも見直しも、鍵の口を呼ばずに通る。
    rig.login(false).await;
    rig.advance(61);
    rig.pass(&token).await;
    assert_eq!(rig.wire.count(CHAIN_PATH), 1);
    assert!(rig.alerts().is_empty());
}

/// 鎖を切った作り直しの後は、追いつけない: 新しいログインは ④（固定からやり直すまで）。
#[tokio::test]
async fn a_broken_chain_is_not_followed() {
    let rig = Rig::start().await;
    rig.hub.role.issuer().replace_key().unwrap();
    assert_eq!(
        rig.role.catch_up_keys().await,
        Err(KeyCatchUpError::ChainBroken)
    );
    assert!(matches!(
        rig.login_with(PASSWORD, false).await,
        LoginOutcome::Unavailable
    ));
    assert_eq!(
        rig.alerts(),
        vec![login_alert(UnverifiableCause::Verify(
            VerifyError::BadSignature
        ))]
    );
}

/// 場面 ② 発行元が `ttl`（120 秒）より長く止まって復旧: 止まっている間は最後の証明のまま通し（要求の
/// たびには試みない）、復旧後の最初の見直しが `ttl` の切れた前の証明で通って、今の権限になる。
#[tokio::test]
async fn an_outage_longer_than_ttl_recovers_with_the_stale_assertion() {
    let rig = Rig::start().await;
    let token = rig.login(false).await;
    rig.grant_read().await;

    rig.wire.set(Mode::Unreachable);
    rig.advance(61);
    assert!(!rig.pass(&token).await.1);
    assert_eq!(rig.reviews(), 1);
    // 次の試みまで間（10 秒）を置く。
    rig.advance(9);
    assert!(!rig.pass(&token).await.1);
    assert_eq!(rig.reviews(), 1);
    rig.advance(2);
    assert!(!rig.pass(&token).await.1);
    assert_eq!(rig.reviews(), 2);

    rig.advance(30 * 60);
    rig.wire.set(Mode::Through);
    assert!(rig.pass(&token).await.1);
    assert_eq!(rig.reviews(), 3);
    // 復旧した: 見直しの時刻が進み、次の 60 秒は呼ばない。
    rig.advance(30);
    assert!(rig.pass(&token).await.1);
    assert_eq!(rig.reviews(), 3);
    assert!(rig.alerts().is_empty());
}

/// 「保持」のセッションは、止まっている間 24 時間で切れる（通常のセッションはセッションの期限まで）。
#[tokio::test]
async fn sessions_end_at_the_outage_limit() {
    let rig = Rig::start().await;
    let remembered = rig.login(true).await;
    rig.wire.set(Mode::Unreachable);
    rig.advance(23 * 60 * 60);
    rig.pass(&remembered).await;
    rig.advance(60 * 60 + 1);
    assert!(rig.check(&remembered).await.unwrap().is_none());
    assert_eq!(rig.auth.session_count(), 0);

    // 通常のセッション: 期限（ここでは 8 時間）まで、最後の証明のまま通る。
    rig.wire.set(Mode::Through);
    let regular = rig.login(false).await;
    rig.wire.set(Mode::Unreachable);
    rig.advance(8 * 60 * 60 - 1);
    rig.pass(&regular).await;
    rig.advance(1);
    assert!(rig.check(&regular).await.unwrap().is_none());
}

/// 上限の直前に出した見直しの応答が、上限の後に届いたら、確かめられる証明でもセッションは切れる
/// （結果は、応答を受けた時刻に当てはめる）。
#[tokio::test]
async fn an_answer_that_arrives_after_the_limit_does_not_revive_the_session() {
    let rig = Rig::start().await;
    let token = rig.login(true).await;
    rig.wire.set(Mode::Unreachable);
    rig.advance(24 * 60 * 60 - 5);
    // 発行元は答える。ただし、答えが届くのは 10 秒後（上限の 5 秒後）。
    rig.wire.set(Mode::Late(Duration::from_secs(10)));
    assert!(rig.check(&token).await.unwrap().is_none());
    assert_eq!(rig.reviews(), 1);
    assert_eq!(rig.auth.session_count(), 0);
    assert!(rig.alerts().is_empty());
}

/// ④ 確かめられない応答（401・中継の 502・読めない本文・確かめられない証明）: その要求は断り、権限は
/// 更新せず、セッションは切らず、運用に知らせる。見直しの時刻も進めない（次の要求でまた見直す）。
#[tokio::test]
async fn an_unverifiable_review_answer_refuses_the_request_and_changes_nothing() {
    let rig = Rig::start().await;
    let token = rig.login(false).await;
    rig.grant_read().await;
    rig.advance(61);

    let good = std::mem::replace(
        &mut *rig.wire.secret.lock().unwrap(),
        format!("bis1_{}", "0".repeat(64)),
    );
    assert!(rig.check(&token).await.is_err());
    *rig.wire.secret.lock().unwrap() = good;
    for (status, body) in [
        (502, "bad gateway"),
        (403, r#"{"result":"revoked","reason":"account"}"#),
        (200, "not json"),
        (200, r#"{"result":"renewed","assertion":"bia1.e30.AAAA"}"#),
    ] {
        rig.wire.set(Mode::Fixed(status, body, None));
        assert!(rig.check(&token).await.is_err());
    }
    let alerts = rig.alerts();
    assert_eq!(alerts.len(), 5);
    assert_eq!(alerts[0], review_alert(UnverifiableCause::Status(401)));
    assert_eq!(alerts[1], review_alert(UnverifiableCause::Status(502)));
    assert_eq!(alerts[2], review_alert(UnverifiableCause::Status(403)));
    assert_eq!(alerts[3], review_alert(UnverifiableCause::Body));
    assert!(matches!(alerts[4].cause, UnverifiableCause::Verify(_)));
    assert_eq!(rig.reviews(), 5);
    assert_eq!(rig.auth.session_count(), 1);

    // 権限は更新されていない: 届かない間は、最後の証明（権限なし）のまま通る。
    rig.wire.set(Mode::Unreachable);
    assert!(!rig.pass(&token).await.1);
    // 復旧の判断は、確かめられた応答でだけ。
    rig.advance(11);
    rig.wire.set(Mode::Through);
    assert!(rig.pass(&token).await.1);
    assert_eq!(rig.alerts().len(), 5);
}

/// REST の `require_auth` も、④ の要求を断る（401 にも 200 にもしない）。
#[tokio::test]
async fn require_auth_fails_a_request_whose_review_cannot_be_verified() {
    let rig = Rig::start().await;
    let token = rig.login(false).await;
    let app = axum::Router::new()
        .route("/api/ping", axum::routing::get(|| async { "pong" }))
        .layer(axum::middleware::from_fn_with_state(
            rig.auth.clone(),
            crate::require_auth,
        ));
    let ok = call(&app, Method::GET, "/api/ping", Some(&token), None).await;
    assert_eq!(ok.status, StatusCode::OK);
    rig.advance(61);
    rig.wire.set(Mode::Fixed(502, "bad gateway", None));
    let refused = call(&app, Method::GET, "/api/ping", Some(&token), None).await;
    assert_eq!(refused.status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(!refused.text.contains("bia1."));
    rig.wire.set(Mode::Through);
    let ok = call(&app, Method::GET, "/api/ping", Some(&token), None).await;
    assert_eq!(ok.status, StatusCode::OK);
}

/// 同じセッションの見直しは 1 本だけ。待っている間のほかの要求は、今の束ねで（待たずに）通る。
#[tokio::test]
async fn only_one_review_per_session_is_in_flight() {
    let rig = Rig::start().await;
    let token = rig.login(false).await;
    rig.grant_read().await;
    rig.advance(61);
    let release = Arc::new(Notify::new());
    rig.wire.set(Mode::Hold(release.clone()));

    let (auth, held) = (rig.auth.clone(), token.clone());
    let first =
        tokio::spawn(async move { auth.authenticate_with_permissions(&held).await.unwrap() });
    while rig.reviews() == 0 {
        tokio::task::yield_now().await;
    }
    // 2 本目・3 本目は見直しに出ない: 今の束ね（権限なし）で通る。
    for _ in 0..2 {
        assert!(!rig.pass(&token).await.1);
    }
    assert_eq!(rig.reviews(), 1);

    release.notify_one();
    let (_, permissions) = first.await.unwrap().expect("the reviewed session");
    assert!(permissions.has(&PermissionKey::parse(READ).unwrap()));
    assert!(rig.pass(&token).await.1);
    assert_eq!(rig.reviews(), 1);
}

/// 見直しを待つ間にログアウトしたトークンは、見直しが通っても通さない（待った後の状態に当てはめる）。
/// 待つ間に捨てられた要求（接続が切れた）は、見直しの印を残さない。
#[tokio::test]
async fn a_review_settles_against_the_token_as_it_is_afterwards() {
    let rig = Rig::start().await;
    let token = rig.login(false).await;
    rig.advance(61);
    let release = Arc::new(Notify::new());
    rig.wire.set(Mode::Hold(release.clone()));

    // 捨てられた要求。
    let (auth, held) = (rig.auth.clone(), token.clone());
    let dropped =
        tokio::spawn(async move { auth.authenticate_with_permissions(&held).await.unwrap() });
    while rig.reviews() == 0 {
        tokio::task::yield_now().await;
    }
    dropped.abort();
    assert!(dropped.await.unwrap_err().is_cancelled());

    // 印は下りている: 次の要求が見直しに出る。その間にログアウト。
    let (auth, held) = (rig.auth.clone(), token.clone());
    let pending =
        tokio::spawn(async move { auth.authenticate_with_permissions(&held).await.unwrap() });
    while rig.reviews() == 1 {
        tokio::task::yield_now().await;
    }
    rig.auth.logout(&token);
    release.notify_one();
    assert!(pending.await.unwrap().is_none());
    assert!(rig.check(&token).await.unwrap().is_none());
}

/// 認証モードの切り替え（ADR-0034 §6）は、参加のセッションにも今のまま効く。
#[tokio::test]
async fn switching_the_auth_mode_ends_joined_sessions() {
    let rig = Rig::start().await;
    let token = rig.login(false).await;
    assert_eq!(rig.auth.switch_auth_mode(AuthMode::NoLogin), 1);
    assert!(rig.check(&token).await.unwrap().is_none());
    assert!(matches!(
        rig.login_with(PASSWORD, false).await,
        LoginOutcome::LoginDisabled
    ));
    assert_eq!(rig.wire.count(LOGIN_PATH), 1);
}

/// 秘密を `Debug` に出さない。
#[test]
fn requests_and_responses_do_not_print_their_bodies() {
    let request = Shared::post(LOGIN_PATH, json!({ "password": "s3cret-value" }));
    assert!(!format!("{request:?}").contains("s3cret-value"));
    let response = IssuerResponse {
        status: 200,
        body: b"bia1.s3cret-value".to_vec(),
        retry_after: None,
    };
    assert!(!format!("{:?}", IssuerReply::Response(response)).contains("s3cret-value"));
}
