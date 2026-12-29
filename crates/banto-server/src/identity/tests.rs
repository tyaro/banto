//! 発行元の REST の口の試験（ADR-0042 段 B2b）。サービスの中身（証明の欄・鍵・上限の規則）は
//! `banto-admin-services` の `identity/tests.rs` が見ている。ここはサービスを本物（SQLite `:memory:`）で
//! 動かし、配線だけを見る: 資格の運び方・応答の形・断り方・管理の口の床と監査・名前の規則の配線。
//!
//! 表は、アプリの migration の写し（要る列だけ）と、原本の `identity::SQLITE_SCHEMA`。

use std::time::Duration;

use axum::body::Body;
use axum::http::{Method, Request};
use banto_admin_services::identity::{
    IssuerSecrets, IssuerThrottlePolicy, MemoryIssuerKeyStore, SQLITE_SCHEMA,
};
use banto_identity::KeyList;
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;

use super::*;
use crate::routes::{user_auth_state, users_router};

pub(crate) const PASSWORD: &str = "correct horse battery";
const IP: &str = "192.0.2.10";
const OTHER_IP: &str = "192.0.2.11";
const NONCE: &str = "000102030405060708090a0b0c0d0e0f";
/// 見直しの要求に付ける、別の使い捨ての値。
const REVIEW_NONCE: &str = "f0f1f2f3f4f5f6f7f8f9fafbfcfdfeff";
const HUB: &str = "hub:00112233aabbccdd";
pub(crate) const SCADA: &str = "scada:00112233aabbccdd";

const BASE: &[&str] = &[
    "CREATE TABLE users (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        username TEXT NOT NULL UNIQUE,
        password_hash TEXT,
        display_name TEXT NOT NULL,
        created_at TEXT NOT NULL DEFAULT (datetime('now')),
        updated_at TEXT NOT NULL DEFAULT (datetime('now')),
        role TEXT NOT NULL DEFAULT 'admin' CHECK (role IN ('admin','editor','viewer')),
        auth_epoch INTEGER NOT NULL DEFAULT 0,
        version INTEGER NOT NULL DEFAULT 1,
        kind TEXT NOT NULL DEFAULT 'account' CHECK (kind IN ('account', 'builtin')),
        account_uid TEXT UNIQUE,
        disabled_at TEXT,
        last_login_at TEXT,
        must_change_password INTEGER NOT NULL DEFAULT 0,
        CHECK ((kind = 'builtin') = (password_hash IS NULL)),
        CHECK ((kind = 'builtin') = (account_uid IS NULL))
    )",
    "CREATE TABLE user_permissions (
        user_id    INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
        permission TEXT    NOT NULL,
        granted_by TEXT    NOT NULL,
        granted_at TEXT    NOT NULL DEFAULT (datetime('now')),
        PRIMARY KEY (user_id, permission)
    )",
    "CREATE TABLE audit_log (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        ts TEXT NOT NULL DEFAULT (datetime('now')),
        actor_username TEXT,
        actor_id INTEGER,
        actor_role TEXT,
        actor_kind TEXT,
        actor_uid TEXT,
        action TEXT NOT NULL,
        resource TEXT NOT NULL,
        entity_id TEXT,
        detail TEXT,
        origin TEXT NOT NULL,
        result TEXT NOT NULL DEFAULT 'ok'
    )",
];

async fn database() -> Db {
    let db = Db::connect_sqlite_memory().await.expect("connect");
    let pool = db.as_sqlite().expect("sqlite handle");
    let identity = SQLITE_SCHEMA
        .split(';')
        .map(str::trim)
        .filter(|sql| !sql.is_empty());
    for sql in BASE.iter().copied().chain(identity) {
        sqlx::query(sqlx::AssertSqlSafe(sql.to_owned()))
            .execute(pool)
            .await
            .expect("create table");
    }
    db
}

fn test_config() -> IssuerConfig {
    IssuerConfig {
        throttle: IssuerThrottlePolicy {
            max_failures: 3,
            max_ip_failures: 5,
            max_app_failures: 8,
            lockout: Duration::from_secs(60),
        },
        ..IssuerConfig::default()
    }
}

/// 発行元の役で組み立てたサーバ: 参加のアプリの口・管理者の口・利用者の管理の口を 1 つの `Router` に。
pub(crate) struct Bench {
    db: Db,
    pub(crate) role: IssuerRole,
    pub(crate) audit: AuditLogService,
    router: Router,
    /// `admin` のセッション（利用者 `boss`）。
    admin: String,
    /// `editor` のセッション（利用者 `clerk`）。
    editor: String,
}

pub(crate) struct Reply {
    pub(crate) status: StatusCode,
    headers: HeaderMap,
    pub(crate) text: String,
}

impl Reply {
    fn json(&self) -> Value {
        serde_json::from_str(&self.text).unwrap_or_else(|_| panic!("not JSON: {}", self.text))
    }
}

pub(crate) async fn call(
    router: &Router,
    method: Method,
    path: &str,
    bearer: Option<&str>,
    body: Option<&str>,
) -> Reply {
    let mut request = Request::builder().method(method).uri(path);
    if let Some(bearer) = bearer {
        request = request.header("Authorization", format!("Bearer {bearer}"));
    }
    let request = match body {
        Some(body) => request
            .header("Content-Type", "application/json")
            .body(Body::from(body.to_owned())),
        None => request.body(Body::empty()),
    }
    .expect("request");
    let response = router.clone().oneshot(request).await.expect("response");
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    Reply {
        status,
        headers,
        text: String::from_utf8(bytes.to_vec()).expect("utf-8"),
    }
}

/// セッションのログインの行（試験の準備）を除いた監査の行。
/// `(action, resource, entity_id, actor_username, origin, result, detail)` を古い順に。
type AuditRow = (
    String,
    String,
    Option<String>,
    Option<String>,
    String,
    String,
    Option<String>,
);

async fn audit_rows(db: &Db) -> Vec<AuditRow> {
    sqlx::query_as(
        "SELECT action, resource, entity_id, actor_username, origin, result, detail \
         FROM audit_log WHERE action <> 'login' ORDER BY id",
    )
    .fetch_all(db.as_sqlite().unwrap())
    .await
    .unwrap()
}

impl Bench {
    pub(crate) async fn start() -> Self {
        let db = database().await;
        let audit = AuditLogService::new(db.clone());
        let role = IssuerRole::open(
            db.clone(),
            UsersService::new(db.clone()),
            Arc::new(MemoryIssuerKeyStore::with(IssuerSecrets::generate())),
            test_config(),
        )
        .expect("open the issuer");
        for (name, user_role) in [
            ("boss", Role::Admin),
            ("clerk", Role::Editor),
            ("alice", Role::Viewer),
        ] {
            role.users()
                .create_user(name, PASSWORD, name, user_role)
                .await
                .expect("create the account");
        }
        let auth = user_auth_state(role.users().clone(), audit.clone());
        let admin = auth.login("boss", PASSWORD).await.expect("admin session");
        let editor = auth.login("clerk", PASSWORD).await.expect("editor session");
        let router = role
            .app_router(audit.clone())
            .merge(role.admin_router(audit.clone(), auth.clone()))
            .merge(users_router(role.users().clone(), audit.clone(), auth));
        Self {
            db,
            role,
            audit,
            router,
            admin,
            editor,
        }
    }

    async fn get(&self, path: &str, bearer: Option<&str>) -> Reply {
        call(&self.router, Method::GET, path, bearer, None).await
    }

    async fn send(&self, method: Method, path: &str, bearer: Option<&str>, body: Value) -> Reply {
        call(&self.router, method, path, bearer, Some(&body.to_string())).await
    }

    async fn post(&self, path: &str, bearer: Option<&str>, body: Value) -> Reply {
        self.send(Method::POST, path, bearer, body).await
    }

    /// 管理者の口で登録し、秘密を返す。
    pub(crate) async fn register(&self, aud: &str) -> String {
        let reply = self
            .post(
                "/api/identity/apps",
                Some(&self.admin),
                json!({ "aud": aud, "label": "an app" }),
            )
            .await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.text);
        reply.json()["secret"].as_str().expect("secret").to_owned()
    }

    async fn login_as(&self, secret: &str, username: &str, password: &str, ip: &str) -> Reply {
        self.post(
            "/api/identity/login",
            Some(secret),
            json!({ "username": username, "password": password, "nonce": NONCE, "clientIp": ip }),
        )
        .await
    }

    /// `alice` の証明を出す。
    async fn assertion(&self, secret: &str) -> String {
        let reply = self.login_as(secret, "alice", PASSWORD, IP).await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.text);
        assert_eq!(reply.json()["result"], "issued", "{}", reply.text);
        reply.json()["assertion"].as_str().unwrap().to_owned()
    }

    async fn review(&self, secret: Option<&str>, assertion: &str) -> Reply {
        self.post(
            "/api/identity/review",
            secret,
            json!({ "assertion": assertion, "nonce": REVIEW_NONCE }),
        )
        .await
    }

    pub(crate) async fn deliver(&self, secret: Option<&str>, keys: &[&str]) -> Reply {
        let permissions: Vec<Value> = keys
            .iter()
            .map(|key| json!({ "key": key, "labelKey": "perm.label", "descriptionKey": "perm.desc" }))
            .collect();
        self.send(
            Method::PUT,
            "/api/identity/permissions",
            secret,
            json!({ "permissions": permissions }),
        )
        .await
    }

    /// 資格の要る 3 つの口が、どれも同じ 401 を返す。
    async fn assert_credential_refused(&self, secret: Option<&str>, assertion: &str) {
        let unauthorized = serde_json::to_value(ErrorBody::Unauthorized).unwrap();
        let replies = [
            self.post(
                "/api/identity/login",
                secret,
                json!({ "username": "alice", "password": PASSWORD, "nonce": NONCE, "clientIp": IP }),
            )
            .await,
            self.review(secret, assertion).await,
            self.deliver(secret, &["hub.read"]).await,
        ];
        for reply in replies {
            assert_eq!(reply.status, StatusCode::UNAUTHORIZED, "{}", reply.text);
            assert_eq!(reply.json(), unauthorized);
        }
    }
}

/// 「パスワードの変更が必要」の印のあるアカウント（Issue #1351、D6）: 200 `{result:"password_change_required"}`。
/// 証明は載らない。監査は `issue_failed`（理由つき）。違うパスワードは今までの答え。
#[tokio::test]
async fn login_answers_password_change_required_for_a_marked_account() {
    let bench = Bench::start().await;
    let reply = bench
        .post(
            "/api/identity/apps",
            Some(&bench.admin),
            json!({ "aud": HUB, "label": "Hub" }),
        )
        .await;
    let secret = reply.json()["secret"].as_str().unwrap().to_owned();
    let users = bench.role.users();
    let alice = users.get_by_username("alice").await.unwrap().unwrap();
    users
        .set_must_change_password(alice.id, true, None, None)
        .await
        .unwrap();

    let marked = bench.login_as(&secret, "alice", PASSWORD, IP).await;
    assert_eq!(marked.status, StatusCode::OK, "{}", marked.text);
    assert_eq!(marked.headers["cache-control"], "no-store");
    assert_eq!(
        marked.json(),
        json!({ "result": crate::auth::PASSWORD_CHANGE_REQUIRED_KIND })
    );
    assert_eq!(marked.json()["result"], "password_change_required");
    let wrong = bench.login_as(&secret, "alice", "wrong password", IP).await;
    assert_eq!(wrong.json(), json!({ "result": "invalid_credentials" }));

    let rows = audit_rows(&bench.db).await;
    let failed: Vec<_> = rows.iter().filter(|row| row.0 == "issue_failed").collect();
    assert_eq!(failed.len(), 2, "{rows:?}");
    assert!(
        failed[0]
            .6
            .as_deref()
            .is_some_and(|detail| detail.contains(r#""reason":"password_change_required""#)),
        "{:?}",
        failed[0]
    );
    assert!(
        !failed[1].6.as_deref().unwrap_or("").contains("reason"),
        "{:?}",
        failed[1]
    );
}

/// 登録（秘密は 1 度だけ）→ 証明を頼む。違うパスワードは、発行元の答えとして 200。資格が無い・
/// 形が違う・知らない・失効した、はどれも同じ 401。
#[tokio::test]
async fn login_issues_an_assertion_for_the_credentials_app() {
    let bench = Bench::start().await;
    let reply = bench
        .post(
            "/api/identity/apps",
            Some(&bench.admin),
            json!({ "aud": HUB, "label": "Hub" }),
        )
        .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.text);
    assert_eq!(reply.headers["cache-control"], "no-store");
    let secret = reply.json()["secret"].as_str().unwrap().to_owned();
    assert!(secret.starts_with("bis1_"));
    assert_eq!(reply.json()["app"]["aud"], HUB);
    assert_eq!(reply.json()["app"]["active"], true);

    // 一覧には秘密もハッシュも無い。
    let list = bench.get("/api/identity/apps", Some(&bench.admin)).await;
    assert_eq!(list.status, StatusCode::OK);
    assert_eq!(list.json().as_array().unwrap().len(), 1);
    assert!(!list.text.contains("bis1_") && !list.text.to_lowercase().contains("hash"));

    let issued = bench.login_as(&secret, "alice", PASSWORD, IP).await;
    assert_eq!(issued.status, StatusCode::OK, "{}", issued.text);
    assert_eq!(issued.headers["cache-control"], "no-store");
    assert_eq!(issued.json()["result"], "issued");
    let assertion = issued.json()["assertion"].as_str().unwrap().to_owned();
    assert!(assertion.starts_with("bia1."));

    let wrong = bench.login_as(&secret, "alice", "wrong password", IP).await;
    assert_eq!(wrong.status, StatusCode::OK);
    assert_eq!(wrong.json(), json!({ "result": "invalid_credentials" }));
    let nobody = bench.login_as(&secret, "nobody", PASSWORD, IP).await;
    assert_eq!(nobody.json(), json!({ "result": "invalid_credentials" }));

    // 資格: 無い・形が違う・知らない・管理者のセッションのトークン。どれも同じ 401。
    let unknown = format!("bis1_{}", "0".repeat(64));
    for refused in [
        None,
        Some("not-a-secret"),
        Some(unknown.as_str()),
        Some(bench.admin.as_str()),
    ] {
        bench.assert_credential_refused(refused, &assertion).await;
    }

    // 失効した資格も同じ 401。
    let revoked = bench
        .send(
            Method::DELETE,
            &format!("/api/identity/apps/{HUB}/credential"),
            Some(&bench.admin),
            json!({}),
        )
        .await;
    assert_eq!(revoked.status, StatusCode::OK, "{}", revoked.text);
    assert_eq!(revoked.json()["active"], false);
    bench
        .assert_credential_refused(Some(&secret), &assertion)
        .await;

    // 監査: 出した・断った、の行がある。資格の通らない要求の行は無い。秘密・パスワード・証明は無い。
    let rows = audit_rows(&bench.db).await;
    let actions: Vec<&str> = rows.iter().map(|row| row.0.as_str()).collect();
    assert_eq!(
        actions,
        [
            "create",
            "issue",
            "issue_failed",
            "issue_failed",
            "credential_revoke"
        ]
    );
    assert!(rows.iter().all(|row| row.4 == "rest"));
    for row in &rows {
        let line = format!("{row:?}");
        for hidden in [
            secret.as_str(),
            PASSWORD,
            "wrong password",
            assertion.as_str(),
            NONCE,
        ] {
            assert!(
                !line.contains(hidden),
                "the audit row carries a secret: {line}"
            );
        }
    }
}

/// 見直しの結果の形: 新しい証明も、発行元が答えた失効も 200。資格が通らないものだけが 401。
#[tokio::test]
async fn review_answers_a_revocation_with_200_and_a_reason() {
    let bench = Bench::start().await;
    let hub = bench.register(HUB).await;
    let scada = bench.register(SCADA).await;
    let assertion = bench.assertion(&hub).await;

    let renewed = bench.review(Some(&hub), &assertion).await;
    assert_eq!(renewed.status, StatusCode::OK, "{}", renewed.text);
    assert_eq!(renewed.headers["cache-control"], "no-store");
    assert_eq!(renewed.json()["result"], "renewed");
    let fresh = renewed.json()["assertion"].as_str().unwrap().to_owned();
    assert!(fresh.starts_with("bia1.") && fresh != assertion);

    // 別のアプリの資格で、ほかのアプリの証明は見直せない（発行元の答えとしての失効）。
    let other = bench.review(Some(&scada), &assertion).await;
    assert_eq!(other.status, StatusCode::OK);
    assert_eq!(
        other.json(),
        json!({ "result": "revoked", "reason": "audience" })
    );

    // 壊れた証明も、発行元の答えとしての失効。
    let broken = bench.review(Some(&hub), "bia1.broken.token").await;
    assert_eq!(broken.status, StatusCode::OK);
    assert_eq!(
        broken.json(),
        json!({ "result": "revoked", "reason": "invalid" })
    );

    // `gen` を進める（パスワードのリセット）と失効。
    let alice = bench
        .role
        .users()
        .get_by_username("alice")
        .await
        .unwrap()
        .unwrap();
    bench
        .role
        .users()
        .reset_password(alice.id, "another password 1")
        .await
        .unwrap();
    let revoked = bench.review(Some(&hub), &fresh).await;
    assert_eq!(revoked.status, StatusCode::OK);
    assert_eq!(
        revoked.json(),
        json!({ "result": "revoked", "reason": "generation" })
    );

    // 資格の作り直し: 前の秘密は 401、新しい秘密は通る。
    let rotated = bench
        .post(
            &format!("/api/identity/apps/{HUB}/credential"),
            Some(&bench.admin),
            json!({}),
        )
        .await;
    assert_eq!(rotated.status, StatusCode::OK, "{}", rotated.text);
    assert_eq!(rotated.headers["cache-control"], "no-store");
    let new_secret = rotated.json()["secret"].as_str().unwrap().to_owned();
    assert_ne!(new_secret, hub);
    bench.assert_credential_refused(Some(&hub), &fresh).await;
    let again = bench.review(Some(&new_secret), &fresh).await;
    assert_eq!(again.status, StatusCode::OK);
    assert_eq!(again.json()["result"], "revoked");

    // 通った見直しは監査しない。失効は理由つきで残る。
    let rows = audit_rows(&bench.db).await;
    let revocations: Vec<&AuditRow> = rows
        .iter()
        .filter(|row| row.0 == "review_revoked")
        .collect();
    assert_eq!(revocations.len(), 4);
    assert!(revocations[0].6.as_deref().unwrap().contains("audience"));
    assert!(!rows.iter().any(|row| row.0.contains("renew")));
}

/// `igen` を進めた後は、前に出した資格では何もできない（401）。作り直せば戻る。
#[tokio::test]
async fn credentials_from_before_an_igen_advance_are_refused() {
    let bench = Bench::start().await;
    let secret = bench.register(HUB).await;
    let assertion = bench.assertion(&secret).await;
    let before = bench.role.issuer().igen();

    let advanced = bench
        .post("/api/identity/igen/advance", Some(&bench.admin), json!({}))
        .await;
    assert_eq!(advanced.status, StatusCode::OK, "{}", advanced.text);
    assert_eq!(advanced.json()["igen"], before + 1);

    bench
        .assert_credential_refused(Some(&secret), &assertion)
        .await;
    let list = bench.get("/api/identity/apps", Some(&bench.admin)).await;
    assert_eq!(list.json()[0]["active"], false);

    let rotated = bench
        .post(
            &format!("/api/identity/apps/{HUB}/credential"),
            Some(&bench.admin),
            json!({}),
        )
        .await;
    let new_secret = rotated.json()["secret"].as_str().unwrap().to_owned();
    // 新しい資格では頼める。前の世代の証明は失効。
    bench.assertion(&new_secret).await;
    let old = bench.review(Some(&new_secret), &assertion).await;
    assert_eq!(
        old.json(),
        json!({ "result": "revoked", "reason": "issuer_generation" })
    );
}

/// 失敗の上限: 上限の間は、正しいパスワードも 429（`Retry-After` つき）。別の IP の枠は埋まらない。
#[tokio::test]
async fn throttled_logins_refuse_the_right_password_too() {
    let bench = Bench::start().await;
    let secret = bench.register(HUB).await;
    for _ in 0..3 {
        let wrong = bench.login_as(&secret, "alice", "wrong password", IP).await;
        assert_eq!(wrong.json()["result"], "invalid_credentials");
    }
    let locked = bench.login_as(&secret, "alice", PASSWORD, IP).await;
    assert_eq!(
        locked.status,
        StatusCode::TOO_MANY_REQUESTS,
        "{}",
        locked.text
    );
    let retry: u64 = locked.headers["retry-after"]
        .to_str()
        .unwrap()
        .parse()
        .unwrap();
    assert!((1..=60).contains(&retry));
    assert_eq!(locked.json()["kind"], "other");
    assert!(!locked.text.contains("bia1."));

    let elsewhere = bench.login_as(&secret, "alice", PASSWORD, OTHER_IP).await;
    assert_eq!(elsewhere.json()["result"], "issued");

    // 上限で断った要求は監査しない（失敗の 3 行と、別の IP の 1 行だけ）。
    let rows = audit_rows(&bench.db).await;
    let logins = rows.iter().filter(|row| row.1 == "identity").count();
    assert_eq!(logins, 4);
}

/// 壊れた本文は 400。文言は固定で、本文の値（パスワードかもしれない）を写さない。
#[tokio::test]
async fn broken_bodies_are_refused_without_echoing_them() {
    let bench = Bench::start().await;
    let secret = bench.register(HUB).await;
    let assertion = bench.assertion(&secret).await;

    let bodies = [
        ("/api/identity/login", "{ not json".to_string()),
        // 型の違う値: serde の文言は値を写すので、そのまま返さない。
        (
            "/api/identity/login",
            json!({ "username": "alice", "password": ["hunter2-secret"], "nonce": NONCE, "clientIp": IP })
                .to_string(),
        ),
        ("/api/identity/login", json!({ "username": "alice" }).to_string()),
        (
            "/api/identity/login",
            json!({ "username": "alice", "password": PASSWORD, "nonce": "short", "clientIp": IP })
                .to_string(),
        ),
        (
            "/api/identity/login",
            json!({ "username": "alice", "password": PASSWORD, "nonce": NONCE, "clientIp": "not an ip" })
                .to_string(),
        ),
        ("/api/identity/review", json!({ "assertion": 12345, "nonce": NONCE }).to_string()),
        (
            "/api/identity/review",
            json!({ "assertion": assertion, "nonce": "zz" }).to_string(),
        ),
    ];
    for (path, body) in &bodies {
        let reply = call(&bench.router, Method::POST, path, Some(&secret), Some(body)).await;
        assert_eq!(
            reply.status,
            StatusCode::BAD_REQUEST,
            "{path} {body}: {}",
            reply.text
        );
        assert_eq!(reply.json()["kind"], "bad_request");
        assert!(!reply.text.contains("hunter2-secret") && !reply.text.contains("12345"));
    }
    let delivery = call(
        &bench.router,
        Method::PUT,
        "/api/identity/permissions",
        Some(&secret),
        Some(r#"{"permissions":"hub.read"}"#),
    )
    .await;
    assert_eq!(delivery.status, StatusCode::BAD_REQUEST);

    // 資格の無い要求は、本文が壊れていても 401。
    let anonymous = call(
        &bench.router,
        Method::POST,
        "/api/identity/login",
        None,
        Some("{"),
    )
    .await;
    assert_eq!(anonymous.status, StatusCode::UNAUTHORIZED);
}

/// 資格の照合は本文の検証より先: 形違い・失効した資格は、本文が壊れていても・不正な nonce や権限名でも、
/// 3 つの口どれも同じ 401（400・422 で本文の良し悪しを教えない）。
#[tokio::test]
async fn credential_is_checked_before_the_body() {
    let bench = Bench::start().await;
    let secret = bench.register(HUB).await;
    let assertion = bench.assertion(&secret).await;
    let revoked = bench.register(SCADA).await;
    let done = bench
        .send(
            Method::DELETE,
            &format!("/api/identity/apps/{SCADA}/credential"),
            Some(&bench.admin),
            json!({}),
        )
        .await;
    assert_eq!(done.status, StatusCode::OK, "{}", done.text);
    // 形違いの資格と、失効した資格。
    let bad_credentials = ["not-a-credential", "bis1_short", revoked.as_str()];
    let bad_bodies: [(Method, &str, String); 6] = [
        (Method::POST, "/api/identity/login", "{ not json".to_string()),
        (
            Method::POST,
            "/api/identity/login",
            json!({ "username": "alice", "password": PASSWORD, "nonce": "short", "clientIp": "not an ip" })
                .to_string(),
        ),
        (Method::POST, "/api/identity/review", "{".to_string()),
        (
            Method::POST,
            "/api/identity/review",
            json!({ "assertion": assertion, "nonce": "zz" }).to_string(),
        ),
        (Method::PUT, "/api/identity/permissions", "{".to_string()),
        (
            Method::PUT,
            "/api/identity/permissions",
            json!({ "permissions": [{ "key": "scada.Bad Key", "labelKey": "", "descriptionKey": "" }] })
                .to_string(),
        ),
    ];
    for bearer in bad_credentials {
        for (method, path, body) in &bad_bodies {
            let reply = call(
                &bench.router,
                method.clone(),
                path,
                Some(bearer),
                Some(body),
            )
            .await;
            assert_eq!(
                reply.status,
                StatusCode::UNAUTHORIZED,
                "{path} with {bearer}: {}",
                reply.text
            );
        }
    }
    // 通る資格なら、同じ本文は本文のせいで断られる。
    let ok = call(
        &bench.router,
        Method::POST,
        "/api/identity/login",
        Some(&secret),
        Some("{ not json"),
    )
    .await;
    assert_eq!(ok.status, StatusCode::BAD_REQUEST);
}

/// 権限の一覧を届ける: 入れ替えたら `changed`、同じ中身なら何も書かない。別の種類の名前は 422。
#[tokio::test]
async fn permissions_are_delivered_with_the_apps_credential() {
    let bench = Bench::start().await;
    let hub = bench.register(HUB).await;
    let scada = bench.register(SCADA).await;

    let first = bench.deliver(Some(&hub), &["hub.read", "hub.write"]).await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    assert_eq!(first.json(), json!({ "changed": true }));
    let same = bench.deliver(Some(&hub), &["hub.read", "hub.write"]).await;
    assert_eq!(same.json(), json!({ "changed": false }));

    // 別のアプリの種類の名前は届けられない（別の `aud` の一覧を差し替えられない）。
    for keys in [
        &["scada.read"][..],
        &["hub.read", "scada.read"][..],
        &["Not A Key"][..],
    ] {
        let refused = bench.deliver(Some(&hub), keys).await;
        assert_eq!(
            refused.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{}",
            refused.text
        );
        assert_eq!(refused.json()["field_errors"][0]["field"], "permissions");
    }
    assert_eq!(
        bench.deliver(Some(&scada), &["scada.read"]).await.json(),
        json!({ "changed": true })
    );

    let catalogs = bench.role.issuer().app_permission_catalogs().await.unwrap();
    let keys = |aud: &str| -> Vec<String> {
        catalogs
            .iter()
            .find(|catalog| catalog.app.aud.to_string() == aud)
            .unwrap()
            .entries
            .iter()
            .map(|entry| entry.key.as_str().to_owned())
            .collect()
    };
    assert_eq!(keys(HUB), ["hub.read", "hub.write"]);
    assert_eq!(keys(SCADA), ["scada.read"]);
}

/// 鍵の一覧と鎖は、資格なしで読める（公開の値）。予定した更新は鎖でつながり、緊急の作り直しは鎖を切る。
#[tokio::test]
async fn keys_and_the_handover_chain_are_public() {
    let bench = Bench::start().await;
    let issuer = bench.role.issuer();
    let first_key = issuer.current_key();
    let first_kid = first_key.kid().to_string();

    let keys = bench.get("/api/identity/keys", None).await;
    assert_eq!(keys.status, StatusCode::OK, "{}", keys.text);
    assert_eq!(keys.json()["iss"], issuer.issuer_id());
    let list = keys.json()["keyList"].as_str().unwrap().to_owned();
    KeyList::verify(&list, &issuer.issuer_id(), &first_key).expect("signed by the current key");

    let chain = |kid: String| {
        let bench = &bench;
        async move {
            bench
                .get(&format!("/api/identity/keys/chain?from={kid}"), None)
                .await
        }
    };
    assert_eq!(
        chain(first_kid.clone()).await.json(),
        json!({ "result": "chain", "handovers": [] })
    );
    assert_eq!(chain("xyz".into()).await.status, StatusCode::BAD_REQUEST);
    assert_eq!(
        bench.get("/api/identity/keys/chain", None).await.status,
        StatusCode::BAD_REQUEST
    );

    // 予定した更新: 用意 → 更新。前の `kid` から 1 段の鎖。
    let prepared = bench
        .post("/api/identity/keys/prepare", Some(&bench.admin), json!({}))
        .await;
    assert_eq!(prepared.status, StatusCode::OK, "{}", prepared.text);
    assert_eq!(prepared.json()["kid"], first_kid);
    let rotated = bench
        .post("/api/identity/keys/rotate", Some(&bench.admin), json!({}))
        .await;
    assert_eq!(rotated.status, StatusCode::OK, "{}", rotated.text);
    let second_kid = rotated.json()["kid"].as_str().unwrap().to_owned();
    assert_ne!(second_kid, first_kid);
    assert_eq!(rotated.json()["key"], issuer.current_key().to_hex());
    // 応答は 1 つの時点の写し: `key` で `keyList` の署名が確かめられ、操作後の鍵を返す。
    for reply in [&prepared, &rotated] {
        let state = reply.json();
        let key = banto_identity::VerifyingKey::from_hex(state["key"].as_str().unwrap())
            .expect("key hex");
        KeyList::verify(
            state["keyList"].as_str().unwrap(),
            state["iss"].as_str().unwrap(),
            &key,
        )
        .expect("keyList is signed by the response's key");
        assert_eq!(state["kid"], key.kid().to_string());
    }
    assert_ne!(rotated.json()["key"], prepared.json()["key"]);
    let caught_up = chain(first_kid.clone()).await.json();
    assert_eq!(caught_up["result"], "chain");
    assert_eq!(caught_up["handovers"].as_array().unwrap().len(), 1);

    // 緊急の作り直し: 鎖を切る。前の鍵からは追いつけない（発行元の答えとして 200）。
    let replaced = bench
        .post("/api/identity/keys/replace", Some(&bench.admin), json!({}))
        .await;
    assert_eq!(replaced.status, StatusCode::OK, "{}", replaced.text);
    for kid in [first_kid, second_kid] {
        let cut = chain(kid).await;
        assert_eq!(cut.status, StatusCode::OK);
        assert_eq!(cut.json(), json!({ "result": "unknown_key" }));
    }

    let rows = audit_rows(&bench.db).await;
    let actions: Vec<&str> = rows.iter().map(|row| row.0.as_str()).collect();
    assert_eq!(actions, ["key_prepare", "key_rotate", "key_replace"]);
    assert!(rows
        .iter()
        .all(|row| row.1 == "identity_keys" && row.3.as_deref() == Some("boss")));
}

/// 管理者の口: セッションなしは 401、`admin` に届かないロールは 403 と `denied` の監査。アプリの資格では
/// 入れない。
#[tokio::test]
async fn admin_routes_need_an_admin_session() {
    let bench = Bench::start().await;
    let secret = bench.register(HUB).await;
    let before = bench.role.issuer().igen();
    let kid = bench.role.issuer().current_key().kid();
    let credential = format!("/api/identity/apps/{HUB}/credential");
    let perms_of_app = format!("/api/identity/apps/{HUB}/permissions");
    let routes: [(Method, &str, &str); 11] = [
        (Method::GET, "/api/identity/apps", "identity_apps"),
        (Method::POST, "/api/identity/apps", "identity_apps"),
        (Method::POST, credential.as_str(), "identity_apps"),
        (Method::DELETE, credential.as_str(), "identity_apps"),
        (Method::POST, "/api/identity/igen/advance", "identity_keys"),
        (Method::POST, "/api/identity/keys/prepare", "identity_keys"),
        (Method::POST, "/api/identity/keys/rotate", "identity_keys"),
        (Method::POST, "/api/identity/keys/replace", "identity_keys"),
        (Method::GET, "/api/identity/accounts/not-fitting", "users"),
        (Method::GET, perms_of_app.as_str(), "identity_apps"),
        (Method::PUT, "/api/identity/accounts/1/permissions", "users"),
    ];
    let body = json!({ "aud": SCADA, "label": "x" }).to_string();
    for (method, path, resource) in &routes {
        for refused in [None, Some(secret.as_str())] {
            let reply = call(&bench.router, method.clone(), path, refused, Some(&body)).await;
            assert_eq!(reply.status, StatusCode::UNAUTHORIZED, "{method} {path}");
        }
        let denied = call(
            &bench.router,
            method.clone(),
            path,
            Some(&bench.editor),
            Some(&body),
        )
        .await;
        assert_eq!(denied.status, StatusCode::FORBIDDEN, "{method} {path}");
        let rows = audit_rows(&bench.db).await;
        let last = rows.last().unwrap();
        assert_eq!(
            (
                last.0.as_str(),
                last.1.as_str(),
                last.3.as_deref(),
                last.5.as_str()
            ),
            ("denied", *resource, Some("clerk"), "denied"),
            "{method} {path}"
        );
    }
    // 何も変わっていない。
    assert_eq!(bench.role.issuer().igen(), before);
    assert_eq!(bench.role.issuer().current_key().kid(), kid);
    let apps = bench.role.issuer().list_apps().await.unwrap();
    assert_eq!(apps.len(), 1);
    assert!(apps[0].active);

    // 管理者でも、形の違う登録は 422、知らない宛先は 404。同じ宛先の 2 度目は 422。
    let bad = bench
        .post(
            "/api/identity/apps",
            Some(&bench.admin),
            json!({ "aud": "Hub", "label": "x" }),
        )
        .await;
    assert_eq!(bad.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(bad.json()["field_errors"][0]["field"], "aud");
    let twice = bench
        .post(
            "/api/identity/apps",
            Some(&bench.admin),
            json!({ "aud": HUB, "label": "x" }),
        )
        .await;
    assert_eq!(twice.status, StatusCode::UNPROCESSABLE_ENTITY);
    for unknown in [SCADA, "not-an-aud"] {
        let missing = bench
            .post(
                &format!("/api/identity/apps/{unknown}/credential"),
                Some(&bench.admin),
                json!({}),
            )
            .await;
        assert_eq!(missing.status, StatusCode::NOT_FOUND, "{unknown}");
    }
}

/// 管理の操作の監査は、REST の口と、下流の Tauri のコマンドが呼ぶ [`IssuerAdmin`] とで、`origin` の
/// ほかは同じ行になる（conventions §1）。
#[tokio::test]
async fn admin_operations_audit_the_same_row_on_both_paths() {
    let bench = Bench::start().await;
    bench.register(HUB).await;
    bench
        .post("/api/identity/igen/advance", Some(&bench.admin), json!({}))
        .await;

    // Tauri の側: 認可した呼び出し主のスナップショットで、同じ本体を呼ぶ。
    let actor = audit_rows(&bench.db).await;
    assert_eq!(actor.len(), 2);
    let boss = bench
        .role
        .users()
        .get_by_username("boss")
        .await
        .unwrap()
        .unwrap();
    let caller = AuditActor::account("boss", boss.id, boss.account_uid.as_deref(), "admin");
    let admin = bench.role.admin(bench.audit.clone());
    let scada = Audience::parse(SCADA).unwrap();
    let credential = admin
        .register_app(&caller, "tauri", &scada, "an app")
        .await
        .unwrap();
    assert!(credential.secret.starts_with("bis1_"));
    admin.advance_igen(&caller, "tauri").await.unwrap();

    let rows = audit_rows(&bench.db).await;
    assert_eq!(rows.len(), 4);
    for (rest, tauri) in [(&rows[0], &rows[2]), (&rows[1], &rows[3])] {
        assert_eq!((rest.4.as_str(), tauri.4.as_str()), ("rest", "tauri"));
        // action・resource・actor・result は同じ。
        assert_eq!(
            (&rest.0, &rest.1, &rest.3, &rest.5),
            (&tauri.0, &tauri.1, &tauri.3, &tauri.5)
        );
        assert_eq!(rest.3.as_deref(), Some("boss"));
    }
    assert_eq!(
        (rows[0].0.as_str(), rows[0].2.as_deref()),
        ("create", Some(HUB))
    );
    assert_eq!(rows[1].0, "igen_advance");
}

/// 発行元の役で組み立てたサーバでは、REST の利用者の作成・更新に名前の規則が効く。名前を変えない
/// 更新（ロール・権限だけ）は、規則に合わない利用者でも通る。
#[tokio::test]
async fn the_issuer_roles_users_refuse_names_an_assertion_cannot_carry() {
    let bench = Bench::start().await;
    let long = "あ".repeat(257);

    let created = bench
        .post(
            "/api/users",
            Some(&bench.admin),
            json!({ "username": "bob", "password": PASSWORD, "displayName": long, "role": "viewer" }),
        )
        .await;
    assert_eq!(
        created.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        created.text
    );
    assert_eq!(created.json()["field_errors"][0]["field"], "displayName");
    assert!(bench
        .role
        .users()
        .get_by_username("bob")
        .await
        .unwrap()
        .is_none());

    let alice = bench
        .role
        .users()
        .get_by_username("alice")
        .await
        .unwrap()
        .unwrap();
    let renamed = bench
        .send(
            Method::PUT,
            &format!("/api/users/{}", alice.id),
            Some(&bench.admin),
            json!({ "displayName": long, "role": "viewer" }),
        )
        .await;
    assert_eq!(
        renamed.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        renamed.text
    );
    assert_eq!(renamed.json()["field_errors"][0]["field"], "displayName");

    // 規則を配線する前から居た、合わない利用者（配線していないサービスで作る）。
    let legacy = UsersService::new(bench.db.clone())
        .create_user("legacy", PASSWORD, &long, Role::Viewer)
        .await
        .unwrap();
    let kept = bench
        .send(
            Method::PUT,
            &format!("/api/users/{}", legacy.id),
            Some(&bench.admin),
            json!({ "displayName": long, "role": "editor", "permissions": [] }),
        )
        .await;
    assert_eq!(kept.status, StatusCode::OK, "{}", kept.text);
    assert_eq!(kept.json()["role"], "editor");
}

/// 有効にする前の流れ: 鍵の置き場が無くても、合わない利用者を一覧できる → 管理者が REST で直す →
/// 一覧が空 → 発行元を開く → その利用者の証明が出る。
#[tokio::test]
async fn accounts_not_fitting_are_listed_fixed_and_then_issuable() {
    let db = database().await;
    let audit = AuditLogService::new(db.clone());
    // 発行元になる前に作られた利用者（規則なし）。
    let plain = UsersService::new(db.clone());
    plain
        .create_user("boss", PASSWORD, "Boss", Role::Admin)
        .await
        .unwrap();
    let long = "x".repeat(300);
    let legacy = plain
        .create_user("legacy", PASSWORD, &long, Role::Viewer)
        .await
        .unwrap();

    // 置き場が空のうちは、発行元は開けない。一覧の口と、規則つきの利用者の口だけを載せる。
    let users = issuer_users(plain);
    assert!(IssuerRole::open(
        db.clone(),
        users.clone(),
        Arc::new(MemoryIssuerKeyStore::empty()),
        test_config()
    )
    .is_err());
    let auth = user_auth_state(users.clone(), audit.clone());
    let admin = auth.login("boss", PASSWORD).await.unwrap();
    let router = issuer_accounts_router(db.clone(), audit.clone(), auth.clone())
        .merge(users_router(users.clone(), audit.clone(), auth.clone()));

    let listed = call(
        &router,
        Method::GET,
        "/api/identity/accounts/not-fitting",
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(listed.status, StatusCode::OK, "{}", listed.text);
    assert_eq!(
        listed.json(),
        json!([{ "id": legacy.id, "username": "legacy", "fields": ["displayName"] }])
    );

    let fixed = call(
        &router,
        Method::PUT,
        &format!("/api/users/{}", legacy.id),
        Some(&admin),
        Some(&json!({ "displayName": "Legacy", "role": "viewer" }).to_string()),
    )
    .await;
    assert_eq!(fixed.status, StatusCode::OK, "{}", fixed.text);
    let listed = call(
        &router,
        Method::GET,
        "/api/identity/accounts/not-fitting",
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(listed.json(), json!([]));

    // 発行元を開く。管理者の口にも同じ一覧があり、直した利用者の証明が出る。
    let role = IssuerRole::open(
        db.clone(),
        users,
        Arc::new(MemoryIssuerKeyStore::with(IssuerSecrets::generate())),
        test_config(),
    )
    .unwrap();
    let router = role
        .app_router(audit.clone())
        .merge(role.admin_router(audit.clone(), auth));
    let listed = call(
        &router,
        Method::GET,
        "/api/identity/accounts/not-fitting",
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(listed.json(), json!([]));
    let registered = call(
        &router,
        Method::POST,
        "/api/identity/apps",
        Some(&admin),
        Some(&json!({ "aud": HUB, "label": "Hub" }).to_string()),
    )
    .await;
    let secret = registered.json()["secret"].as_str().unwrap().to_owned();
    let issued = call(
        &router,
        Method::POST,
        "/api/identity/login",
        Some(&secret),
        Some(
            &json!({ "username": "legacy", "password": PASSWORD, "nonce": NONCE, "clientIp": IP })
                .to_string(),
        ),
    )
    .await;
    assert_eq!(issued.json()["result"], "issued", "{}", issued.text);
}

/// 届いた権限を利用者に付ける・外す（`PUT /api/identity/accounts/{id}/permissions`）: その種類だけを
/// 入れ替え（ほかの種類は残る）、届いていない名前・種類違い・古い `version` は断り、監査は利用者の管理の
/// 権限変更と同じ形（`users` の `update`）で残る。admin でなければ 403。
#[tokio::test]
async fn delivered_permissions_are_granted_and_revoked_per_app_kind() {
    let bench = Bench::start().await;
    let hub = bench.register(HUB).await;
    let scada = bench.register(SCADA).await;
    bench.deliver(Some(&hub), &["hub.read", "hub.write"]).await;
    bench.deliver(Some(&scada), &["scada.read"]).await;

    // アプリごとの届いた一覧。知らない宛先は 404。
    let listed = bench
        .get(
            &format!("/api/identity/apps/{HUB}/permissions"),
            Some(&bench.admin),
        )
        .await;
    assert_eq!(listed.status, StatusCode::OK, "{}", listed.text);
    let keys: Vec<String> = listed
        .json()
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["key"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(keys, ["hub.read", "hub.write"]);
    let unknown = bench
        .get(
            "/api/identity/apps/other:00112233aabbccdd/permissions",
            Some(&bench.admin),
        )
        .await;
    assert_eq!(unknown.status, StatusCode::NOT_FOUND);

    let alice = bench
        .role
        .users()
        .get_by_username("alice")
        .await
        .unwrap()
        .unwrap();
    let path = format!("/api/identity/accounts/{}/permissions", alice.id);
    let version = |bench: &Bench| {
        let users = bench.role.users().clone();
        async move {
            users
                .list_users()
                .await
                .unwrap()
                .into_iter()
                .find(|user| user.username == "alice")
                .unwrap()
                .version
        }
    };
    let put = |kind: &str, keys: &[&str], version: i64| json!({ "kind": kind, "permissions": keys, "version": version });

    // 付ける。
    let granted = bench
        .send(
            Method::PUT,
            &path,
            Some(&bench.admin),
            put("hub", &["hub.read", "hub.write"], version(&bench).await),
        )
        .await;
    assert_eq!(granted.status, StatusCode::OK, "{}", granted.text);
    assert_eq!(
        granted.json(),
        json!({ "added": ["hub.read", "hub.write"], "removed": [] })
    );
    // 別の種類を付けても、hub のものは残る。
    let other = bench
        .send(
            Method::PUT,
            &path,
            Some(&bench.admin),
            put("scada", &["scada.read"], version(&bench).await),
        )
        .await;
    assert_eq!(other.status, StatusCode::OK, "{}", other.text);
    // 外す（その種類だけ）。
    let revoked = bench
        .send(
            Method::PUT,
            &path,
            Some(&bench.admin),
            put("hub", &["hub.read"], version(&bench).await),
        )
        .await;
    assert_eq!(
        revoked.json(),
        json!({ "added": [], "removed": ["hub.write"] })
    );
    let held: Vec<String> = bench
        .role
        .users()
        .permissions_of(alice.id)
        .await
        .unwrap()
        .iter()
        .map(|key| key.as_str().to_owned())
        .collect();
    assert_eq!(held, ["hub.read", "scada.read"]);

    // 断る: 届いていない名前・種類違い・登録のない種類・古い version。何も書かない。
    let current = version(&bench).await;
    for (body, status, field) in [
        (
            put("hub", &["hub.admin"], current),
            StatusCode::UNPROCESSABLE_ENTITY,
            Some("permissions"),
        ),
        (
            put("hub", &["scada.read"], current),
            StatusCode::UNPROCESSABLE_ENTITY,
            Some("permissions"),
        ),
        (
            put("nope", &["nope.read"], current),
            StatusCode::UNPROCESSABLE_ENTITY,
            Some("kind"),
        ),
        (
            put("hub", &["hub.write"], current - 1),
            StatusCode::CONFLICT,
            None,
        ),
    ] {
        let refused = bench
            .send(Method::PUT, &path, Some(&bench.admin), body.clone())
            .await;
        assert_eq!(refused.status, status, "{body}: {}", refused.text);
        if let Some(field) = field {
            assert_eq!(refused.json()["field_errors"][0]["field"], field);
        }
    }
    assert_eq!(version(&bench).await, current);

    // admin でなければ 403、何も変わらない。
    let denied = bench
        .send(
            Method::PUT,
            &path,
            Some(&bench.editor),
            put("hub", &["hub.write"], current),
        )
        .await;
    assert_eq!(denied.status, StatusCode::FORBIDDEN);
    assert_eq!(version(&bench).await, current);

    // 監査: 通った 3 回だけ `users` の `update`（権限の差分つき。失敗・403 は `denied` の 1 行）。
    let rows = audit_rows(&bench.db).await;
    let updates: Vec<&AuditRow> = rows.iter().filter(|row| row.0 == "update").collect();
    assert_eq!(updates.len(), 3);
    for row in &updates {
        assert_eq!(
            (
                row.1.as_str(),
                row.2.as_deref(),
                row.3.as_deref(),
                row.4.as_str()
            ),
            (
                "users",
                Some(alice.id.to_string().as_str()),
                Some("boss"),
                "rest"
            )
        );
    }
    let detail: Value = serde_json::from_str(updates[2].6.as_deref().unwrap()).unwrap();
    assert_eq!(detail["username"], "alice");
    assert_eq!(
        detail["changes"][0],
        json!({ "field": "permissions", "added": [], "removed": ["hub.write"] })
    );
}
