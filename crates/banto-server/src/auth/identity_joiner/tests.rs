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
    /// tokio の時計でこれだけ待ってから、発行元を呼ばずに、この状態と本文を返す（応答が遅い）。
    Slow(Duration, u16, &'static str),
    /// 知らせが来るまで待ってから、発行元を呼ぶ。
    Hold(Arc<Notify>),
    /// 知らせが来るまで待ってから、発行元を呼ばずに、この状態と本文を返す。
    HoldFixed(Arc<Notify>, u16, &'static str),
    /// 知らせが来るまで待ってから、「届かない」を返す。
    HoldUnreachable(Arc<Notify>),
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
            Mode::Slow(delay, status, body) => {
                tokio::time::sleep(delay).await;
                IssuerReply::Response(IssuerResponse {
                    status,
                    body: body.as_bytes().to_vec(),
                    retry_after: None,
                })
            }
            Mode::Hold(release) => {
                release.notified().await;
                IssuerReply::Response(self.forward(&request).await)
            }
            Mode::HoldFixed(release, status, body) => {
                release.notified().await;
                IssuerReply::Response(IssuerResponse {
                    status,
                    body: body.as_bytes().to_vec(),
                    retry_after: None,
                })
            }
            Mode::HoldUnreachable(release) => {
                release.notified().await;
                IssuerReply::Unreachable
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

/// 参加のアプリの監査: 発行元とは別の DB に、`audit_log`（と、一覧が読む `settings`）だけを持つ
/// （利用者の表は無い）。
async fn joiner_audit() -> AuditLogService {
    let db = banto_storage::Db::connect_sqlite_memory()
        .await
        .expect("connect");
    sqlx::query("CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL)")
        .execute(db.as_sqlite().expect("sqlite handle"))
        .await
        .expect("create settings");
    sqlx::query(
        "CREATE TABLE audit_log (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            ts TEXT NOT NULL DEFAULT (datetime('now')),
            actor_username TEXT, actor_id INTEGER, actor_role TEXT, actor_kind TEXT,
            actor_uid TEXT,
            action TEXT NOT NULL, resource TEXT NOT NULL, entity_id TEXT, detail TEXT,
            origin TEXT NOT NULL, result TEXT NOT NULL DEFAULT 'ok'
        )",
    )
    .execute(db.as_sqlite().expect("sqlite handle"))
    .await
    .expect("create audit_log");
    AuditLogService::new(db)
}

/// 監査の 1 行の、見比べる列。
#[derive(Debug, PartialEq)]
struct AuditRow {
    action: String,
    result: String,
    origin: String,
    username: Option<String>,
    id: Option<i64>,
    role: Option<String>,
    kind: Option<String>,
    uid: Option<String>,
    detail: Option<String>,
}

impl AuditRow {
    fn anonymous(action: &str, result: &str, username: &str) -> Self {
        Self {
            action: action.to_owned(),
            result: result.to_owned(),
            origin: "rest".to_owned(),
            username: Some(username.to_owned()),
            id: None,
            role: None,
            kind: None,
            uid: None,
            detail: None,
        }
    }

    /// 参加のセッションの主体（`alice`・`viewer`）の行。
    fn alice(action: &str, uid: &str) -> Self {
        Self {
            role: Some("viewer".to_owned()),
            kind: Some("account".to_owned()),
            uid: Some(uid.to_owned()),
            ..Self::anonymous(action, "ok", "alice")
        }
    }
}

/// 発行元（本物）と、それに参加したアプリ `scada` の `AuthState`。
struct Rig {
    hub: Bench,
    /// 参加のアプリの監査（発行元の監査 `hub.audit` とは別の DB）。
    audit: AuditLogService,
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
        Self::start_tuned(hub, rate_limit, |config| {
            if let Some(timeout) = timeout {
                config.request_timeout = timeout;
            }
        })
        .await
    }

    /// `nonce` の表の容量が 1 の参加のアプリ（控えが 1 つでも残っていれば、次の要求を出せない）。
    async fn start_with_one_nonce() -> Self {
        Self::start_tuned(Bench::start().await, RateLimitPolicy::default(), |config| {
            config.nonce_capacity = 1;
        })
        .await
    }

    async fn start_tuned(
        hub: Bench,
        rate_limit: RateLimitPolicy,
        tune: impl FnOnce(&mut JoinerConfig),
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
        let audit = joiner_audit().await;
        let mut config = JoinerConfig::new(
            key_list,
            Audience::parse(SCADA).unwrap(),
            ["admin", "editor", "viewer"],
            PermissionCatalog::empty()
                .register(READ, "perm.label", "perm.desc")
                .unwrap(),
            audit.clone(),
        );
        let sink = alerts.clone();
        config.alert = Some(Arc::new(move |alert: &JoinerAlert| {
            sink.lock().unwrap().push(alert.clone());
        }));
        tune(&mut config);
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
            audit,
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

    /// 参加のアプリの監査の行（古い順。`resource` は全部 `auth` のはず）。
    async fn audit_rows(&self) -> Vec<AuditRow> {
        let mut rows = self
            .audit
            .list(banto_core::ListParams::default())
            .await
            .expect("list the audit log")
            .rows;
        rows.sort_by_key(|row| row.id);
        rows.into_iter()
            .map(|row| {
                assert_eq!(row.resource, "auth");
                assert_eq!(row.entity_id, None);
                AuditRow {
                    action: row.action,
                    result: row.result,
                    origin: row.origin,
                    username: row.actor_username,
                    id: row.actor_id,
                    role: row.actor_role,
                    kind: row.actor_kind,
                    uid: row.actor_uid,
                    detail: row.detail,
                }
            })
            .collect()
    }

    /// `alice` の `sub`（発行元の `users.account_uid`）。
    async fn alice_uid(&self) -> String {
        let users = self.hub.role.users();
        let alice = users.get_by_username("alice").await.unwrap().unwrap();
        alice.account_uid.expect("an account has an account_uid")
    }

    /// 参加のアプリの認証の口（`auth_routes` を、自前のアプリと同じ `audit_logout_middleware` で包む）。
    fn auth_router(&self) -> axum::Router {
        crate::auth_routes(self.auth.clone()).layer(axum::middleware::from_fn_with_state(
            crate::routes::LogoutAuditState {
                auth: self.auth.clone(),
                audit: self.audit.clone(),
            },
            crate::routes::audit_logout_middleware,
        ))
    }

    fn advance(&self, secs: u64) {
        self.auth.advance(Duration::from_secs(secs));
    }

    fn reviews(&self) -> usize {
        self.wire.count(REVIEW_PATH)
    }

    /// 表に残っている `nonce` の控えの数。
    fn pending_nonces(&self) -> usize {
        self.role.shared.nonces.lock().unwrap().len()
    }

    /// 保護された要求を 1 本、別のタスクで出す。
    fn spawn_check(&self, token: &str) -> tokio::task::JoinHandle<Checked> {
        let (auth, token) = (self.auth.clone(), token.to_owned());
        tokio::spawn(async move { auth.authenticate_with_permissions(&token).await })
    }

    /// 見直しを 1 本、通信の口で止めたまま、同じセッションの保護された要求をもう 1 本出す。2 本目は
    /// 見直しに出ず、結果が出るまで通らない（待つ）。返すのは（見直しを出した要求、待っている要求）。
    async fn review_with_a_waiter(
        &self,
        token: &str,
    ) -> (
        tokio::task::JoinHandle<Checked>,
        tokio::task::JoinHandle<Checked>,
    ) {
        let before = self.reviews();
        let leader = self.spawn_check(token);
        while self.reviews() == before {
            tokio::task::yield_now().await;
        }
        let waiter = self.spawn_check(token);
        for _ in 0..50 {
            tokio::task::yield_now().await;
        }
        assert!(
            !waiter.is_finished(),
            "a request must not pass before the review in flight has its result"
        );
        assert_eq!(self.reviews(), before + 1, "one review is shared");
        (leader, waiter)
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
        self.set_read(true).await;
    }

    /// 発行元で、`alice` の `scada.read` を外す（権限の縮小。`auth_epoch` は進まない）。
    async fn revoke_read(&self) {
        self.set_read(false).await;
    }

    async fn set_read(&self, granted: bool) {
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
        let keys = if granted {
            vec![PermissionKey::parse(READ).unwrap()]
        } else {
            Vec::new()
        };
        users
            .set_permissions(self.alice_id().await, &keys, None, "boss")
            .await
            .unwrap();
    }

    /// 次の `GET /api/auth/identity` の照合が返った直後（応答を組み立てる前）に、同じセッションの
    /// 別の要求を 1 本差し込む: 発行元が戻り、その要求の見直しが、縮んだ権限と復旧を記録に反映する。
    fn recover_right_after_the_next_identity_check(&self, token: &str) {
        let (auth, wire, token) = (self.auth.clone(), self.wire.clone(), token.to_owned());
        set_after_linked_check(Box::pin(async move {
            let before = wire.count(REVIEW_PATH);
            // 次の試みまでの間（10 秒）を過ぎた。
            auth.advance(Duration::from_secs(10));
            wire.set(Mode::Through);
            let checked = auth.authenticate_with_permissions(&token).await;
            assert!(!has_read(checked), "the recovery shrinks the permissions");
            assert_eq!(wire.count(REVIEW_PATH), before + 1, "the recovery reviewed");
            assert_eq!(
                auth.identity_link(&token).map(|link| link.state),
                Some(IdentityLinkState::Verified),
                "the record is recovered before the first request answers"
            );
        }));
    }
}

thread_local! {
    /// [`after_linked_check`] が 1 回だけ走らせる差し込み（試験は 1 スレッドの実行器で回る）。
    static AFTER_LINKED_CHECK: std::cell::RefCell<Option<BoxFuture<'static, ()>>> =
        const { std::cell::RefCell::new(None) };
}

fn set_after_linked_check(interleaved: BoxFuture<'static, ()>) {
    AFTER_LINKED_CHECK.with(|slot| *slot.borrow_mut() = Some(interleaved));
}

/// `authenticate_external_with_link` が、照合の返った後・応答を組み立てる前に呼ぶ。仕掛けた差し込みが
/// あれば 1 回だけ走らせる（無ければ何もしない）。
pub(super) async fn after_linked_check() {
    let interleaved = AFTER_LINKED_CHECK.with(|slot| slot.borrow_mut().take());
    if let Some(interleaved) = interleaved {
        interleaved.await;
    }
}

type Checked = Result<Option<(AuthenticatedSession, SessionPermissions)>, BantoError>;

fn has_read(checked: Checked) -> bool {
    let (_, permissions) = checked.expect("no error").expect("a valid session");
    permissions.has(&PermissionKey::parse(READ).unwrap())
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

// ---- 監査（決定 §8、段 B4） -------------------------------------------------

/// ログインの成功は `login`、発行元が「違う資格情報」と答えたら `login_failed`。自前のログインの行と
/// 同じ形で、成功の主体は証明の写し（`actor_uid` = `sub`、`actor_id` は NULL）。
#[tokio::test]
async fn login_and_a_wrong_password_are_audited_like_an_own_login() {
    let rig = Rig::start().await;
    let uid = rig.alice_uid().await;
    rig.login(false).await;
    assert!(matches!(
        rig.login_with("wrong password", false).await,
        LoginOutcome::InvalidCredentials
    ));
    // 上限なしの `login` も同じ行を書く。
    assert!(rig.auth.login("alice", PASSWORD).await.is_some());
    assert!(rig.auth.login("alice", "wrong password").await.is_none());
    assert_eq!(
        rig.audit_rows().await,
        vec![
            AuditRow::alice("login", &uid),
            AuditRow::anonymous("login_failed", "failed", "alice"),
            AuditRow::alice("login", &uid),
            AuditRow::anonymous("login_failed", "failed", "alice"),
        ]
    );
}

/// 試した名前は、自前のログインと同じ上限（32 文字）で切り詰めて残す（Issue #278）。パスワードは残さない。
#[tokio::test]
async fn a_failed_login_keeps_a_bounded_username_and_no_password() {
    let rig = Rig::start().await;
    let long = "x".repeat(200);
    assert!(matches!(
        rig.auth
            .login_rate_limited(Some(IP), &long, "a secret password", false)
            .await,
        LoginOutcome::InvalidCredentials
    ));
    let rows = rig.audit_rows().await;
    assert_eq!(rows.len(), 1);
    let username = rows[0].username.clone().unwrap();
    assert_eq!(
        username,
        banto_admin_services::users::bound_username_for_audit(&long)
    );
    assert!(username.chars().count() < 40, "{username}");
    assert_eq!(
        rows[0],
        AuditRow::anonymous("login_failed", "failed", &username)
    );
}

/// 資格情報が判定されなかった要求（届かない・確かめられない・発行元の上限・自分の上限）は、監査の行を
/// 増やさない（失敗の数に入らないので、行だけが増える口になる。conventions §1）。
#[tokio::test]
async fn logins_that_were_not_judged_leave_no_audit_row() {
    let rig = Rig::start().await;
    rig.wire.set(Mode::Unreachable);
    assert!(matches!(
        rig.login_with(PASSWORD, false).await,
        LoginOutcome::IdentityUnreachable
    ));
    rig.wire.set(Mode::Fixed(500, "{}", None));
    assert!(matches!(
        rig.login_with(PASSWORD, false).await,
        LoginOutcome::IdentityUnverified
    ));
    rig.wire.set(Mode::Fixed(200, "not json", None));
    assert!(matches!(
        rig.login_with(PASSWORD, false).await,
        LoginOutcome::IdentityUnverified
    ));
    rig.wire
        .set(Mode::Fixed(429, "{}", Some(Duration::from_secs(7))));
    assert!(matches!(
        rig.login_with(PASSWORD, false).await,
        LoginOutcome::RateLimited { .. }
    ));
    assert_eq!(rig.audit_rows().await, vec![]);

    // 自分の上限: 失敗を重ねて閉め出された後の試行は、発行元へ行かず、行も書かない。
    rig.wire.set(Mode::Through);
    let mut failed = 0;
    loop {
        match rig.login_with("wrong password", false).await {
            LoginOutcome::InvalidCredentials => failed += 1,
            LoginOutcome::RateLimited { .. } => break,
            other => panic!("unexpected: {other:?}"),
        }
        assert!(failed < 50, "the throttle never closed");
    }
    assert!(matches!(
        rig.login_with(PASSWORD, false).await,
        LoginOutcome::RateLimited { .. }
    ));
    let rows = rig.audit_rows().await;
    assert_eq!(rows.len(), failed);
    assert!(rows.iter().all(|row| row.action == "login_failed"));
}

/// ログアウトは、自前のアプリと同じ `audit_logout_middleware` が、切ったセッションの主体
/// （`actor_uid` = `sub`）で書く。切るセッションの無いログアウトは書かない（Issue #278）。
#[tokio::test]
async fn logout_is_audited_with_the_session_s_uid_and_only_when_it_ended_a_session() {
    let rig = Rig::start().await;
    let uid = rig.alice_uid().await;
    let router = rig.auth_router();
    let token = rig.login(false).await;

    let no_token = call(&router, Method::POST, "/api/auth/logout", None, None).await;
    assert_eq!(no_token.status, StatusCode::OK, "{}", no_token.text);
    let unknown = call(
        &router,
        Method::POST,
        "/api/auth/logout",
        Some("not-a-token"),
        None,
    )
    .await;
    assert_eq!(unknown.status, StatusCode::OK, "{}", unknown.text);
    assert_eq!(rig.audit_rows().await, vec![AuditRow::alice("login", &uid)]);

    let done = call(
        &router,
        Method::POST,
        "/api/auth/logout",
        Some(&token),
        None,
    )
    .await;
    assert_eq!(done.status, StatusCode::OK, "{}", done.text);
    assert!(rig.check(&token).await.unwrap().is_none());
    // もう切れているトークンでのログアウトは、行を足さない。
    call(
        &router,
        Method::POST,
        "/api/auth/logout",
        Some(&token),
        None,
    )
    .await;
    assert_eq!(
        rig.audit_rows().await,
        vec![
            AuditRow::alice("login", &uid),
            AuditRow::alice("logout", &uid)
        ]
    );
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
    // 監査の主体: 利用者の行の id は持たない（参加のアプリに利用者の表は無い）。人を引く鍵は
    // `uid`（証明の `sub`＝発行元の `account_uid`。決定 §8）。
    let actor = rig.auth.audit_actor(&session);
    assert_eq!(actor.id, None);
    assert_eq!(actor.uid, alice.account_uid);
    assert_eq!(
        actor,
        AuditActor::shared_account("alice", alice.account_uid.as_deref().unwrap(), "viewer")
    );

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

/// Issue #1363: 参加のアプリのセッションも、一覧に出て、1 件ずつ切れる。出すのは最後の証明の中身で、
/// 一覧を読んでも発行元へは問い合わせない。束ねの無いトークンは出さない。
#[tokio::test]
async fn joined_sessions_are_listed_and_revoked_one_by_one() {
    let rig = Rig::start().await;
    let kept = rig.login(false).await;
    let cut = rig.login(true).await;
    // 束ねの無いアカウントのトークン（次の要求で断られる）。
    rig.auth.issue_token(Identity {
        id: "mallory".to_string(),
        name: "mallory".to_string(),
        role: "admin".to_string(),
        account_id: None,
    });
    let calls = rig.wire.calls.lock().unwrap().len();

    let list = rig.auth.list_sessions(Some(&kept)).await.unwrap();
    // The accounts are the issuer's: no row names one of this app.
    assert!(list.sessions.iter().all(|row| row.account_id.is_none()));
    assert!(!list.sessions.is_empty());
    assert_eq!(rig.wire.calls.lock().unwrap().len(), calls);
    assert_eq!(list.sessions.len(), 2);
    for entry in &list.sessions {
        assert_eq!(
            (
                entry.username.as_str(),
                entry.kind.as_str(),
                entry.role.as_str()
            ),
            ("alice", "account", "viewer")
        );
        assert_eq!(entry.ip.as_deref(), Some("192.0.2.10"));
    }
    let wire = serde_json::to_string(&list).unwrap();
    assert!(!wire.contains(&kept) && !wire.contains(&cut));
    // 証明も出さない（JWS の頭）。
    assert!(!wire.contains("eyJ"), "{wire}");

    let target = list.sessions.iter().find(|entry| !entry.current).unwrap();
    assert!(target.remembered);
    rig.auth.revoke_session(&target.id, Some(&kept)).unwrap();
    assert!(rig.check(&cut).await.unwrap().is_none());
    assert!(rig.check(&kept).await.unwrap().is_some());
    let own = list.sessions.iter().find(|entry| entry.current).unwrap();
    assert!(rig.auth.revoke_session(&own.id, Some(&kept)).is_err());
}

/// 発行元に届かない間の新しいログインは 503（`IdentityUnreachable`）。知らせは出さない（④ ではない）。
#[tokio::test]
async fn login_is_503_while_the_issuer_is_unreachable() {
    let rig = Rig::start().await;
    rig.wire.set(Mode::Unreachable);
    assert!(matches!(
        rig.login_with(PASSWORD, false).await,
        LoginOutcome::IdentityUnreachable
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
        LoginOutcome::IdentityUnreachable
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
        LoginOutcome::IdentityUnverified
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
            LoginOutcome::IdentityUnverified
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
        LoginOutcome::IdentityUnverified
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

/// 「パスワードの変更が必要」の印のあるアカウント（Issue #1351、D6）: 今のセッションは次の見直しで切れ、
/// ログインは断って発行元で変えるよう案内する。セッションは作らない。運用への知らせは出さない（発行元の
/// 正しい答えなので「確かめられない」ではない）。失敗の回数にも数えない。発行元で変えれば、また入れる。
#[tokio::test]
async fn an_account_that_must_change_its_password_is_refused_and_sent_to_the_issuer() {
    let rig = Rig::start().await;
    let users = rig.hub.role.users();
    let id = rig.alice_id().await;
    let before = rig.login(false).await;

    users
        .set_must_change_password(id, true, None, None)
        .await
        .unwrap();
    rig.advance(61);
    assert!(rig.check(&before).await.unwrap().is_none());
    assert_eq!(rig.auth.session_count(), 0);

    // 参加の側の失敗の上限（5 回）を超えて繰り返しても、同じ答え。
    for _ in 0..7 {
        assert!(matches!(
            rig.login_with(PASSWORD, false).await,
            LoginOutcome::PasswordChangeRequired
        ));
    }
    assert_eq!(rig.auth.session_count(), 0);
    assert!(rig.alerts().is_empty());
    // 上限なしの `login` は、トークンを返さない。
    assert!(rig.auth.login("alice", PASSWORD).await.is_none());

    // ログインの口の答え: パスワード違いと同じ形（200 `{success:false,error}`）で、案内の文。
    let response = rig
        .auth_router()
        .oneshot(
            Request::post("/api/auth/login")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "username": "alice", "password": PASSWORD }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&body).unwrap(),
        json!({ "success": false, "error": crate::auth::LOGIN_PASSWORD_CHANGE_REQUIRED_MESSAGE })
    );

    // 監査: 断ったログインは `login_failed`、理由つき、主体なし。
    let refused: Vec<AuditRow> = rig
        .audit_rows()
        .await
        .into_iter()
        .filter(|row| row.action == "login_failed")
        .collect();
    assert_eq!(refused.len(), 9);
    for row in &refused {
        assert_eq!(
            *row,
            AuditRow {
                detail: Some(r#"{"reason":"password_change_required"}"#.to_owned()),
                ..AuditRow::anonymous("login_failed", "failed", "alice")
            }
        );
    }

    // 違うパスワードは、今までどおり。
    assert!(matches!(
        rig.login_with("wrong password", false).await,
        LoginOutcome::InvalidCredentials
    ));

    // 発行元で本人が変えると、新しいパスワードで入れる。
    users
        .change_password("alice", PASSWORD, "a-brand-new-password")
        .await
        .unwrap();
    assert!(matches!(
        rig.auth
            .login_rate_limited(Some(IP), "alice", "a-brand-new-password", false)
            .await,
        LoginOutcome::Success(_)
    ));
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
    assert!(
        matches!(first, LoginOutcome::IdentityUnverified),
        "{first:?}"
    );
    assert!(
        matches!(second, LoginOutcome::IdentityUnverified),
        "{second:?}"
    );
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
    rig.hub.role.issuer().advance_igen().await.unwrap();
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
        LoginOutcome::IdentityUnverified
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

/// 同じセッションの見直しは 1 本だけ。見直しの時期に来たほかの要求は、その結果を待ち、新しい権限で
/// 判断する（結果が出る前に、古い権限で通さない）。
#[tokio::test]
async fn requests_during_a_review_wait_for_its_result() {
    let rig = Rig::start().await;
    let token = rig.login(false).await;
    rig.grant_read().await;
    rig.advance(61);
    let release = Arc::new(Notify::new());
    rig.wire.set(Mode::Hold(release.clone()));

    let (leader, waiter) = rig.review_with_a_waiter(&token).await;
    release.notify_one();
    assert!(has_read(leader.await.unwrap()));
    assert!(has_read(waiter.await.unwrap()));
    // 見直しの時期でない要求は、待たずに通る。
    assert!(rig.pass(&token).await.1);
    assert_eq!(rig.reviews(), 1);
}

/// 回帰（#1200 のレビュー）: 見直しの結果が失効（②）のとき、並行する保護された要求は事前に通らない。
/// 結果が出たら、どちらも切れている。
#[tokio::test]
async fn a_request_does_not_pass_ahead_of_a_review_that_revokes() {
    let rig = Rig::start().await;
    let token = rig.login(false).await;
    rig.advance(61);
    let release = Arc::new(Notify::new());
    let revoked = r#"{"result":"revoked","reason":"account"}"#;
    rig.wire.set(Mode::HoldFixed(release.clone(), 200, revoked));

    let (leader, waiter) = rig.review_with_a_waiter(&token).await;
    release.notify_one();
    assert!(leader.await.unwrap().unwrap().is_none());
    assert!(waiter.await.unwrap().unwrap().is_none());
    assert_eq!(rig.auth.session_count(), 0);
    assert_eq!(rig.reviews(), 1);
    assert!(rig.alerts().is_empty());
}

/// 回帰（#1200 のレビュー）: 見直しの結果が確かめられない（④）とき、並行する保護された要求も断る
/// （事前に通らない）。知らせは 1 回。セッションと権限はそのまま。
#[tokio::test]
async fn a_request_does_not_pass_ahead_of_a_review_that_cannot_be_verified() {
    let rig = Rig::start().await;
    let token = rig.login(false).await;
    rig.grant_read().await;
    rig.advance(61);
    let release = Arc::new(Notify::new());
    rig.wire
        .set(Mode::HoldFixed(release.clone(), 502, "bad gateway"));

    let (leader, waiter) = rig.review_with_a_waiter(&token).await;
    release.notify_one();
    assert!(leader.await.unwrap().is_err());
    assert!(waiter.await.unwrap().is_err());
    assert_eq!(rig.alerts(), [review_alert(UnverifiableCause::Status(502))]);
    assert_eq!(rig.reviews(), 1);
    assert_eq!(rig.auth.session_count(), 1);

    // 復旧の判断は、確かめられた応答でだけ。
    rig.wire.set(Mode::Through);
    assert!(rig.pass(&token).await.1);
}

/// 見直しの結果が届かない（③）とき、待っていた要求も、最後の証明（権限なし）で通る。
#[tokio::test]
async fn requests_waiting_on_an_unreachable_review_pass_with_the_last_assertion() {
    let rig = Rig::start().await;
    let token = rig.login(false).await;
    rig.grant_read().await;
    rig.advance(61);
    let release = Arc::new(Notify::new());
    rig.wire.set(Mode::HoldUnreachable(release.clone()));

    let (leader, waiter) = rig.review_with_a_waiter(&token).await;
    release.notify_one();
    assert!(!has_read(leader.await.unwrap()));
    assert!(!has_read(waiter.await.unwrap()));
    assert_eq!(rig.reviews(), 1);
    assert_eq!(rig.auth.session_count(), 1);
    assert!(rig.alerts().is_empty());
}

/// 見直しを出した要求が途中で捨てられたら、待っていた要求が見直しを出し直す（待ったままにならない。
/// 古い権限でも通らない）。
#[tokio::test]
async fn a_waiting_request_takes_over_a_review_whose_request_was_dropped() {
    let rig = Rig::start().await;
    let token = rig.login(false).await;
    rig.grant_read().await;
    rig.advance(61);
    let release = Arc::new(Notify::new());
    rig.wire.set(Mode::Hold(release.clone()));

    let (leader, waiter) = rig.review_with_a_waiter(&token).await;
    leader.abort();
    assert!(leader.await.unwrap_err().is_cancelled());
    while rig.reviews() == 1 {
        tokio::task::yield_now().await;
    }
    release.notify_one();
    assert!(has_read(waiter.await.unwrap()));
    assert_eq!(rig.reviews(), 2);
    assert_eq!(rig.pending_nonces(), 0);
}

/// 回帰（#1200 のレビュー）: `reason` が欠けている・知らない値の `revoked` は、発行元の応答の形では
/// ないので ④（その要求を断り、セッションは切らない）。知っている理由なら ②。
#[tokio::test]
async fn a_revocation_without_a_known_reason_is_not_a_revocation() {
    let rig = Rig::start().await;
    let token = rig.login(false).await;
    rig.advance(61);
    for body in [
        r#"{"result":"revoked"}"#,
        r#"{"result":"revoked","reason":null}"#,
        r#"{"result":"revoked","reason":"because"}"#,
        r#"{"result":"revoked","reason":7}"#,
    ] {
        rig.wire.set(Mode::Fixed(200, body, None));
        assert!(rig.check(&token).await.is_err(), "{body}");
        assert_eq!(rig.auth.session_count(), 1, "{body}");
    }
    assert_eq!(rig.alerts(), vec![review_alert(UnverifiableCause::Body); 4]);
    // セッションは生きている: 確かめられた応答で通る。
    rig.wire.set(Mode::Through);
    rig.pass(&token).await;

    // 発行元が出す理由は、どれも失効。
    for reason in [
        "invalid",
        "audience",
        "account",
        "generation",
        "issuer_generation",
        "expired",
    ] {
        let token = rig.login(false).await;
        rig.advance(61);
        let body: &'static str =
            Box::leak(format!(r#"{{"result":"revoked","reason":"{reason}"}}"#).into_boxed_str());
        rig.wire.set(Mode::Fixed(200, body, None));
        assert!(rig.check(&token).await.unwrap().is_none(), "{reason}");
        rig.wire.set(Mode::Through);
    }
    assert_eq!(rig.auth.session_count(), 1);
    assert_eq!(rig.alerts().len(), 4);
}

// ---- nonce の控えの後始末 ---------------------------------------------------

/// 回帰（#1200 のレビュー）: 通らなかったログイン（違うパスワード・確かめられない応答・届かない）の
/// 控えは表に残らない。容量 1 でも、直後の正しいログインが通る。
#[tokio::test]
async fn a_failed_login_gives_its_nonce_back() {
    let rig = Rig::start_with_one_nonce().await;
    assert!(matches!(
        rig.login_with("wrong password", false).await,
        LoginOutcome::InvalidCredentials
    ));
    assert_eq!(rig.pending_nonces(), 0);
    rig.auth.logout(&rig.login(false).await);

    for mode in [
        Mode::Fixed(502, "bad gateway", None),
        Mode::Fixed(200, "not json", None),
        Mode::Fixed(
            200,
            r#"{"result":"issued","assertion":"bia1.e30.AAAA"}"#,
            None,
        ),
        Mode::Unreachable,
    ] {
        rig.wire.set(mode);
        assert!(matches!(
            rig.login_with(PASSWORD, false).await,
            LoginOutcome::IdentityUnverified | LoginOutcome::IdentityUnreachable
        ));
        assert_eq!(rig.pending_nonces(), 0);
        rig.wire.set(Mode::Through);
        rig.login(false).await;
    }
    assert_eq!(rig.pending_nonces(), 0);
}

/// 回帰（#1200 のレビュー）: 届かない見直し・確かめられない見直しを繰り返しても、表は埋まらない
/// （容量 1 でも、復旧の後の見直しを出せる）。
#[tokio::test]
async fn reviews_that_do_not_succeed_give_their_nonces_back() {
    let rig = Rig::start_with_one_nonce().await;
    let token = rig.login(false).await;
    rig.grant_read().await;
    rig.advance(61);
    rig.wire.set(Mode::Unreachable);
    for _ in 0..5 {
        assert!(!rig.pass(&token).await.1);
        assert_eq!(rig.pending_nonces(), 0);
        rig.advance(11);
    }
    assert_eq!(rig.reviews(), 5);
    for mode in [
        Mode::Fixed(502, "bad gateway", None),
        Mode::Fixed(
            200,
            r#"{"result":"renewed","assertion":"bia1.e30.AAAA"}"#,
            None,
        ),
    ] {
        rig.wire.set(mode);
        assert!(rig.check(&token).await.is_err());
        assert_eq!(rig.pending_nonces(), 0);
    }
    rig.wire.set(Mode::Through);
    assert!(rig.pass(&token).await.1);
    assert_eq!(rig.pending_nonces(), 0);
}

/// 回帰（#1200 のレビュー）: 取り消された交換（要求の future が捨てられた）の控えも外れる。
#[tokio::test]
async fn a_cancelled_exchange_gives_its_nonce_back() {
    let rig = Rig::start_with_one_nonce().await;
    let release = Arc::new(Notify::new());

    // 取り消されたログイン。
    rig.wire.set(Mode::Hold(release.clone()));
    let auth = rig.auth.clone();
    let login = tokio::spawn(async move {
        auth.login_rate_limited(Some(IP), "alice", PASSWORD, false)
            .await
    });
    while rig.wire.count(LOGIN_PATH) == 0 {
        tokio::task::yield_now().await;
    }
    assert_eq!(rig.pending_nonces(), 1);
    login.abort();
    assert!(login.await.unwrap_err().is_cancelled());
    assert_eq!(rig.pending_nonces(), 0);
    rig.wire.set(Mode::Through);
    let token = rig.login(false).await;

    // 取り消された見直し。
    rig.advance(61);
    rig.wire.set(Mode::Hold(release.clone()));
    let review = rig.spawn_check(&token);
    while rig.reviews() == 0 {
        tokio::task::yield_now().await;
    }
    assert_eq!(rig.pending_nonces(), 1);
    review.abort();
    assert!(review.await.unwrap_err().is_cancelled());
    assert_eq!(rig.pending_nonces(), 0);
    rig.wire.set(Mode::Through);
    rig.pass(&token).await;
    assert_eq!(rig.pending_nonces(), 0);
}

// ---- 開いている SSE ---------------------------------------------------------

/// 回帰（#1200 のレビュー）: 認可の条件の無い SSE でも、再確認の見直しが確かめられない（④）なら
/// その流れを閉じる（保存先の一時的なエラーのようには開いたままにしない）。届かない間（③）は、
/// 最後の証明で開いたまま。
#[tokio::test]
async fn an_open_stream_ends_when_its_review_cannot_be_verified() {
    use crate::sse::tests::{open_plant, Plant};
    let rig = Rig::start().await;
    let token = rig.login(false).await;
    let mut open = open_plant(&rig.auth, Plant::new(), &token).await;
    open.recheck_keeps_open(1).await;

    // ③ 届かない: 見直しに出るが、最後の証明のまま開いている。
    rig.advance(61);
    rig.wire.set(Mode::Unreachable);
    open.recheck_keeps_open(2).await;
    assert_eq!(rig.reviews(), 1);

    // ① 復旧: 開いたまま。
    rig.advance(11);
    rig.wire.set(Mode::Through);
    open.recheck_keeps_open(3).await;
    assert_eq!(rig.reviews(), 2);

    // ④ 確かめられない: 閉じる。セッションは切らない（運用に知らせる）。
    rig.advance(61);
    rig.wire.set(Mode::Fixed(502, "bad gateway", None));
    open.recheck_closes().await;
    assert_eq!(rig.reviews(), 3);
    assert_eq!(rig.alerts(), [review_alert(UnverifiableCause::Status(502))]);
    assert_eq!(rig.auth.session_count(), 1);
}

/// 失効（②）は、開いている SSE を今までどおり閉じる。
#[tokio::test]
async fn an_open_stream_ends_when_its_review_revokes() {
    use crate::sse::tests::{open_plant, Plant};
    let rig = Rig::start().await;
    let token = rig.login(false).await;
    let mut open = open_plant(&rig.auth, Plant::new(), &token).await;
    rig.advance(61);
    rig.wire.set(Mode::Fixed(
        200,
        r#"{"result":"revoked","reason":"generation"}"#,
        None,
    ));
    open.recheck_closes().await;
    assert_eq!(rig.auth.session_count(), 0);
}

/// SSE の再確認の、外側の打ち切り（5 秒）より遅く、発行元の待ち時間（既定の 10 秒）より早い応答。
const SLOW_ANSWER: Duration = Duration::from_secs(7);
/// 遅い再確認の後のフレームを待つ上限（tokio の止めた時計で数える）。
const SLOW_FRAME: Duration = Duration::from_secs(120);

/// 既定の時間の設定のまま、見直しを控えたセッションの流れを開き、tokio の時計を止める（この後の待ちは、
/// 実時間を使わずに進む）。
async fn open_stream_with_a_due_review() -> (Rig, crate::sse::tests::Open) {
    use crate::sse::tests::{open_plant, Plant};
    let rig = Rig::start().await;
    let token = rig.login(false).await;
    let mut open = open_plant(&rig.auth, Plant::new(), &token).await;
    open.recheck_keeps_open(1).await;
    rig.advance(61);
    tokio::time::pause();
    (rig, open)
}

/// 回帰（#1200 のクロスレビュー P1）: 発行元が、SSE の再確認の外側の打ち切り（5 秒）より後、待ち時間
/// （既定の 10 秒）より前に失効を返すとき、流れは応答を待って閉じる（確認を途中で取り消して、古い認可の
/// まま次の再確認までデータを送り続けない）。
#[tokio::test]
async fn an_open_stream_waits_for_a_revocation_that_answers_after_the_recheck_timeout() {
    let (rig, mut open) = open_stream_with_a_due_review().await;
    assert!(SLOW_ANSWER > crate::sse::REVALIDATE_TIMEOUT);
    let started = tokio::time::Instant::now();
    rig.wire.set(Mode::Slow(
        SLOW_ANSWER,
        200,
        r#"{"result":"revoked","reason":"generation"}"#,
    ));
    open.slow_recheck_closes(SLOW_FRAME).await;
    // 応答を待った（tokio の時計の刻みは 1 ms）。
    let waited = started.elapsed();
    assert!(
        SLOW_ANSWER <= waited && waited < SLOW_ANSWER + Duration::from_secs(1),
        "{waited:?}"
    );
    assert_eq!(rig.reviews(), 1);
    assert_eq!(rig.auth.session_count(), 0);
}

/// 同じく、遅れて届いた確かめられない応答（④）でも閉じる（セッションは切らない。運用に知らせる）。
#[tokio::test]
async fn an_open_stream_waits_for_an_unverifiable_answer_after_the_recheck_timeout() {
    let (rig, mut open) = open_stream_with_a_due_review().await;
    rig.wire.set(Mode::Slow(SLOW_ANSWER, 502, "bad gateway"));
    open.slow_recheck_closes(SLOW_FRAME).await;
    assert_eq!(rig.alerts(), [review_alert(UnverifiableCause::Status(502))]);
    assert_eq!(rig.auth.session_count(), 1);
}

/// 発行元が答えない（③ 届かない）ときは、認証の層が待ち時間（既定の 10 秒）で結論を出し、流れは今までどおり
/// 最後の証明で開いたまま（止まっている間の上限まで）。
#[tokio::test]
async fn an_open_stream_stays_open_when_the_issuer_does_not_answer_in_time() {
    let (rig, mut open) = open_stream_with_a_due_review().await;
    let started = tokio::time::Instant::now();
    rig.wire.set(Mode::Hang);
    open.slow_recheck_keeps_open(2, SLOW_FRAME).await;
    // 認証の層が、待ち時間（既定の 10 秒）で「届かない」と結論を出した。
    let (waited, limit) = (started.elapsed(), Duration::from_secs(10));
    assert!(
        limit <= waited && waited < limit + Duration::from_secs(1),
        "{waited:?}"
    );
    assert_eq!(rig.reviews(), 1);
    assert!(rig.alerts().is_empty());
    assert_eq!(rig.auth.session_count(), 1);

    // 止まっている間の上限を過ぎたら、次の再確認で閉じる。
    rig.advance(24 * 60 * 60);
    open.slow_recheck_closes(SLOW_FRAME).await;
    assert_eq!(rig.auth.session_count(), 0);
}

/// 混んでいて見直しを出せない（`nonce` の表がいっぱい）ときも、認証の層の結論が無いので、認可の条件の
/// 無い流れを閉じる（③ と違って上限が無いので、開いたままにしない）。セッションは切らない。
#[tokio::test]
async fn an_open_stream_ends_when_its_review_cannot_be_sent() {
    use crate::sse::tests::{open_plant, Plant};
    let rig = Rig::start_with_one_nonce().await;
    let token = rig.login(false).await;
    let mut open = open_plant(&rig.auth, Plant::new(), &token).await;
    open.recheck_keeps_open(1).await;

    // 止まったままのログインが、1 つしか無い控えを持ち続ける。
    rig.advance(61);
    rig.wire.set(Mode::Hold(Arc::new(Notify::new())));
    let auth = rig.auth.clone();
    let login = tokio::spawn(async move {
        auth.login_rate_limited(Some(IP), "alice", PASSWORD, false)
            .await
    });
    while rig.pending_nonces() == 0 {
        tokio::task::yield_now().await;
    }
    open.recheck_closes().await;
    assert_eq!(rig.reviews(), 0);
    assert!(rig.alerts().is_empty());
    assert_eq!(rig.auth.session_count(), 1);
    login.abort();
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

// ---- 画面へ伝えること（段 B5a） ---------------------------------------------

fn json_of(text: &str) -> serde_json::Value {
    serde_json::from_str(text).unwrap_or_else(|_| panic!("not JSON: {text}"))
}

/// REST のログイン（`alice`・正しいパスワード）の状態と本文。
async fn post_login(rig: &Rig) -> (StatusCode, serde_json::Value) {
    let reply = call(
        &crate::auth_routes(rig.auth.clone()),
        Method::POST,
        "/api/auth/login",
        None,
        Some(&json!({ "username": "alice", "password": PASSWORD }).to_string()),
    )
    .await;
    (reply.status, json_of(&reply.text))
}

/// `GET /api/auth/identity` の状態と本文。
async fn get_identity(rig: &Rig, token: &str) -> (StatusCode, serde_json::Value) {
    let router = crate::auth_routes(rig.auth.clone());
    let reply = call(
        &router,
        Method::GET,
        "/api/auth/identity",
        Some(token),
        None,
    )
    .await;
    (reply.status, json_of(&reply.text))
}

/// ③ 届かない と ④ 確かめられない で、ログインの 503 の `kind` と文言が違う。本文は `kind` と固定の
/// 文言だけ（発行元の状態・理由・宛先は出さない）。
#[tokio::test]
async fn the_login_503_tells_unreachable_from_unverified() {
    let rig = Rig::start().await;

    rig.wire.set(Mode::Unreachable);
    let (status, body) = post_login(&rig).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(
        body,
        json!({
            "kind": "identity_unreachable",
            "message": crate::auth::LOGIN_IDENTITY_UNREACHABLE_MESSAGE,
        })
    );

    rig.wire.set(Mode::Fixed(502, "bad gateway", None));
    let (status, body) = post_login(&rig).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(
        body,
        json!({
            "kind": "identity_unverified",
            "message": crate::auth::LOGIN_IDENTITY_UNVERIFIED_MESSAGE,
        })
    );
    assert_ne!(
        crate::auth::LOGIN_IDENTITY_UNREACHABLE_MESSAGE,
        crate::auth::LOGIN_IDENTITY_UNVERIFIED_MESSAGE
    );

    // どちらも失敗に数えていない: 復旧すれば、そのまま通る。
    rig.wire.set(Mode::Through);
    let (status, body) = post_login(&rig).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["success"], true);
}

/// `nonce` の表がいっぱい（混んでいる）は ③ でも ④ でもない: 今までどおりの `Unavailable` と、
/// 自前のアカウントの 503 と同じ本文。
#[tokio::test]
async fn a_login_turned_away_because_the_joiner_is_busy_keeps_the_plain_503() {
    let rig = Rig::start_with_one_nonce().await;
    let release = Arc::new(Notify::new());
    rig.wire.set(Mode::Hold(release.clone()));
    let auth = rig.auth.clone();
    let held = tokio::spawn(async move {
        auth.login_rate_limited(Some(IP), "alice", PASSWORD, false)
            .await
    });
    while rig.wire.count(LOGIN_PATH) == 0 {
        tokio::task::yield_now().await;
    }
    assert!(matches!(
        rig.login_with(PASSWORD, false).await,
        LoginOutcome::Unavailable
    ));
    let (status, body) = post_login(&rig).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(
        body,
        json!({
            "kind": "other",
            "message": "アカウントの状態を確認できませんでした。もう一度お試しください。",
        })
    );
    release.notify_one();
    assert!(matches!(held.await.unwrap(), LoginOutcome::Success(_)));
}

/// ログイン済みのセッションの `identityLink`: ③ で最後の証明のまま通している間は `unreachable`
/// （最後に確かめてからの秒数つき）、確かめられた応答で `verified` に戻る。
#[tokio::test]
async fn the_identity_tells_a_session_passing_on_its_last_assertion() {
    let rig = Rig::start().await;
    let token = rig.login(false).await;

    let (status, body) = get_identity(&rig, &token).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["id"], "alice");
    assert_eq!(body["kind"], "account");
    assert_eq!(
        body["identityLink"],
        json!({ "state": "verified", "verifiedSecondsAgo": 0 })
    );
    assert_eq!(
        rig.auth.identity_link(&token),
        Some(IdentityLink {
            state: IdentityLinkState::Verified,
            verified_seconds_ago: 0,
        })
    );

    // 見直しの時期の前は、発行元が止まっていても分からない（まだ試みていない）。
    rig.wire.set(Mode::Unreachable);
    rig.advance(30);
    let (_, body) = get_identity(&rig, &token).await;
    assert_eq!(
        body["identityLink"],
        json!({ "state": "verified", "verifiedSecondsAgo": 30 })
    );
    assert_eq!(rig.reviews(), 0);

    // ③ 見直しが届かなかった: 最後の証明のまま通し、`unreachable` を立てる。
    rig.advance(31);
    let (status, body) = get_identity(&rig, &token).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["id"], "alice");
    assert_eq!(
        body["identityLink"],
        json!({ "state": "unreachable", "verifiedSecondsAgo": 61 })
    );
    assert_eq!(rig.reviews(), 1);
    // 次の試みまでの間（10 秒）の中の要求も、立ったまま（発行元へは出さない）。
    rig.advance(5);
    let (_, body) = get_identity(&rig, &token).await;
    assert_eq!(
        body["identityLink"],
        json!({ "state": "unreachable", "verifiedSecondsAgo": 66 })
    );
    assert_eq!(rig.reviews(), 1);

    // 確かめられた応答で戻る。
    rig.advance(10);
    rig.wire.set(Mode::Through);
    let (status, body) = get_identity(&rig, &token).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body["identityLink"],
        json!({ "state": "verified", "verifiedSecondsAgo": 0 })
    );
    assert_eq!(rig.reviews(), 2);
    assert!(rig.alerts().is_empty());

    // 切れたセッション・知らないトークンには無い。
    rig.auth.logout(&token);
    assert_eq!(rig.auth.identity_link(&token), None);
    let (status, body) = get_identity(&rig, &token).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.is_null());
}

/// 下流の Tauri コマンドが呼ぶ公開 API で、最初の切断と復旧がそれぞれ同じ照合に映る。
#[tokio::test]
async fn linked_session_reports_first_outage_and_recovered_permissions() {
    let rig = Rig::start().await;
    rig.grant_read().await;
    let token = rig.login(false).await;
    rig.revoke_read().await;
    let read = PermissionKey::parse(READ).unwrap();

    for (mode, elapsed, expected_link, can_read) in [
        (Mode::Through, 0, IdentityLinkState::Verified, true),
        (Mode::Unreachable, 61, IdentityLinkState::Unreachable, true),
        (Mode::Through, 11, IdentityLinkState::Verified, false),
    ] {
        rig.wire.set(mode);
        rig.advance(elapsed);
        let (_, permissions, link): crate::identity::LinkedSession = rig
            .auth
            .authenticate_external_with_link(&token)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert_eq!(permissions.has(&read), can_read);
        assert_eq!(link.unwrap().state, expected_link);
    }
}

/// `GET /api/auth/identity` の 1 つの 200 の `permissions` と `identityLink` は、同じ時点の記録の値。
/// 照合が返ってから応答を組み立てるまでの間に、別の要求が復旧と権限の縮小を反映しても、古い権限に
/// 新しい `verified` は混ざらない（混ざると、古い権限のまま「届かない」の帯が消える）。
///
/// 照合の 3 つの経路（今の束ねのまま通す・自分の見直しが ③ で終わる・ほかの要求の見直しを待つ）の
/// それぞれで、差し込みを決定的に作って確かめる。
#[tokio::test]
async fn the_identity_never_mixes_old_permissions_with_a_recovered_link() {
    let read_and_unreachable = |body: &serde_json::Value, seconds: u64| {
        assert_eq!(body["permissions"], json!([READ]), "{body}");
        assert_eq!(
            body["identityLink"],
            json!({ "state": "unreachable", "verifiedSecondsAgo": seconds }),
            "{body}"
        );
    };
    // 復旧の後の要求は、縮んだ権限と `verified` の組。
    let recovered = |body: &serde_json::Value| {
        assert_eq!(body["permissions"], json!([]), "{body}");
        assert_eq!(
            body["identityLink"],
            json!({ "state": "verified", "verifiedSecondsAgo": 0 }),
            "{body}"
        );
    };
    // `scada.read` を持ってログインし、その後、発行元で外す（参加の側は次の見直しまで知らない）。
    let start = || async {
        let rig = Rig::start().await;
        rig.grant_read().await;
        let token = rig.login(false).await;
        rig.revoke_read().await;
        rig.advance(61);
        (rig, token)
    };

    // 1. 今の束ねのまま通す経路（③ の後、次の試みまでの間の中）。
    let (rig, token) = start().await;
    rig.wire.set(Mode::Unreachable);
    let (_, body) = get_identity(&rig, &token).await;
    read_and_unreachable(&body, 61);
    rig.advance(5);
    rig.recover_right_after_the_next_identity_check(&token);
    let (status, body) = get_identity(&rig, &token).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(rig.reviews(), 2, "the interleaved request recovered");
    read_and_unreachable(&body, 66);
    let (_, body) = get_identity(&rig, &token).await;
    recovered(&body);

    // 2. 自分の見直しが ③ で終わる経路。
    let (rig, token) = start().await;
    rig.wire.set(Mode::Unreachable);
    rig.recover_right_after_the_next_identity_check(&token);
    let (status, body) = get_identity(&rig, &token).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(rig.reviews(), 2, "the interleaved request recovered");
    read_and_unreachable(&body, 61);
    let (_, body) = get_identity(&rig, &token).await;
    recovered(&body);

    // 3. ほかの要求の見直し（③ で終わる）を待つ経路。
    let (rig, token) = start().await;
    let release = Arc::new(Notify::new());
    rig.wire.set(Mode::HoldUnreachable(release.clone()));
    let leader = rig.spawn_check(&token);
    while rig.reviews() == 0 {
        tokio::task::yield_now().await;
    }
    rig.recover_right_after_the_next_identity_check(&token);
    let waiter = {
        let (auth, token) = (rig.auth.clone(), token.clone());
        tokio::spawn(async move {
            let router = crate::auth_routes(auth);
            let reply = call(
                &router,
                Method::GET,
                "/api/auth/identity",
                Some(&token),
                None,
            )
            .await;
            (reply.status, json_of(&reply.text))
        })
    };
    for _ in 0..50 {
        tokio::task::yield_now().await;
    }
    assert!(!waiter.is_finished(), "the identity waits for the review");
    assert_eq!(rig.reviews(), 1, "one review is shared");
    release.notify_one();
    assert!(has_read(leader.await.unwrap()));
    let (status, body) = waiter.await.unwrap();
    assert_eq!(status, StatusCode::OK);
    assert_eq!(rig.reviews(), 2, "the interleaved request recovered");
    read_and_unreachable(&body, 61);
    let (_, body) = get_identity(&rig, &token).await;
    recovered(&body);
    assert!(rig.alerts().is_empty());
}

/// ④ 見直しを確かめられないセッションの `GET /api/auth/identity` は、503 と `kind` =
/// `identity_unverified`（200 にも 401 にもしない。証明・理由は出さない）。③ の印は ④ では変わらず、
/// 確かめられた応答で戻る。
#[tokio::test]
async fn the_identity_of_a_session_whose_review_cannot_be_verified_is_a_503_of_its_own() {
    let rig = Rig::start().await;
    let token = rig.login(false).await;
    rig.advance(61);
    rig.wire.set(Mode::Fixed(502, "bad gateway", None));
    let (status, body) = get_identity(&rig, &token).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(
        body,
        json!({
            "kind": "identity_unverified",
            "message": crate::auth::SESSION_IDENTITY_UNVERIFIED_MESSAGE,
        })
    );
    assert_eq!(
        rig.alerts(),
        vec![review_alert(UnverifiableCause::Status(502))]
    );
    // セッションは切れていない。④ は見直しの状態を変えない（`verified` のまま、時刻も進まない）。
    assert_eq!(
        rig.auth.identity_link(&token),
        Some(IdentityLink {
            state: IdentityLinkState::Verified,
            verified_seconds_ago: 61,
        })
    );
    rig.wire.set(Mode::Through);
    let (status, body) = get_identity(&rig, &token).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body["identityLink"],
        json!({ "state": "verified", "verifiedSecondsAgo": 0 })
    );
}

/// 利用者の管理先は、設定したときだけ `GET /api/auth/status` に出る。出るのは設定した表示名と URL
/// だけで、`iss`・`aud`・資格は出ない。アプリの欄（`AuthStatusExtras`）と `grants` は今までどおり。
#[tokio::test]
async fn the_status_names_where_users_are_managed_only_when_configured() {
    let registry = || Arc::new(crate::grant::GrantRegistry::new());
    let status = |router: axum::Router| async move {
        let reply = call(&router, Method::GET, "/api/auth/status", None, None).await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.text);
        reply.text
    };

    // 設定していない参加のアプリ: キーを出さない。
    let rig = Rig::start().await;
    assert_eq!(rig.role.user_management(), None);
    assert!(rig.role.status_extras().is_empty());
    let router = crate::identity::joiner_auth_status_router(&rig.role, registry(), None);
    assert_eq!(json_of(&status(router).await), json!({ "grants": {} }));
    // アプリの欄に同じ名前のキーがあっても、未設定なら出さない（予約したキー。ほかの欄はそのまま）。
    let squatting = || -> crate::routes::AuthStatusExtras {
        Arc::new(|| {
            let mut extras = serde_json::Map::new();
            extras.insert("tenant".to_owned(), json!("east"));
            extras.insert(
                "userManagement".to_owned(),
                json!({ "name": "app", "url": "https://app.example.test/" }),
            );
            extras
        })
    };
    let router =
        crate::identity::joiner_auth_status_router(&rig.role, registry(), Some(squatting()));
    assert_eq!(
        json_of(&status(router).await),
        json!({ "grants": {}, "tenant": "east" })
    );
    let mut own = squatting()();
    rig.role.fill_status_extras(&mut own);
    assert_eq!(serde_json::Value::Object(own), json!({ "tenant": "east" }));

    // 表示名と URL を設定した参加のアプリ。
    let management = UserManagement::new(" 番頭ハブ ")
        .unwrap()
        .with_url("https://hub.example.test/users")
        .unwrap();
    let rig = Rig::start_tuned(Bench::start().await, RateLimitPolicy::default(), |config| {
        config.user_management = Some(management);
    })
    .await;
    // 設定ありでも、アプリの欄の同じ名前のキーは出ない（設定した管理先だけ）。
    let router =
        crate::identity::joiner_auth_status_router(&rig.role, registry(), Some(squatting()));
    let text = status(router).await;
    assert_eq!(
        json_of(&text),
        json!({
            "grants": {},
            "tenant": "east",
            "userManagement": {
                "name": "番頭ハブ",
                "url": "https://hub.example.test/users",
            },
        })
    );
    let secret = rig.wire.secret.lock().unwrap().clone();
    for hidden in [
        SCADA,
        secret.as_str(),
        rig.role.shared.iss.as_str(),
        "bis1_",
    ] {
        assert!(!text.contains(hidden), "{hidden} leaked into {text}");
    }

    // 表示名だけ: `url` のキーは出さない。
    let rig = Rig::start_tuned(Bench::start().await, RateLimitPolicy::default(), |config| {
        config.user_management = Some(UserManagement::new("番頭ハブ").unwrap());
    })
    .await;
    // アプリの欄の同じ名前のキーの `url` も混ざらない（欄ごと入れ替える）。
    let router =
        crate::identity::joiner_auth_status_router(&rig.role, registry(), Some(squatting()));
    assert_eq!(
        json_of(&status(router).await),
        json!({
            "grants": {},
            "tenant": "east",
            "userManagement": { "name": "番頭ハブ" },
        })
    );
}

/// 管理先に入れられるのは、人に見せる表示名と、人がブラウザで開く `http(s)` の URL だけ
/// （資格つきの URL・ほかのスキーム・制御文字は断る）。
#[test]
fn user_management_takes_only_a_display_name_and_a_plain_http_url() {
    for name in ["", "   ", "a\nb", &"あ".repeat(101)] {
        assert_eq!(UserManagement::new(name), Err(UserManagementError::Name));
    }
    let hub = UserManagement::new("あ".repeat(100)).unwrap();
    assert_eq!(hub.url(), None);
    for url in [
        "hub.example.test",
        "javascript:alert(1)",
        "file:///etc/passwd",
        "ftp://hub.example.test/",
        "https://",
        "https:///users",
        "https://user:pass@hub.example.test/",
        "https://bis1_secret@hub.example.test/",
        "https://hub.example.test\\@evil.example.test/",
        "https://hub.example.test/a b",
        "https://hub.example.test/\n",
        "HTTPS://hub.example.test/",
    ] {
        assert_eq!(
            hub.clone().with_url(url),
            Err(UserManagementError::Url),
            "{url}"
        );
    }
    let long = format!("https://hub.example.test/{}", "a".repeat(2048));
    assert_eq!(hub.clone().with_url(long), Err(UserManagementError::Url));
    for url in [
        "https://hub.example.test",
        "http://192.0.2.1:8443/users?tab=1#top",
        "https://hub.example.test/users/@me",
    ] {
        assert_eq!(hub.clone().with_url(url).unwrap().url(), Some(url));
    }
}

// --- UI 設定の持ち主（段 B6d）----------------------------------------------------------------

/// 参加のアプリの UI 設定: `users` の無い DB に、参加の組の `ui_settings` だけを持つ。
/// DDL は、アプリの `migrations-joiner-sqlite/0003_ui_settings.sql` と**同じに保つ**（本物の
/// migration に対する試験は、アプリの `joiner_set_tests`）。
async fn joiner_ui_settings() -> (
    banto_admin_services::settings::SettingsService,
    banto_storage::Db,
) {
    let db = banto_storage::Db::connect_sqlite_memory()
        .await
        .expect("connect");
    sqlx::query(
        "CREATE TABLE ui_settings (
            owner       TEXT NOT NULL,
            key         TEXT NOT NULL,
            value       TEXT NOT NULL,
            revision    TEXT NOT NULL,
            account_uid TEXT,
            updated_at  TEXT NOT NULL DEFAULT (datetime('now')),
            PRIMARY KEY (owner, key),
            CONSTRAINT ui_settings_owner_matches_account CHECK (
                (account_uid IS NULL AND owner NOT LIKE 'sub:%' AND owner NOT LIKE 'acct:%')
                OR (account_uid IS NOT NULL AND owner = 'sub:' || account_uid)
            )
        )",
    )
    .execute(db.as_sqlite().expect("sqlite handle"))
    .await
    .expect("create ui_settings");
    (
        banto_admin_services::settings::SettingsService::new(db.clone()),
        db,
    )
}

/// `ui_settings` の全部の行 `(owner, key, value, account_uid)`。
async fn ui_rows(db: &banto_storage::Db) -> Vec<(String, String, String, Option<String>)> {
    sqlx::query_as("SELECT owner, key, value, account_uid FROM ui_settings ORDER BY owner, key")
        .fetch_all(db.as_sqlite().expect("sqlite handle"))
        .await
        .expect("read ui_settings")
}

fn revision_of(reply: &crate::identity::tests::Reply) -> String {
    let body: serde_json::Value = serde_json::from_str(&reply.text).expect("JSON");
    body["revision"].as_str().expect("a revision").to_string()
}

/// 参加のセッションの UI 設定の持ち主は、証明の `sub`（`sub:<account_uid>`）。別の人の `sub` は別の
/// 持ち主で、読めず、上書きも削除もできない。grant のセッションは参加でも `grant:<kind>`。口の規則は
/// 自前のアプリと同じ: `require_auth` だけ（セッションが無ければ 401）で、監査の行は書かない。
#[tokio::test]
async fn a_joining_session_s_ui_settings_belong_to_its_sub() {
    let rig = Rig::start().await;
    rig.hub
        .role
        .users()
        .create_user("bob", PASSWORD, "bob", Role::Viewer)
        .await
        .expect("create bob at the issuer");
    let (settings, db) = joiner_ui_settings().await;
    let app = crate::routes::ui_settings_router(settings, rig.auth.clone());
    let path = "/api/ui-settings/dock.layout";

    let alice = rig.login(false).await;
    let bob = match rig
        .auth
        .login_rate_limited(Some(IP), "bob", PASSWORD, false)
        .await
    {
        LoginOutcome::Success(token) => token,
        other => panic!("login failed: {other:?}"),
    };
    let alice_uid = rig.alice_uid().await;
    let bob_uid = rig
        .pass(&bob)
        .await
        .0
        .identity
        .account_id
        .expect("bob's sub");
    assert_ne!(alice_uid, bob_uid);
    let audited = rig.audit_rows().await.len();

    // セッションが無ければ 401（読み・書き・削除とも）。何も書かれない。
    for method in [Method::GET, Method::PUT, Method::DELETE] {
        let body = (method == Method::PUT).then_some(r#"{"value":"anonymous"}"#);
        let refused = call(&app, method, path, None, body).await;
        assert_eq!(refused.status, StatusCode::UNAUTHORIZED);
    }
    assert!(ui_rows(&db).await.is_empty());

    // alice が書く: 行の持ち主は `sub:<alice の account_uid>` で、`account_uid` の列も同じ。
    let put = call(
        &app,
        Method::PUT,
        path,
        Some(&alice),
        Some(r#"{"value":"left"}"#),
    )
    .await;
    assert_eq!(put.status, StatusCode::OK, "{}", put.text);
    let alice_revision = revision_of(&put);
    assert_eq!(
        ui_rows(&db).await,
        vec![(
            format!("sub:{alice_uid}"),
            "dock.layout".to_string(),
            "left".to_string(),
            Some(alice_uid.clone()),
        )]
    );
    let read = call(&app, Method::GET, path, Some(&alice), None).await;
    assert_eq!(read.status, StatusCode::OK);
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&read.text).unwrap(),
        json!({ "value": "left", "revision": alice_revision })
    );

    // bob には見えない。alice の revision では上書きも削除もできない（自分の行が無いので 409）。
    let read = call(&app, Method::GET, path, Some(&bob), None).await;
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&read.text).unwrap(),
        json!({ "value": null, "revision": "0" })
    );
    let stolen = json!({ "value": "stolen", "ifRevision": alice_revision }).to_string();
    let refused = call(&app, Method::PUT, path, Some(&bob), Some(&stolen)).await;
    assert_eq!(refused.status, StatusCode::CONFLICT);
    let refused = call(
        &app,
        Method::DELETE,
        &format!("{path}?ifRevision={alice_revision}"),
        Some(&bob),
        None,
    )
    .await;
    assert_eq!(refused.status, StatusCode::CONFLICT);
    let deleted = call(&app, Method::DELETE, path, Some(&bob), None).await;
    assert_eq!(deleted.status, StatusCode::OK);
    // bob の書き込みは bob の行になる。
    let put = call(
        &app,
        Method::PUT,
        path,
        Some(&bob),
        Some(r#"{"value":"right"}"#),
    )
    .await;
    assert_eq!(put.status, StatusCode::OK, "{}", put.text);

    // grant のセッションは、参加の状態でも種類が持ち主（`sub:` にも、人の行にもならない）。
    let spec = crate::grant::GrantSpec::new(
        crate::grant::GrantKind::public_viewer(),
        Identity {
            id: crate::grant::PUBLIC_VIEWER_ID.to_string(),
            name: crate::grant::PUBLIC_VIEWER_ID.to_string(),
            role: "viewer".to_string(),
            // grant の identity が何を持っていても、人の持ち主にはしない。
            account_id: Some(alice_uid.clone()),
        },
        Arc::new(|| Box::pin(async { Ok(true) })),
    );
    let grant = rig
        .auth
        .issue_grant_token(&spec, rig.auth.grant_generation(&spec.kind))
        .expect("a grant session");
    let read = call(&app, Method::GET, path, Some(&grant), None).await;
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&read.text).unwrap(),
        json!({ "value": null, "revision": "0" })
    );
    let put = call(
        &app,
        Method::PUT,
        path,
        Some(&grant),
        Some(r#"{"value":"kiosk"}"#),
    )
    .await;
    assert_eq!(put.status, StatusCode::OK, "{}", put.text);

    let grant_owner = format!("grant:{}", spec.kind.as_str());
    let mut expected = vec![
        (grant_owner, "kiosk".to_string(), None),
        (
            format!("sub:{alice_uid}"),
            "left".to_string(),
            Some(alice_uid.clone()),
        ),
        (
            format!("sub:{bob_uid}"),
            "right".to_string(),
            Some(bob_uid.clone()),
        ),
    ];
    expected.sort();
    let rows: Vec<_> = ui_rows(&db)
        .await
        .into_iter()
        .map(|(owner, _, value, uid)| (owner, value, uid))
        .collect();
    assert_eq!(rows, expected);
    // alice の値と revision はそのまま。
    let read = call(&app, Method::GET, path, Some(&alice), None).await;
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&read.text).unwrap(),
        json!({ "value": "left", "revision": alice_revision })
    );
    // UI 設定の読み書きは監査しない（自前のアプリと同じ）。
    assert_eq!(rig.audit_rows().await.len(), audited);
}

/// 持ち主は、通した状態（参加か）とセッションの種類から決める。参加の状態では `sub` だけが人の
/// 持ち主で、`sub` の無い・空のアカウントのセッションは断る（名前にも、共有の持ち主にも落とさない）。
/// `users.id`（stamp）が付いていても `acct:` にはしない。
#[tokio::test]
async fn a_joining_session_without_a_sub_owns_no_ui_settings() {
    let rig = Rig::start().await;
    let token = rig.login(false).await;
    let (session, _) = rig.pass(&token).await;
    let alice_uid = rig.alice_uid().await;
    let owner =
        |session: &AuthenticatedSession| crate::routes::ui_settings_owner_of(&rig.auth, session);
    assert_eq!(
        owner(&session).unwrap(),
        banto_admin_services::ui_settings::UiSettingsOwner::Subject(alice_uid.clone())
    );

    for account_id in [None, Some(String::new())] {
        let mut nobody = session.clone();
        nobody.identity.account_id = account_id.clone();
        let refused = owner(&nobody);
        assert!(
            matches!(refused, Err(BantoError::Unauthorized)),
            "accountId {account_id:?}: got {refused:?}"
        );
    }

    // stamp があっても、参加の状態では `acct:<users.id>` にしない（`sub` が無ければ断る）。
    let mut stamped = session.clone();
    stamped.stamp = Some(SessionStamp {
        account_id: 7,
        auth_epoch: 0,
    });
    assert_eq!(
        owner(&stamped).unwrap(),
        banto_admin_services::ui_settings::UiSettingsOwner::Subject(alice_uid)
    );
    stamped.identity.account_id = None;
    assert!(matches!(owner(&stamped), Err(BantoError::Unauthorized)));
}

// --- 設定の下書きの編集者（段 B6d の続き）-------------------------------------------------------

/// 参加のアプリの設定の下書きの口（`/api/config/*`）。表は `routes::config_drafts` の試験と同じ写し
/// （`verify:architecture` の `config-drafts-ddl-copies` が本物と突き合わせる）。role の下限は viewer
/// （`alice`・`bob` は viewer。下限は編集者の決め方と関係が無い）。
async fn joiner_config_drafts(rig: &Rig) -> crate::routes::config_drafts_tests::Bench {
    use crate::routes::{ConfigDraftsAccess, ConfigDraftsGate};
    let viewer = || ConfigDraftsGate::Role(Role::Viewer);
    crate::routes::config_drafts_tests::bench_on(
        rig.auth.clone(),
        ConfigDraftsAccess {
            read: viewer(),
            edit: viewer(),
            publish: viewer(),
            unlock: viewer(),
        },
        json!({ "limit": 1 }),
        &[],
    )
    .await
}

/// `config_locks` の行 `(holder, holder_name)`。
async fn lock_rows(db: &banto_storage::Db) -> Vec<(String, String)> {
    sqlx::query_as("SELECT holder, holder_name FROM config_locks ORDER BY target")
        .fetch_all(db.as_sqlite().expect("sqlite handle"))
        .await
        .expect("read config_locks")
}

/// 設定の下書きの監査の行 `(action, actor_username, actor_id, actor_kind, actor_uid, origin, result, detail)`。
type ConfigAuditRow = (
    String,
    Option<String>,
    Option<i64>,
    Option<String>,
    Option<String>,
    String,
    String,
    Option<String>,
);

async fn config_audit_rows(db: &banto_storage::Db) -> Vec<ConfigAuditRow> {
    sqlx::query_as(
        "SELECT action, actor_username, actor_id, actor_kind, actor_uid, origin, result, detail
         FROM audit_log WHERE resource = 'config' ORDER BY id",
    )
    .fetch_all(db.as_sqlite().expect("sqlite handle"))
    .await
    .expect("read audit_log")
}

/// 参加のセッションは、設定の下書きを証明の `sub`（`sub:<account_uid>`）で編集する。ロック・競合・
/// 監査は自前のアプリと同じ規則: 別の人の `sub` はロックを取れず、下書きを書けず、ロックを返せない。
/// 競合の本文は持ち主を表示名だけで示す（`sub` を出さない）。監査の行は参加のセッションの主体
/// （`actor_uid` ＝ `sub`、`actor_id` は無い）で、ロックの解除の detail は保存されている持ち主。
/// grant のセッションは参加でも `grant:<kind>`。
#[tokio::test]
async fn a_joining_session_edits_config_drafts_as_its_sub() {
    use crate::routes::config_drafts_tests::BASE;
    let rig = Rig::start().await;
    rig.hub
        .role
        .users()
        .create_user("bob", PASSWORD, "bob", Role::Viewer)
        .await
        .expect("create bob at the issuer");
    let b = joiner_config_drafts(&rig).await;
    let alice = rig.login(false).await;
    let bob = match rig
        .auth
        .login_rate_limited(Some(IP), "bob", PASSWORD, false)
        .await
    {
        LoginOutcome::Success(token) => token,
        other => panic!("login failed: {other:?}"),
    };
    let alice_uid = rig.alice_uid().await;
    let bob_uid = rig
        .pass(&bob)
        .await
        .0
        .identity
        .account_id
        .expect("bob's sub");
    assert_ne!(alice_uid, bob_uid);

    // セッションが無ければ 401。何も書かれない。
    let (status, ..) = b.call(None, "POST", &format!("{BASE}/lock"), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(lock_rows(&b.db).await.is_empty());

    // alice がロックを取り、下書きを書く: 持ち主は `sub:<alice の account_uid>`、見える名前は `alice`。
    let (lease, revision) = b.start_draft(&alice, json!({ "limit": 2 })).await;
    assert_eq!(
        lock_rows(&b.db).await,
        vec![(format!("sub:{alice_uid}"), "alice".to_string())]
    );
    assert_eq!(b.ok(&alice, "GET", BASE, None).await["lockIsMine"], true);

    // bob は別の人: ロックは自分のものではなく、取れず、下書きを書けず、捨てられず、延長も返却もできない。
    let seen = b.ok(&bob, "GET", BASE, None).await;
    assert_eq!(seen["lockIsMine"], false);
    assert_eq!(seen["lock"]["holderName"], "alice");
    let held = b
        .conflict(&bob, "POST", &format!("{BASE}/lock"), None, "lock_held")
        .await;
    assert_eq!(held["current"]["lock"]["holderName"], "alice");
    assert!(!held.to_string().contains(&alice_uid), "{held}");
    b.conflict(
        &bob,
        "PUT",
        &format!("{BASE}/draft"),
        Some(json!({ "value": { "limit": 9 }, "ifRevision": revision })),
        "lock_required",
    )
    .await;
    b.conflict(
        &bob,
        "DELETE",
        &format!("{BASE}/draft?ifRevision={revision}"),
        None,
        "lock_required",
    )
    .await;
    b.conflict(
        &bob,
        "PUT",
        &format!("{BASE}/lock"),
        Some(json!({ "lease": lease })),
        "lock_required",
    )
    .await;
    let (status, ..) = b
        .call(
            Some(&bob),
            "DELETE",
            &format!("{BASE}/lock?lease={lease}"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(
        lock_rows(&b.db).await,
        vec![(format!("sub:{alice_uid}"), "alice".to_string())]
    );
    assert_eq!(b.ok(&alice, "GET", BASE, None).await["lockIsMine"], true);
    assert!(config_audit_rows(&b.db).await.is_empty());

    // grant のセッションは、参加の状態でも種類が持ち主（identity が alice の `sub` を持っていても、
    // alice のロックの持ち主にはならない）。
    let spec = crate::grant::GrantSpec::new(
        crate::grant::GrantKind::public_viewer(),
        Identity {
            id: crate::grant::PUBLIC_VIEWER_ID.to_string(),
            name: crate::grant::PUBLIC_VIEWER_ID.to_string(),
            role: "viewer".to_string(),
            account_id: Some(alice_uid.clone()),
        },
        Arc::new(|| Box::pin(async { Ok(true) })),
    );
    let grant = rig
        .auth
        .issue_grant_token(&spec, rig.auth.grant_generation(&spec.kind))
        .expect("a grant session");
    assert_eq!(b.ok(&grant, "GET", BASE, None).await["lockIsMine"], false);
    b.conflict(&grant, "POST", &format!("{BASE}/lock"), None, "lock_held")
        .await;

    // alice が反映する: 監査の主体は参加のセッションのもの（`actor_uid` ＝ `sub`。`actor_id` は無い）。
    let published = b.publish(&alice, &revision).await;
    assert_eq!(published["version"], 1);
    let rows = config_audit_rows(&b.db).await;
    assert_eq!(rows.len(), 1, "{rows:?}");
    let (action, username, id, kind, uid, origin, result, _) = rows[0].clone();
    assert_eq!(
        (action.as_str(), origin.as_str(), result.as_str()),
        ("publish", "rest", "ok")
    );
    assert_eq!(username.as_deref(), Some("alice"));
    assert_eq!((id, kind.as_deref()), (None, Some("account")));
    assert_eq!(uid.as_deref(), Some(alice_uid.as_str()));

    // alice がロックを取り直し、bob が外す: 監査の detail は保存されている持ち主（`sub:<alice>`）で、
    // 行の主体は bob。そのあと bob が取ったロックは `sub:<bob>`。
    let again = b.ok(&alice, "POST", &format!("{BASE}/lock"), None).await;
    let (status, ..) = b
        .call(
            Some(&bob),
            "POST",
            &format!("{BASE}/unlock"),
            Some(json!({ "ifLease": again["lease"] })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let rows = config_audit_rows(&b.db).await;
    assert_eq!(rows.len(), 2, "{rows:?}");
    let (action, username, id, _, uid, _, result, detail) = rows[1].clone();
    assert_eq!((action.as_str(), result.as_str()), ("unlock", "ok"));
    assert_eq!((username.as_deref(), id), (Some("bob"), None));
    assert_eq!(uid.as_deref(), Some(bob_uid.as_str()));
    assert_eq!(
        json_of(&detail.expect("a detail")),
        json!({ "holder": format!("sub:{alice_uid}"), "holderName": "alice" })
    );
    b.ok(&bob, "POST", &format!("{BASE}/lock"), None).await;
    assert_eq!(
        lock_rows(&b.db).await,
        vec![(format!("sub:{bob_uid}"), "bob".to_string())]
    );
    assert_eq!(b.ok(&alice, "GET", BASE, None).await["lockIsMine"], false);
}

/// 編集者は、UI 設定の持ち主と同じ判定で決める: 参加の状態では `sub` だけが人で、`sub` の無い・空の
/// アカウントのセッションは断る（名前にも、共有の持ち主にも落とさない）。`users.id`（stamp）が
/// 付いていても `acct:` にはしない。
#[tokio::test]
async fn a_joining_session_without_a_sub_edits_no_config_draft() {
    let rig = Rig::start().await;
    let token = rig.login(false).await;
    let (session, _) = rig.pass(&token).await;
    let alice_uid = rig.alice_uid().await;
    let editor =
        |session: &AuthenticatedSession| crate::routes::config_editor_of(&rig.auth, session);
    let alice = banto_admin_services::config_drafts::ConfigEditor {
        holder: format!("sub:{alice_uid}"),
        name: "alice".to_string(),
    };
    assert_eq!(editor(&session).unwrap(), alice);

    for account_id in [None, Some(String::new())] {
        let mut nobody = session.clone();
        nobody.identity.account_id = account_id.clone();
        let refused = editor(&nobody);
        assert!(
            matches!(refused, Err(BantoError::Unauthorized)),
            "accountId {account_id:?}: got {refused:?}"
        );
    }

    let mut stamped = session.clone();
    stamped.stamp = Some(SessionStamp {
        account_id: 7,
        auth_epoch: 0,
    });
    assert_eq!(editor(&stamped).unwrap(), alice);
    stamped.identity.account_id = None;
    assert!(matches!(editor(&stamped), Err(BantoError::Unauthorized)));
}

/// The switch-to-login save uses a fresh issuer exchange on every attempt.
/// A reachable issuer and a valid password alone cannot change the mode.
#[tokio::test]
async fn require_login_saves_only_after_a_fresh_login_with_local_admin_authority() {
    let rig = Rig::start().await;
    let db = banto_storage::Db::connect_sqlite_memory().await.unwrap();
    sqlx::query("CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL)")
        .execute(db.as_sqlite().unwrap())
        .await
        .unwrap();
    let settings = SettingsService::new(db).without_local_accounts();
    let config = AuthSettings::default();
    settings
        .set_auth_config(&AuthSettings {
            disabled: true,
            ..config.clone()
        })
        .await
        .unwrap();
    let read = PermissionKey::parse(READ).unwrap();
    let probe = rig.role.admin_login_probe(vec![read.clone()], "tauri");
    let save =
        |username| probe.require_login(&settings, &config, None, Some(IP), username, PASSWORD);

    assert!(matches!(
        probe
            .require_login(&settings, &config, None, Some(IP), "boss", "incorrect")
            .await,
        Err(BantoError::Unauthorized)
    ));
    rig.grant_read().await;
    assert!(matches!(save("alice").await, Err(BantoError::Forbidden)));
    assert!(settings.auth_config().await.unwrap().disabled);

    // The issuer's administrator also needs this app's permission.
    assert!(matches!(save("boss").await, Err(BantoError::Forbidden)));
    assert!(settings.auth_config().await.unwrap().disabled);
    let users = rig.hub.role.users();
    let boss = users.get_by_username("boss").await.unwrap().unwrap();
    let issuer = rig.hub.role.issuer();
    let catalog = issuer
        .permission_catalog_with_apps(&PermissionCatalog::empty())
        .await
        .unwrap();
    users
        .clone()
        .with_permission_catalog(catalog)
        .set_permissions(boss.id, &[read], None, "boss")
        .await
        .unwrap();

    *rig.wire.mode.lock().unwrap() = Mode::Unreachable;
    assert!(matches!(save("boss").await, Err(BantoError::Other(_))));
    assert!(settings.auth_config().await.unwrap().disabled);
    *rig.wire.mode.lock().unwrap() = Mode::Through;
    // Cancel after the private token was issued and before the save. Its
    // session and the in-flight switch must both disappear.
    let (entered, wait) = tokio::sync::oneshot::channel();
    set_after_linked_check(Box::pin(async move {
        entered.send(()).unwrap();
        std::future::pending::<()>().await;
    }));
    tokio::select! {
        _ = wait => {}
        result = save("boss") => panic!("save finished before cancellation: {result:?}"),
    }
    assert_eq!(probe.auth.session_count(), 0);
    assert!(settings.auth_config().await.unwrap().disabled);
    save("boss").await.unwrap();
    assert!(!settings.auth_config().await.unwrap().disabled);
    assert_eq!(probe.auth.session_count(), 0);
    let rows = rig.audit_rows().await;
    assert!(rows.iter().any(|row| row.action == "login_failed"));
    assert!(rows.iter().any(|row| row.action == "login"));
    assert!(rows.iter().all(|row| row.origin == "tauri"));
    assert_eq!(rig.auth.session_count(), 0);
}
