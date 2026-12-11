//! 試験ベクタ（ADR-0042 段取り B1）。
//!
//! - 固定の鍵・固定の入力で、出力のバイト列を固定したベクタ（下流が別の実装で照合できるように）。
//! - 断るもの: 別の `aud`・別の `iss`・知らない欄・重なった欄・欠けた欄・壊れた署名・使った `nonce`・
//!   `ttl` 切れ（引き換え）など。
//! - 場面 ①〜④（決定 §6）: 鍵の更新をまたぐ・`ttl` より長い停止の後の見直し・`gen`/`igen` が進めば失効・
//!   `sx` 超過で失効。

use std::time::Duration;

use crate::assertion::{encode_payload, seal_raw_payload};
use crate::*;

// --- 固定の入力 ---------------------------------------------------------------

/// RFC 8032 §7.1 TEST 1 の秘密の鍵（種）。公開鍵が RFC の値になることも確かめる。
const SEED_A: &str = "9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60";
const PUBLIC_A: &str = "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a";
/// RFC 8032 §7.1 TEST 2 の種。
const SEED_B: &str = "4ccd089b28ff96da9db6c346ec114e0f5b8a319f35aba624da8cf6ed4fb8a6fb";
const PUBLIC_B: &str = "3d4017c3e843895a92b70aa74d1b7ebc9c982ccf2ec4968cc0cd55f12af4660c";

const ISS: &str = "000102030405060708090a0b0c0d0e0f";
const AUD: &str = "hub:a0a1a2a3a4a5a6a7";
const NONCE: &str = "f0f1f2f3f4f5f6f7f8f9fafbfcfdfeff";
const AUTH_TIME: u64 = 1_800_000_000;
const EIGHT_HOURS: u64 = 8 * 60 * 60;

fn signing_key(seed_hex: &str) -> SigningKey {
    SigningKey::from_seed(&crate::encoding::hex_decode::<32>(seed_hex).unwrap())
}

fn key_a() -> SigningKey {
    signing_key(SEED_A)
}

fn key_b() -> SigningKey {
    signing_key(SEED_B)
}

/// 3 つ目の鍵（RFC の値ではない、試験の中だけの種）。
fn key_c() -> SigningKey {
    SigningKey::from_seed(&[0xc3; 32])
}

fn aud() -> Audience {
    Audience::parse(AUD).unwrap()
}

fn nonce(n: u8) -> Nonce {
    Nonce::from_bytes([n; 16])
}

fn claims(key: &SigningKey) -> Claims {
    Claims {
        iss: ISS.to_owned(),
        kid: key.kid(),
        aud: aud(),
        nonce: Nonce::parse(NONCE).unwrap(),
        sub: "6f1e2d3c4b5a69788796a5b4c3d2e1f0".to_owned(),
        name: "yamada".to_owned(),
        dn: "山田 太郎".to_owned(),
        role: "editor".to_owned(),
        perms: vec!["hub.users.read".to_owned(), "hub.audit.read".to_owned()],
        generation: 3,
        igen: 1,
        auth_time: AUTH_TIME,
        sx: Claims::initial_sx(AUTH_TIME, EIGHT_HOURS),
        iat: AUTH_TIME,
        ttl: DEFAULT_TTL_SECS,
        remember: false,
    }
}

fn at(secs: u64) -> MonotonicTime {
    MonotonicTime::from_elapsed(Duration::from_secs(secs))
}

fn joiner<'a>(aud: &'a Audience, keys: &'a [VerifyingKey]) -> Joiner<'a> {
    Joiner {
        iss: ISS,
        aud,
        keys,
        roles: &["admin", "editor", "viewer"],
    }
}

/// 参加のアプリ 1 つ分（固定した値と `nonce` の表）。
struct App {
    aud: Audience,
    keys: Vec<VerifyingKey>,
    nonces: NonceTable,
    /// 最後に出した要求の控え。
    pending: Option<PendingRequest>,
}

impl App {
    fn new(keys: Vec<VerifyingKey>) -> Self {
        Self {
            aud: aud(),
            keys,
            nonces: NonceTable::new(8),
            pending: None,
        }
    }

    /// `nonce` を添えた要求を出したことにする。控えは、次の `exchange`・`refresh` が使う。
    fn expect(&mut self, nonce: Nonce, now: MonotonicTime) {
        self.pending = Some(self.request(nonce, now));
    }

    fn request(&mut self, nonce: Nonce, now: MonotonicTime) -> PendingRequest {
        self.nonces
            .remember(nonce, now, Duration::from_secs(DEFAULT_TTL_SECS))
            .unwrap()
    }

    /// 最後に出した要求の控え。まだ何も出していなければ、この表が知らない要求の控え。
    fn pending(&mut self) -> PendingRequest {
        self.pending.take().unwrap_or_else(|| {
            NonceTable::new(1)
                .remember(nonce(0xee), at(0), Duration::from_secs(DEFAULT_TTL_SECS))
                .unwrap()
        })
    }

    fn exchange(&mut self, token: &str, now: MonotonicTime) -> Result<Claims, VerifyError> {
        let request = self.pending();
        let joiner = joiner(&self.aud, &self.keys);
        let result = joiner.verify_exchange(token, &request, &mut self.nonces, now, now);
        self.pending = Some(request);
        result
    }

    fn refresh(
        &mut self,
        token: &str,
        previous: &Claims,
        now: MonotonicTime,
    ) -> Result<Claims, VerifyError> {
        let request = self.pending();
        let joiner = joiner(&self.aud, &self.keys);
        let result = joiner.verify_refresh(token, previous, &request, &mut self.nonces, now, now);
        self.pending = Some(request);
        result
    }
}

/// 証明を出して、参加のアプリに `nonce` を覚えさせたうえで引き換える。
fn exchange_of(app: &mut App, key: &SigningKey, claims: &Claims) -> Result<Claims, VerifyError> {
    let token = issue(key, claims).unwrap();
    app.expect(claims.nonce, at(0));
    app.exchange(token.as_str(), at(1))
}

/// 手で書いた payload（知らない欄など）に正しい鍵で署名したものを引き換える。
fn exchange_raw(payload: &str) -> Result<Claims, VerifyError> {
    let key = key_a();
    let mut app = App::new(vec![key.verifying_key()]);
    app.expect(Nonce::parse(NONCE).unwrap(), at(0));
    app.exchange(&seal_raw_payload(&key, payload.as_bytes()), at(1))
}

fn fresh(nonce: Nonce, iat: u64) -> Fresh {
    Fresh {
        nonce,
        name: "yamada".to_owned(),
        dn: "山田 太郎".to_owned(),
        role: "viewer".to_owned(),
        perms: vec!["hub.users.read".to_owned()],
        iat,
        ttl: DEFAULT_TTL_SECS,
    }
}

fn state(auth_epoch: u64, igen: u64, now: u64) -> IssuerState {
    IssuerState {
        auth_epoch: Some(auth_epoch),
        igen,
        now,
    }
}

// --- 固定のベクタ -------------------------------------------------------------

const VECTOR_KID_A: &str = "21fe31dfa154a261626bf854046fd227";
const VECTOR_KID_B: &str = "39f713d0a644253f04529421b9f51b9b";
const VECTOR_PAYLOAD: &str = r#"{"iss":"000102030405060708090a0b0c0d0e0f","kid":"21fe31dfa154a261626bf854046fd227","aud":"hub:a0a1a2a3a4a5a6a7","nonce":"f0f1f2f3f4f5f6f7f8f9fafbfcfdfeff","sub":"6f1e2d3c4b5a69788796a5b4c3d2e1f0","name":"yamada","dn":"山田 太郎","role":"editor","perms":["hub.users.read","hub.audit.read"],"gen":3,"igen":1,"auth_time":1800000000,"sx":1800028800,"iat":1800000000,"ttl":120,"remember":false}"#;
const VECTOR_ASSERTION: &str = "bia1.eyJpc3MiOiIwMDAxMDIwMzA0MDUwNjA3MDgwOTBhMGIwYzBkMGUwZiIsImtpZCI6IjIxZmUzMWRmYTE1NGEyNjE2MjZiZjg1NDA0NmZkMjI3IiwiYXVkIjoiaHViOmEwYTFhMmEzYTRhNWE2YTciLCJub25jZSI6ImYwZjFmMmYzZjRmNWY2ZjdmOGY5ZmFmYmZjZmRmZWZmIiwic3ViIjoiNmYxZTJkM2M0YjVhNjk3ODg3OTZhNWI0YzNkMmUxZjAiLCJuYW1lIjoieWFtYWRhIiwiZG4iOiLlsbHnlLAg5aSq6YOOIiwicm9sZSI6ImVkaXRvciIsInBlcm1zIjpbImh1Yi51c2Vycy5yZWFkIiwiaHViLmF1ZGl0LnJlYWQiXSwiZ2VuIjozLCJpZ2VuIjoxLCJhdXRoX3RpbWUiOjE4MDAwMDAwMDAsInN4IjoxODAwMDI4ODAwLCJpYXQiOjE4MDAwMDAwMDAsInR0bCI6MTIwLCJyZW1lbWJlciI6ZmFsc2V9.2GGNyzFBFGrmBm39elUDkOMx4xvzPQ0Id4yARnUNtuuGMVrHM32Ki_LBcL-2WvTX0hhbQvYtxJNEHlBJcbFMCA";
const VECTOR_KEY_LIST: &str = "bkl1.eyJpc3MiOiIwMDAxMDIwMzA0MDUwNjA3MDgwOTBhMGIwYzBkMGUwZiIsImN1ciI6ImQ3NWE5ODAxODJiMTBhYjdkNTRiZmVkM2M5NjQwNzNhMGVlMTcyZjNkYWE2MjMyNWFmMDIxYTY4ZjcwNzUxMWEiLCJuZXh0IjoiM2Q0MDE3YzNlODQzODk1YTkyYjcwYWE3NGQxYjdlYmM5Yzk4MmNjZjJlYzQ5NjhjYzBjZDU1ZjEyYWY0NjYwYyJ9.1e_cjfI_2ZQ9zT0Y5rsXMwAt7NAjlBEma0dUhvCS3VTSdQwNLEufz-vhsRC0sE5NooygqKV37r7eH2opwqTTBQ";
const VECTOR_HANDOVER: &str = "bho1.eyJpc3MiOiIwMDAxMDIwMzA0MDUwNjA3MDgwOTBhMGIwYzBkMGUwZiIsImZyb20iOiJkNzVhOTgwMTgyYjEwYWI3ZDU0YmZlZDNjOTY0MDczYTBlZTE3MmYzZGFhNjIzMjVhZjAyMWE2OGY3MDc1MTFhIiwidG8iOiIzZDQwMTdjM2U4NDM4OTVhOTJiNzBhYTc0ZDFiN2ViYzljOTgyY2NmMmVjNDk2OGNjMGNkNTVmMTJhZjQ2NjBjIn0.YynPPvtWJnSQZ1G7NDBauOhuVlt3iOYUU7uztFN8wqz6UYDDPuBgS7wOs0v5Pi5Th_200xotIYaysD5jV124Cw";

#[test]
fn vector_keys_match_rfc8032_and_kid_is_fixed() {
    assert_eq!(key_a().verifying_key().to_hex(), PUBLIC_A);
    assert_eq!(key_b().verifying_key().to_hex(), PUBLIC_B);
    assert_eq!(key_a().kid().to_string(), VECTOR_KID_A);
    assert_eq!(key_b().kid().to_string(), VECTOR_KID_B);
    assert_eq!(
        VerifyingKey::from_hex(PUBLIC_A).unwrap().kid(),
        Kid::parse(VECTOR_KID_A).unwrap()
    );
}

#[test]
fn vector_assertion_bytes_are_fixed() {
    let key = key_a();
    let claims = claims(&key);
    assert_eq!(
        String::from_utf8(encode_payload(&claims)).unwrap(),
        VECTOR_PAYLOAD
    );
    let token = issue(&key, &claims).unwrap();
    assert_eq!(token.as_str(), VECTOR_ASSERTION);

    // 固定の文字列を、公開鍵だけを知る側が確かめて、同じ中身を読める。
    let mut app = App::new(vec![VerifyingKey::from_hex(PUBLIC_A).unwrap()]);
    app.expect(Nonce::parse(NONCE).unwrap(), at(0));
    assert_eq!(app.exchange(VECTOR_ASSERTION, at(1)).unwrap(), claims);
}

#[test]
fn vector_key_list_and_handover_bytes_are_fixed() {
    let (a, b) = (key_a(), key_b());
    let list = KeyList {
        iss: ISS.to_owned(),
        current: a.verifying_key(),
        next: Some(b.verifying_key()),
    };
    assert_eq!(list.sign(&a).unwrap(), VECTOR_KEY_LIST);
    assert_eq!(
        Handover::sign(ISS, &a, &b.verifying_key()).unwrap(),
        VECTOR_HANDOVER
    );

    let trusted = VerifyingKey::from_hex(PUBLIC_A).unwrap();
    assert_eq!(
        KeyList::verify(VECTOR_KEY_LIST, ISS, &trusted).unwrap(),
        list
    );
    let handover = Handover::verify(VECTOR_HANDOVER, ISS, &trusted).unwrap();
    assert_eq!(handover.to.to_hex(), PUBLIC_B);
}

// --- 引き換え: 通るもの・断るもの ---------------------------------------------

#[test]
fn exchange_accepts_a_valid_assertion_once() {
    let key = key_a();
    let mut app = App::new(vec![key.verifying_key()]);
    let claims = claims(&key);
    let token = issue(&key, &claims).unwrap();
    app.expect(claims.nonce, at(0));
    assert_eq!(app.exchange(token.as_str(), at(1)).unwrap(), claims);
    assert!(app.nonces.is_empty());
    // 使った nonce: 同じ証明の 2 回目は断る。
    assert_eq!(app.exchange(token.as_str(), at(2)), Err(VerifyError::Nonce));
}

#[test]
fn exchange_rejects_another_audience() {
    let key = key_a();
    let mut app = App::new(vec![key.verifying_key()]);
    for other in ["hub:b0b1b2b3b4b5b6b7", "alarm:a0a1a2a3a4a5a6a7"] {
        let mut claims = claims(&key);
        claims.aud = Audience::parse(other).unwrap();
        claims.perms.clear();
        assert_eq!(
            exchange_of(&mut app, &key, &claims),
            Err(VerifyError::WrongAudience)
        );
        // nonce より前で落ちた証明は、表の nonce を減らさない。
        assert_eq!(app.nonces.len(), 1);
        app.nonces = NonceTable::new(8);
    }
}

#[test]
fn exchange_rejects_another_issuer() {
    let key = key_a();
    let mut app = App::new(vec![key.verifying_key()]);
    let mut claims = claims(&key);
    claims.iss = "ffeeddccbbaa99887766554433221100".to_owned();
    assert_eq!(
        exchange_of(&mut app, &key, &claims),
        Err(VerifyError::WrongIssuer)
    );
    // 別の発行元の鍵で署名したもの（鍵が一覧に無い）。
    let other = key_b();
    assert_eq!(
        exchange_of(
            &mut App::new(vec![key.verifying_key()]),
            &other,
            &self::claims(&other)
        ),
        Err(VerifyError::BadSignature)
    );
}

#[test]
fn exchange_rejects_unknown_duplicate_and_missing_fields() {
    let payload = String::from_utf8(encode_payload(&claims(&key_a()))).unwrap();
    assert!(exchange_raw(&payload).is_ok(), "基準の payload は通る");

    // 知らない欄（方式を選ぶ欄を含む）。
    for extra in [r#""alg":"none""#, r#""exp":1900000000"#, r#""x":null"#] {
        let unknown = payload.replacen('{', &format!("{{{extra},"), 1);
        assert_eq!(exchange_raw(&unknown), Err(VerifyError::Payload), "{extra}");
    }
    // 重なった欄（同じ値でも、後の値で上書きする形でも断る）。
    let duplicate_same = payload.replacen(
        "\"role\":\"editor\"",
        "\"role\":\"editor\",\"role\":\"editor\"",
        1,
    );
    let duplicate_other = payload.replacen(
        "\"role\":\"editor\"",
        "\"role\":\"viewer\",\"role\":\"admin\"",
        1,
    );
    assert_ne!(duplicate_same, payload);
    assert_eq!(exchange_raw(&duplicate_same), Err(VerifyError::Payload));
    assert_eq!(exchange_raw(&duplicate_other), Err(VerifyError::Payload));
    // 欠けた欄。
    let missing = payload.replacen(",\"remember\":false", "", 1);
    assert_ne!(missing, payload);
    assert_eq!(exchange_raw(&missing), Err(VerifyError::Payload));
    // 型が違う・後ろに余りがある・オブジェクトでない。
    let wrong_type = payload.replacen("\"gen\":3", "\"gen\":\"3\"", 1);
    assert_eq!(exchange_raw(&wrong_type), Err(VerifyError::Payload));
    assert_eq!(
        exchange_raw(&format!("{payload}{{}}")),
        Err(VerifyError::Payload)
    );
    assert_eq!(exchange_raw("[]"), Err(VerifyError::Payload));
}

#[test]
fn exchange_rejects_invalid_field_values() {
    let payload = String::from_utf8(encode_payload(&claims(&key_a()))).unwrap();
    for (from, to, field) in [
        ("\"hub.users.read\"", "\"alarm.users.read\"", "perms"),
        ("\"hub.users.read\"", "\"hub\"", "perms"),
        ("\"name\":\"yamada\"", "\"name\":\"\"", "name"),
        ("\"name\":\"yamada\"", "\"name\":\"a\\nb\"", "name"),
        ("\"ttl\":120", "\"ttl\":0", "ttl"),
        ("\"sx\":1800028800", "\"sx\":1800000000", "sx"),
    ] {
        let changed = payload.replacen(from, to, 1);
        assert_ne!(changed, payload, "{from}");
        assert_eq!(
            exchange_raw(&changed),
            Err(VerifyError::InvalidField(InvalidField(field))),
            "{to}"
        );
    }
    // 文法に合わない aud・kid・nonce は、欄の型として読めない。
    for (from, to) in [
        ("\"aud\":\"hub:", "\"aud\":\"Hub:"),
        ("\"nonce\":\"f0", "\"nonce\":\"F0"),
    ] {
        let changed = payload.replacen(from, to, 1);
        assert_ne!(changed, payload);
        assert_eq!(exchange_raw(&changed), Err(VerifyError::Payload));
    }
}

#[test]
fn exchange_rejects_broken_signatures_and_forms() {
    let key = key_a();
    let claims = claims(&key);
    let token = issue(&key, &claims).unwrap().into_string();
    let try_token = |token: &str| {
        let mut app = App::new(vec![key.verifying_key()]);
        app.expect(claims.nonce, at(0));
        app.exchange(token, at(1))
    };
    assert!(try_token(&token).is_ok());

    let parts: Vec<&str> = token.split('.').collect();
    let flip = |s: &str, index: usize| {
        let mut bytes = s.as_bytes().to_vec();
        bytes[index] = if bytes[index] == b'A' { b'B' } else { b'A' };
        String::from_utf8(bytes).unwrap()
    };
    // 壊れた署名・書き換えた payload。
    let bad_signature = format!("{}.{}.{}", parts[0], parts[1], flip(parts[2], 10));
    let bad_payload = format!("{}.{}.{}", parts[0], flip(parts[1], 10), parts[2]);
    assert_eq!(try_token(&bad_signature), Err(VerifyError::BadSignature));
    assert_eq!(try_token(&bad_payload), Err(VerifyError::BadSignature));
    // 短い署名・余った区切り・足りない区切り・別の版・別の用途の先頭。
    let short_signature = format!(
        "{}.{}.{}",
        parts[0],
        parts[1],
        &parts[2][..parts[2].len() - 2]
    );
    assert_eq!(try_token(&short_signature), Err(VerifyError::Format));
    assert_eq!(try_token(&format!("{token}.x")), Err(VerifyError::Format));
    assert_eq!(
        try_token(&format!("{}.{}", parts[0], parts[1])),
        Err(VerifyError::Format)
    );
    assert_eq!(
        try_token(&token.replacen("bia1", "bia2", 1)),
        Err(VerifyError::Format)
    );
    assert_eq!(
        try_token(&token.replacen("bia1", "bkl1", 1)),
        Err(VerifyError::Format)
    );
    assert_eq!(try_token(""), Err(VerifyError::Format));
    // パディングつき・標準の base64 の文字。
    assert_eq!(try_token(&format!("{token}=")), Err(VerifyError::Encoding));
    assert_eq!(
        try_token(&format!("{}.{}+.{}", parts[0], parts[1], parts[2])),
        Err(VerifyError::Encoding)
    );
    // 上限を超える長さは、復号の前に断る。
    let long = format!("bia1.{}.{}", "A".repeat(MAX_TOKEN_LEN), parts[2]);
    assert_eq!(try_token(&long), Err(VerifyError::TooLong));
}

#[test]
fn signatures_do_not_cross_purposes() {
    // 鍵の一覧の署名を、証明の署名として使い回せない（用途ごとの前置き）。逆も同じ。
    let (a, b) = (key_a(), key_b());
    let list = KeyList {
        iss: ISS.to_owned(),
        current: a.verifying_key(),
        next: None,
    };
    let list_token = list.sign(&a).unwrap();
    let handover_token = Handover::sign(ISS, &a, &b.verifying_key()).unwrap();
    let as_assertion = list_token.replacen("bkl1", "bia1", 1);
    let mut app = App::new(vec![a.verifying_key()]);
    assert_eq!(
        app.exchange(&as_assertion, at(0)),
        Err(VerifyError::BadSignature)
    );

    let as_list = handover_token.replacen("bho1", "bkl1", 1);
    assert_eq!(
        KeyList::verify(&as_list, ISS, &a.verifying_key()),
        Err(VerifyError::BadSignature)
    );
    let as_handover = list_token.replacen("bkl1", "bho1", 1);
    assert_eq!(
        Handover::verify(&as_handover, ISS, &a.verifying_key()),
        Err(VerifyError::BadSignature)
    );
}

#[test]
fn exchange_rejects_kid_of_another_trusted_key() {
    // 一覧にある別の鍵の kid を名乗る（署名は通るが、名乗った鍵が署名した鍵と違う）。
    let (a, b) = (key_a(), key_b());
    let mut lying = claims(&a);
    lying.kid = b.kid();
    let token = seal_raw_payload(&a, &encode_payload(&lying));
    let mut app = App::new(vec![a.verifying_key(), b.verifying_key()]);
    app.expect(lying.nonce, at(0));
    assert_eq!(app.exchange(&token, at(1)), Err(VerifyError::KidMismatch));
    // issue は、鍵と違う kid を黙って直さない。
    assert_eq!(issue(&a, &lying), Err(IssueError::KidMismatch));
}

#[test]
fn exchange_rejects_unknown_used_and_expired_nonces() {
    let key = key_a();
    let claims = claims(&key);
    let token = issue(&key, &claims).unwrap();

    // 自分が出していない nonce。
    let mut app = App::new(vec![key.verifying_key()]);
    assert_eq!(app.exchange(token.as_str(), at(1)), Err(VerifyError::Nonce));
    app.expect(nonce(1), at(0));
    assert_eq!(app.exchange(token.as_str(), at(1)), Err(VerifyError::Nonce));
    assert_eq!(app.nonces.len(), 1, "別の nonce は残る");

    // 覚えておく間を過ぎた nonce。
    let mut app = App::new(vec![key.verifying_key()]);
    app.expect(claims.nonce, at(0));
    assert_eq!(
        app.exchange(token.as_str(), at(DEFAULT_TTL_SECS)),
        Err(VerifyError::Nonce)
    );
}

/// 同じアプリで 2 つのログインが並行しているとき、取り違えた応答（相手の要求の `nonce` の証明）は
/// 受けず、どちらの `nonce` も使い切らない。正しい組み合わせは、その後も通る。
#[test]
fn exchange_binds_the_nonce_to_its_own_request() {
    let key = key_a();
    let mut app = App::new(vec![key.verifying_key()]);
    let mut alice = claims(&key);
    alice.nonce = nonce(1);
    let mut bob = claims(&key);
    bob.sub = "bob".to_owned();
    bob.nonce = nonce(2);
    let alice_token = issue(&key, &alice).unwrap();
    let bob_token = issue(&key, &bob).unwrap();

    let alice_request = app.request(alice.nonce, at(0));
    let bob_request = app.request(bob.nonce, at(0));
    let joiner = joiner(&app.aud, &app.keys);

    // 取り違え: 相手の要求の証明は、表に未使用で残っている値でも断る。
    assert_eq!(
        joiner.verify_exchange(
            bob_token.as_str(),
            &alice_request,
            &mut app.nonces,
            at(1),
            at(1)
        ),
        Err(VerifyError::Nonce)
    );
    assert_eq!(
        joiner.verify_exchange(
            alice_token.as_str(),
            &bob_request,
            &mut app.nonces,
            at(1),
            at(1)
        ),
        Err(VerifyError::Nonce)
    );
    assert_eq!(
        app.nonces.len(),
        2,
        "取り違えた応答は、どの nonce も使い切らない"
    );

    // 正しい組み合わせは通り、それぞれ 1 回で使い切る。
    assert_eq!(
        joiner
            .verify_exchange(
                alice_token.as_str(),
                &alice_request,
                &mut app.nonces,
                at(2),
                at(2)
            )
            .unwrap()
            .sub,
        alice.sub
    );
    assert_eq!(app.nonces.len(), 1);
    assert_eq!(
        joiner.verify_exchange(
            alice_token.as_str(),
            &alice_request,
            &mut app.nonces,
            at(3),
            at(3)
        ),
        Err(VerifyError::Nonce)
    );
    assert_eq!(
        joiner
            .verify_exchange(
                bob_token.as_str(),
                &bob_request,
                &mut app.nonces,
                at(3),
                at(3)
            )
            .unwrap()
            .sub,
        "bob"
    );
    assert!(app.nonces.is_empty());
}

/// 見直しも同じ: 並行する別の要求（別のログイン）のために出した `nonce` の応答を、このセッションの
/// 見直しに結び付けない。
#[test]
fn refresh_binds_the_nonce_to_its_own_request() {
    let key = key_a();
    let mut app = App::new(vec![key.verifying_key()]);
    let previous = claims(&key);
    let mut renewed = previous.clone();
    renewed.nonce = nonce(2);
    let mut other = previous.clone();
    other.nonce = nonce(3);
    let renewed_token = issue(&key, &renewed).unwrap();
    let other_token = issue(&key, &other).unwrap();

    let refresh_request = app.request(renewed.nonce, at(60));
    let other_request = app.request(other.nonce, at(60));
    let joiner = joiner(&app.aud, &app.keys);

    assert_eq!(
        joiner.verify_refresh(
            other_token.as_str(),
            &previous,
            &refresh_request,
            &mut app.nonces,
            at(61),
            at(61)
        ),
        Err(VerifyError::Nonce)
    );
    assert_eq!(app.nonces.len(), 2);
    assert!(joiner
        .verify_refresh(
            renewed_token.as_str(),
            &previous,
            &refresh_request,
            &mut app.nonces,
            at(61),
            at(61)
        )
        .is_ok());
    assert!(joiner
        .verify_exchange(
            other_token.as_str(),
            &other_request,
            &mut app.nonces,
            at(61),
            at(61)
        )
        .is_ok());
}

#[test]
fn exchange_rejects_after_ttl_on_the_monotonic_clock() {
    let key = key_a();
    let claims = claims(&key);
    let token = issue(&key, &claims).unwrap();
    let keys = [key.verifying_key()];
    let redeem = |received: u64, now: u64| {
        // nonce を覚えておく間は長くして、ttl だけを見る。
        let mut nonces = NonceTable::new(8);
        let request = nonces
            .remember(claims.nonce, at(0), Duration::from_secs(u64::MAX))
            .unwrap();
        joiner(&aud(), &keys).verify_exchange(
            token.as_str(),
            &request,
            &mut nonces,
            at(received),
            at(now),
        )
    };
    // 受け取ってから ttl 秒ちょうどまでは通り、過ぎたら断る。iat（発行元の時計）とは比べない。
    assert!(redeem(500, 500 + DEFAULT_TTL_SECS).is_ok());
    assert_eq!(
        redeem(500, 500 + DEFAULT_TTL_SECS + 1),
        Err(VerifyError::Expired)
    );
    assert!(redeem(10_000_000_000, 10_000_000_001).is_ok());
}

#[test]
fn exchange_rejects_roles_outside_the_allowed_list() {
    let key = key_a();
    let mut app = App::new(vec![key.verifying_key()]);
    let mut claims = claims(&key);
    claims.role = "operator".to_owned();
    assert_eq!(
        exchange_of(&mut app, &key, &claims),
        Err(VerifyError::RoleNotAllowed)
    );
}

#[test]
fn nonce_table_is_bounded_and_forgets_expired_entries() {
    let mut table = NonceTable::new(2);
    let lifetime = Duration::from_secs(120);
    table.remember(nonce(1), at(0), lifetime).unwrap();
    assert_eq!(
        table.remember(nonce(1), at(1), lifetime).unwrap_err(),
        NonceTableFull
    );
    table.remember(nonce(2), at(1), lifetime).unwrap();
    assert_eq!(
        table.remember(nonce(3), at(2), lifetime).unwrap_err(),
        NonceTableFull
    );
    // 期限の切れたものは、次に覚えるときに捨てる。
    table.remember(nonce(3), at(120), lifetime).unwrap();
    assert_eq!(table.len(), 2);
}

/// 後始末: 確かめに通らずに終わった要求の控えを外すと、枠が空く。外した値の応答は、後から届いても
/// 受けない（1 回限りは崩れない）。使い切った後・2 回目の後始末は何もしない。
#[test]
fn a_released_request_frees_its_slot_and_is_never_accepted() {
    let key = key_a();
    let keys = [key.verifying_key()];
    let claims = claims(&key);
    let token = issue(&key, &claims).unwrap();
    let lifetime = Duration::from_secs(DEFAULT_TTL_SECS);
    let mut table = NonceTable::new(1);

    // 外すと、容量 1 の表に次の要求が入る。別の要求の控えで外しても、ほかの値は消えない。
    let abandoned = table.remember(claims.nonce, at(0), lifetime).unwrap();
    assert_eq!(
        table.remember(nonce(2), at(1), lifetime).unwrap_err(),
        NonceTableFull
    );
    table.release(&abandoned);
    assert!(table.is_empty());
    let other = table.remember(nonce(2), at(1), lifetime).unwrap();
    table.release(&abandoned);
    assert_eq!(table.len(), 1);

    // 外した要求の応答は、後から届いても受けない。並んでいる別の要求の値も減らさない。
    let verify = |request: &PendingRequest, table: &mut NonceTable| {
        joiner(&aud(), &keys).verify_exchange(token.as_str(), request, table, at(2), at(2))
    };
    assert_eq!(verify(&abandoned, &mut table), Err(VerifyError::Nonce));
    assert_eq!(table.len(), 1);
    table.release(&other);

    // 使い切った値は、後始末の後も、もう一度は通らない。
    let used = table.remember(claims.nonce, at(3), lifetime).unwrap();
    assert!(verify(&used, &mut table).is_ok());
    table.release(&used);
    assert!(table.is_empty());
    assert_eq!(verify(&used, &mut table), Err(VerifyError::Nonce));
}

#[test]
fn issue_rejects_invalid_claims_and_oversized_tokens() {
    let key = key_a();
    let mut bad = claims(&key);
    bad.perms.push("alarm.read".to_owned());
    assert_eq!(
        issue(&key, &bad),
        Err(IssueError::InvalidField(InvalidField("perms")))
    );
    let mut big = claims(&key);
    big.perms = (0..400).map(|i| format!("hub.resource_{i}.read")).collect();
    assert_eq!(issue(&key, &big), Err(IssueError::TooLong));
}

/// `max_assertion_len` は、ほかの欄が文法の上限いっぱいの証明の長さとちょうど同じ。権限を 1 バイト
/// ずつ伸ばすと、見積もりが上限以下の間は署名でき、超えたところで `TooLong` になる。
#[test]
fn max_assertion_len_is_the_length_of_the_longest_assertion() {
    let key = key_a();
    let aud = aud();
    let longest = |perms: &[String]| {
        let mut claims = crate::assertion::longest_claims(&aud, perms);
        claims.kid = key.kid();
        // `sx` は `auth_time` より後（桁数は同じ 20 桁のまま）。
        claims.auth_time = u64::MAX - 1;
        claims
    };
    let perms = vec!["hub.users.read".to_owned(), "hub.audit.read".to_owned()];
    let assertion = issue(&key, &longest(&perms)).expect("the longest claims are valid");
    assert_eq!(assertion.as_str().len(), max_assertion_len(&aud, &perms));
    // ふつうの証明は、見積もりより短い。
    let mut usual = claims(&key);
    usual.perms = perms.clone();
    assert!(issue(&key, &usual).unwrap().as_str().len() < max_assertion_len(&aud, &perms));

    // 境界: 見積もりが上限を初めて超える長さを探し、その手前は署名でき、そこでは `TooLong`。
    let one = |len: usize| vec![format!("hub.{}", "a".repeat(len))];
    let over = (1..4000)
        .find(|len| max_assertion_len(&aud, &one(*len)) > MAX_TOKEN_LEN)
        .expect("the limit is reached");
    assert!(over > 1);
    let fits = issue(&key, &longest(&one(over - 1))).expect("within the limit");
    assert_eq!(fits.as_str().len(), max_assertion_len(&aud, &one(over - 1)));
    assert!(fits.as_str().len() <= MAX_TOKEN_LEN);
    assert_eq!(issue(&key, &longest(&one(over))), Err(IssueError::TooLong));
}

#[test]
fn weak_and_malformed_public_keys_are_rejected() {
    // 位数の小さい点（中立の元）。
    let mut identity = [0u8; 32];
    identity[0] = 1;
    assert!(VerifyingKey::from_bytes(&identity).is_err());
    assert!(VerifyingKey::from_hex(&PUBLIC_A.to_uppercase()).is_err());
    assert!(VerifyingKey::from_hex(&PUBLIC_A[..62]).is_err());
    assert!(Kid::parse("00").is_err());
}

#[test]
fn debug_output_hides_secrets() {
    let key = key_a();
    let claims = claims(&key);
    let token = issue(&key, &claims).unwrap();
    let debug = format!("{key:?} {claims:?} {token:?} {:?}", claims.nonce);
    assert!(!debug.contains(NONCE), "{debug}");
    assert!(!debug.contains(&SEED_A[..16]), "{debug}");
    assert!(!debug.contains(&token.as_str()[..24]), "{debug}");
    assert!(!debug.contains("yamada"), "{debug}");
    assert!(debug.contains(&key.kid().to_string()));
}

// --- 鍵の一覧と鎖 -------------------------------------------------------------

#[test]
fn key_list_is_verified_against_the_pinned_key_and_issuer() {
    let (a, b) = (key_a(), key_b());
    let list = KeyList {
        iss: ISS.to_owned(),
        current: a.verifying_key(),
        next: Some(b.verifying_key()),
    };
    let token = list.sign(&a).unwrap();
    let verified = KeyList::verify(&token, ISS, &a.verifying_key()).unwrap();
    assert_eq!(verified.keys(), vec![a.verifying_key(), b.verifying_key()]);

    assert_eq!(
        KeyList::verify(
            &token,
            "ffeeddccbbaa99887766554433221100",
            &a.verifying_key()
        ),
        Err(VerifyError::WrongIssuer)
    );
    assert_eq!(
        KeyList::verify(&token, ISS, &b.verifying_key()),
        Err(VerifyError::BadSignature)
    );
    // 今の鍵でない鍵では署名できない。
    assert_eq!(list.sign(&b), Err(IssueError::WrongSigningKey));
    // `next` の欄は欠かせない（無いときは null と書く）。
    let none = KeyList { next: None, ..list };
    let none_token = none.sign(&a).unwrap();
    assert_eq!(
        KeyList::verify(&none_token, ISS, &a.verifying_key())
            .unwrap()
            .keys(),
        vec![a.verifying_key()]
    );
}

#[test]
fn handover_chain_catches_up_and_breaks_when_cut() {
    let (a, b, c) = (key_a(), key_b(), key_c());
    let chain = vec![
        Handover::sign(ISS, &a, &b.verifying_key()).unwrap(),
        Handover::sign(ISS, &b, &c.verifying_key()).unwrap(),
    ];
    let list = KeyList {
        iss: ISS.to_owned(),
        current: c.verifying_key(),
        next: None,
    }
    .sign(&c)
    .unwrap();

    // 作り直しを 2 回逃したアプリが、最後に信じた鍵 A から追いつく。
    let caught_up = KeyList::verify_with_chain(&list, ISS, &a.verifying_key(), &chain).unwrap();
    assert_eq!(caught_up.current, c.verifying_key());
    assert_eq!(
        follow_chain(ISS, &b.verifying_key(), &chain[1..]).unwrap(),
        c.verifying_key()
    );
    assert_eq!(
        follow_chain::<String>(ISS, &a.verifying_key(), &[]).unwrap(),
        a.verifying_key()
    );

    // 途切れた鎖（1 段抜け）・順が違う鎖・別の発行元の鎖は断る。
    assert_eq!(
        KeyList::verify_with_chain(&list, ISS, &a.verifying_key(), &chain[1..]),
        Err(VerifyError::BadSignature)
    );
    let reversed: Vec<&String> = chain.iter().rev().collect();
    assert_eq!(
        follow_chain(ISS, &a.verifying_key(), &reversed),
        Err(VerifyError::BadSignature)
    );
    assert_eq!(
        follow_chain(
            "ffeeddccbbaa99887766554433221100",
            &a.verifying_key(),
            &chain
        ),
        Err(VerifyError::WrongIssuer)
    );
    // 漏れたときの作り直しは引き継ぎを作らない: A を信じるアプリは、C の一覧に着けない。
    assert_eq!(
        KeyList::verify_with_chain::<String>(&list, ISS, &a.verifying_key(), &[]),
        Err(VerifyError::BadSignature)
    );

    // 発行元の側: 指定した kid から今の鍵までの鎖。
    let keys = [a.verifying_key(), b.verifying_key(), c.verifying_key()];
    assert_eq!(chain_from(&keys, &chain, &a.kid()), Some(&chain[..]));
    assert_eq!(chain_from(&keys, &chain, &b.kid()), Some(&chain[1..]));
    assert_eq!(chain_from(&keys, &chain, &c.kid()), Some(&chain[2..]));
    assert_eq!(
        chain_from(&keys, &chain, &SigningKey::from_seed(&[9; 32]).kid()),
        None
    );
    assert_eq!(chain_from(&keys[1..], &chain, &b.kid()), None);
}

// --- 発行元の見直しと、場面 ①〜④ ----------------------------------------------

#[test]
fn review_renews_with_current_grants_and_carries_over_the_deadline() {
    let key = key_a();
    let previous = claims(&key);
    let token = issue(&key, &previous).unwrap();
    let keys = [key.verifying_key()];

    let candidate = open_for_review(token.as_str(), ISS, &keys, &aud()).unwrap();
    assert_eq!(candidate.sub(), previous.sub);
    let renewal = candidate.decide(state(3, 1, AUTH_TIME + 3600)).unwrap();
    let renewed = renewal.claims(&key, fresh(nonce(2), AUTH_TIME + 3600));

    // 今のロール・権限に入れ替わり、auth_time・sx・remember などは前のまま（sx は延びない）。
    assert_eq!(renewed.role, "viewer");
    assert_eq!(renewed.perms, ["hub.users.read"]);
    assert_eq!(renewed.nonce, nonce(2));
    assert_eq!(renewed.iat, AUTH_TIME + 3600);
    assert_eq!(
        (
            &renewed.iss,
            &renewed.aud,
            &renewed.sub,
            renewed.generation,
            renewed.igen
        ),
        (
            &previous.iss,
            &previous.aud,
            &previous.sub,
            previous.generation,
            previous.igen
        )
    );
    assert_eq!(
        (renewed.auth_time, renewed.sx, renewed.remember),
        (previous.auth_time, previous.sx, previous.remember)
    );

    // 見直しを重ねても sx は動かない。
    let second = renewal
        .issue(&key, fresh(nonce(3), AUTH_TIME + 7200))
        .unwrap();
    let again = open_for_review(second.as_str(), ISS, &keys, &aud())
        .unwrap()
        .decide(state(3, 1, AUTH_TIME + 7300))
        .unwrap()
        .claims(&key, fresh(nonce(4), AUTH_TIME + 7300));
    assert_eq!(again.sx, previous.sx);
    assert_eq!(again.auth_time, previous.auth_time);
}

#[test]
fn review_rejects_another_apps_audience_issuer_and_forged_tokens() {
    let key = key_a();
    let token = issue(&key, &claims(&key)).unwrap();
    let keys = [key.verifying_key()];

    // 別のアプリ（別の資格の登録）が、この証明で見直しを頼む。
    for other in ["alarm:a0a1a2a3a4a5a6a7", "hub:b0b1b2b3b4b5b6b7"] {
        let registered = Audience::parse(other).unwrap();
        assert_eq!(
            open_for_review(token.as_str(), ISS, &keys, &registered).unwrap_err(),
            Revoked::Audience
        );
    }
    assert_eq!(
        open_for_review(
            token.as_str(),
            "ffeeddccbbaa99887766554433221100",
            &keys,
            &aud()
        )
        .unwrap_err(),
        Revoked::Invalid(VerifyError::WrongIssuer)
    );
    let forged = issue(&key_b(), &claims(&key_b())).unwrap();
    assert_eq!(
        open_for_review(forged.as_str(), ISS, &keys, &aud()).unwrap_err(),
        Revoked::Invalid(VerifyError::BadSignature)
    );
    // 利用者がいない・無効。
    let gone = IssuerState {
        auth_epoch: None,
        igen: 1,
        now: AUTH_TIME + 60,
    };
    assert_eq!(
        open_for_review(token.as_str(), ISS, &keys, &aud())
            .unwrap()
            .decide(gone)
            .unwrap_err(),
        Revoked::Account
    );
}

/// 場面 ①: 予定した鍵の更新をまたぐ。前の証明は退いた鍵で確かめ、新しい証明は今の鍵で出す。
#[test]
fn scenario_1_session_continues_across_a_planned_key_rotation() {
    let (old, new) = (key_a(), key_b());
    // 更新の前: 参加のアプリは「今の鍵 = old、次の鍵 = new」の一覧を固定している。
    let list_before = KeyList {
        iss: ISS.to_owned(),
        current: old.verifying_key(),
        next: Some(new.verifying_key()),
    };
    let mut app = App::new(list_before.keys());
    let first = claims(&old);
    let first_token = issue(&old, &first).unwrap();
    app.expect(first.nonce, at(0));
    let session = app.exchange(first_token.as_str(), at(1)).unwrap();

    // 発行元が鍵を更新する（old は退き、見直しの確かめにだけ使う）。
    let issuer_keys = [new.verifying_key(), old.verifying_key()];
    let renewal = open_for_review(first_token.as_str(), ISS, &issuer_keys, &aud())
        .unwrap()
        .decide(state(3, 1, AUTH_TIME + 120))
        .unwrap();
    let second_token = renewal
        .issue(&new, fresh(nonce(2), AUTH_TIME + 120))
        .unwrap();

    // 参加のアプリは、次の鍵として知っていた new の署名を確かめられる。セッションは続く。
    app.expect(nonce(2), at(120));
    let refreshed = app
        .refresh(second_token.as_str(), &session, at(121))
        .unwrap();
    assert_eq!(refreshed.kid, new.kid());
    assert_eq!(refreshed.sx, session.sx);

    // 更新の後の一覧には、引き継ぎの鎖で追いつける。退いた鍵は新しい引き換えには使えない。
    let handover = Handover::sign(ISS, &old, &new.verifying_key()).unwrap();
    let list_after = KeyList {
        iss: ISS.to_owned(),
        current: new.verifying_key(),
        next: None,
    }
    .sign(&new)
    .unwrap();
    let pinned =
        KeyList::verify_with_chain(&list_after, ISS, &old.verifying_key(), &[handover]).unwrap();
    let mut app = App::new(pinned.keys());
    assert_eq!(
        exchange_of(&mut app, &old, &claims(&old)),
        Err(VerifyError::BadSignature)
    );
}

/// 場面 ②: 発行元が ttl より長く止まって復旧。上限の内なら、ttl の切れた前の証明で見直しが通る。
#[test]
fn scenario_2_refresh_succeeds_after_an_outage_longer_than_ttl() {
    let key = key_a();
    let policy = RefreshPolicy::default();
    let mut app = App::new(vec![key.verifying_key()]);
    let first = claims(&key);
    let first_token = issue(&key, &first).unwrap();
    app.expect(first.nonce, at(0));
    let session = app.exchange(first_token.as_str(), at(0)).unwrap();
    let mut refresh = RefreshState::new(at(0), at(EIGHT_HOURS), session.remember);

    // 60 秒までは通す。過ぎた最初の要求で見直しに出るが、発行元に届かない → 最後の証明のまま通す。
    assert_eq!(policy.decide(&refresh, at(59)), RefreshDecision::Pass);
    assert_eq!(policy.decide(&refresh, at(60)), RefreshDecision::Refresh);
    assert_eq!(
        policy.apply(&mut refresh, RefreshOutcome::Unreachable, at(60)),
        RefreshAction::PassWithLast
    );
    // 次の試みまで間を置く（要求のたびに待たせない）。
    assert_eq!(policy.decide(&refresh, at(65)), RefreshDecision::Pass);
    assert_eq!(policy.decide(&refresh, at(70)), RefreshDecision::Refresh);
    assert_eq!(
        policy.apply(&mut refresh, RefreshOutcome::Unreachable, at(70)),
        RefreshAction::PassWithLast
    );
    assert_eq!(
        refresh.last_verified,
        at(0),
        "届かない間は、見直しの時刻を進めない"
    );

    // 30 分後に復旧。前の証明の ttl（120 秒）はとうに切れているが、見直しは iat・ttl を見ない。
    let outage = 30 * 60;
    assert!(outage > first.ttl);
    assert_eq!(
        policy.decide(&refresh, at(outage)),
        RefreshDecision::Refresh
    );
    let renewal = open_for_review(first_token.as_str(), ISS, &[key.verifying_key()], &aud())
        .unwrap()
        .decide(state(3, 1, AUTH_TIME + outage))
        .unwrap();
    let second_token = renewal
        .issue(&key, fresh(nonce(2), AUTH_TIME + outage))
        .unwrap();
    app.expect(nonce(2), at(outage));
    let refreshed = app
        .refresh(second_token.as_str(), &session, at(outage))
        .unwrap();
    assert_eq!(
        policy.apply(&mut refresh, RefreshOutcome::Renewed, at(outage)),
        RefreshAction::Replace
    );
    // 今の権限に更新される。
    assert_eq!(refreshed.role, "viewer");
    assert_eq!(refresh.last_verified, at(outage));
    assert_eq!(refresh.last_unreachable, None);
    assert_eq!(
        policy.decide(&refresh, at(outage + 30)),
        RefreshDecision::Pass
    );

    // 前の証明そのものは、新しい引き換えにはもう使えない（nonce は使い切り）。
    assert_eq!(
        app.exchange(first_token.as_str(), at(outage)),
        Err(VerifyError::Nonce)
    );
}

#[test]
fn scenario_2_sessions_past_the_outage_limit_or_expiry_are_ended_by_the_app() {
    let policy = RefreshPolicy::default();
    let day = 24 * 60 * 60;
    // 通常のセッション: 期限まで通し、期限で切る。
    let normal = RefreshState {
        last_unreachable: Some(at(EIGHT_HOURS - 5)),
        ..RefreshState::new(at(0), at(EIGHT_HOURS), false)
    };
    assert_eq!(
        policy.decide(&normal, at(EIGHT_HOURS - 1)),
        RefreshDecision::Pass
    );
    assert_eq!(
        policy.decide(&normal, at(EIGHT_HOURS)),
        RefreshDecision::End
    );
    // 「保持」のセッション: 最後に成功した見直しから 24 時間で切る（期限は 30 日でも）。
    let remembered = RefreshState {
        last_unreachable: Some(at(day - 5)),
        ..RefreshState::new(at(0), at(30 * day), true)
    };
    assert_eq!(policy.decide(&remembered, at(day)), RefreshDecision::Pass);
    assert_eq!(
        policy.decide(&remembered, at(day + 1)),
        RefreshDecision::End
    );
    // 上限は通常のセッションには掛からない。
    let long_normal = RefreshState::new(at(0), at(30 * day), false);
    assert_eq!(
        policy.decide(&long_normal, at(day + 1)),
        RefreshDecision::Refresh
    );
}

/// 上限の直前に出した見直しの応答が、期限の後に返ったとき: 結果が何でもセッションを切り、状態は
/// 変えない（`Renewed` で `last_verified` を進めて生き返らせない・`Unreachable` で通さない）。
#[test]
fn responses_arriving_after_the_limit_end_the_session() {
    let policy = RefreshPolicy::default();
    let day = 24 * 60 * 60;
    let outcomes = [
        RefreshOutcome::Renewed,
        RefreshOutcome::Unreachable,
        RefreshOutcome::Unverifiable,
        RefreshOutcome::Revoked,
    ];

    // 通常のセッション: 期限の 1 秒前に出して、期限ちょうどに応答が返る。
    for outcome in outcomes {
        let mut normal = RefreshState::new(at(0), at(EIGHT_HOURS), false);
        let before = normal;
        assert_eq!(
            policy.decide(&normal, at(EIGHT_HOURS - 1)),
            RefreshDecision::Refresh
        );
        assert_eq!(
            policy.apply(&mut normal, outcome, at(EIGHT_HOURS)),
            RefreshAction::End,
            "{outcome:?}"
        );
        assert_eq!(normal, before, "{outcome:?}: 状態は変えない");
    }

    // 「保持」のセッション: 止まっている間の上限（24 時間）ちょうどに出して、過ぎてから返る。
    for outcome in outcomes {
        let mut remembered = RefreshState::new(at(0), at(30 * day), true);
        let before = remembered;
        assert_eq!(
            policy.decide(&remembered, at(day)),
            RefreshDecision::Refresh
        );
        assert_eq!(
            policy.apply(&mut remembered, outcome, at(day + 1)),
            RefreshAction::End,
            "{outcome:?}"
        );
        assert_eq!(remembered, before, "{outcome:?}: 状態は変えない");
        assert_eq!(
            policy.decide(&remembered, at(day + 2)),
            RefreshDecision::End
        );
    }

    // 上限の内側で返った応答は、これまでどおり。
    let mut remembered = RefreshState::new(at(0), at(30 * day), true);
    assert_eq!(
        policy.apply(&mut remembered, RefreshOutcome::Renewed, at(day)),
        RefreshAction::Replace
    );
    assert_eq!(remembered.last_verified, at(day));
}

#[test]
fn unverifiable_responses_reject_the_request_without_recovering() {
    let policy = RefreshPolicy::default();
    let mut refresh = RefreshState::new(at(0), at(EIGHT_HOURS), false);
    policy.apply(&mut refresh, RefreshOutcome::Unreachable, at(60));
    let before = refresh;
    // ④ 確かめられない応答: その要求を断る。状態は変えない（復旧とみなさない・「届かない」とも混ぜない）。
    assert_eq!(
        policy.apply(&mut refresh, RefreshOutcome::Unverifiable, at(100)),
        RefreshAction::Reject
    );
    assert_eq!(refresh, before);
    assert_eq!(policy.decide(&refresh, at(101)), RefreshDecision::Refresh);
    // ② はっきりした失効: 切る。
    assert_eq!(
        policy.apply(&mut refresh, RefreshOutcome::Revoked, at(101)),
        RefreshAction::End
    );

    // 見直しで返った証明が、引き継ぐはずの欄を変えていれば「確かめられない」。
    let key = key_a();
    let mut app = App::new(vec![key.verifying_key()]);
    let previous = claims(&key);
    for (field, change) in [
        ("sub", (|c: &mut Claims| c.sub.push('0')) as fn(&mut Claims)),
        ("auth_time", |c| c.auth_time += 1),
        ("sx", |c| c.sx += EIGHT_HOURS),
        ("remember", |c| c.remember = true),
    ] {
        let mut changed = Claims {
            nonce: nonce(7),
            ..previous.clone()
        };
        change(&mut changed);
        let token = issue(&key, &changed).unwrap();
        app.expect(nonce(7), at(0));
        assert_eq!(
            app.refresh(token.as_str(), &previous, at(1)),
            Err(VerifyError::NotCarriedOver(field))
        );
    }
}

/// 場面 ③: 明示的な失効（gen を進める・igen が進む・漏れたときの鍵の作り直し）。
#[test]
fn scenario_3_explicit_revocation_ends_the_session_at_the_next_refresh() {
    let key = key_a();
    let token = issue(&key, &claims(&key)).unwrap();
    let keys = [key.verifying_key()];
    let now = AUTH_TIME + 300;
    let review = |state: IssuerState| {
        open_for_review(token.as_str(), ISS, &keys, &aud())
            .unwrap()
            .decide(state)
            .map(|_| ())
    };
    assert_eq!(review(state(3, 1, now)), Ok(()));
    // gen（auth_epoch）が進んだ: パスワードの変更・無効化・強制ログアウト。
    assert_eq!(review(state(4, 1, now)), Err(Revoked::Generation));
    // igen が進んだ: DB の復元で auth_epoch が巻き戻っても（同じ sub・gen でも）見直せない。
    assert_eq!(review(state(3, 2, now)), Err(Revoked::IssuerGeneration));
    // 漏れたときの鍵の作り直し: 前の鍵は一覧に残さないので、前の証明は確かめられない。
    let replaced = [key_b().verifying_key()];
    assert_eq!(
        open_for_review(token.as_str(), ISS, &replaced, &aud()).unwrap_err(),
        Revoked::Invalid(VerifyError::BadSignature)
    );
    // 参加のアプリは、失効の答えでセッションを切る。
    let policy = RefreshPolicy::default();
    let mut refresh = RefreshState::new(at(0), at(EIGHT_HOURS), false);
    assert_eq!(
        policy.apply(&mut refresh, RefreshOutcome::Revoked, at(300)),
        RefreshAction::End
    );
}

/// 場面 ④: sx を過ぎたら見直しは失効（期限）。見直しを重ねても sx は延びない。
#[test]
fn scenario_4_refresh_is_refused_once_sx_has_passed() {
    let key = key_a();
    let keys = [key.verifying_key()];
    let first = claims(&key);
    let sx = first.sx;
    let mut token = issue(&key, &first).unwrap();

    // sx の直前まで、1 時間ごとに見直しを重ねる。
    for hour in 1..8u8 {
        let now = AUTH_TIME + u64::from(hour) * 3600;
        let renewal = open_for_review(token.as_str(), ISS, &keys, &aud())
            .unwrap()
            .decide(state(3, 1, now))
            .unwrap();
        token = renewal.issue(&key, fresh(nonce(hour), now)).unwrap();
    }
    let review = |now: u64| {
        open_for_review(token.as_str(), ISS, &keys, &aud())
            .unwrap()
            .decide(state(3, 1, now))
            .map(|renewal| renewal.claims(&key, fresh(nonce(9), now)).sx)
    };
    assert_eq!(review(sx - 1), Ok(sx));
    assert_eq!(review(sx), Err(Revoked::Expired));
    assert_eq!(review(sx + 1), Err(Revoked::Expired));
    // 「保持」でも同じ（sx が長いだけ）。
    let remembered = Claims {
        remember: true,
        sx: Claims::initial_sx(AUTH_TIME, 30 * 24 * 3600),
        ..claims(&key)
    };
    let token = issue(&key, &remembered).unwrap();
    let review = |now: u64| {
        open_for_review(token.as_str(), ISS, &keys, &aud())
            .unwrap()
            .decide(state(3, 1, now))
            .map(|renewal| renewal.claims(&key, fresh(nonce(9), now)).remember)
    };
    assert_eq!(review(remembered.sx - 1), Ok(true));
    assert_eq!(review(remembered.sx), Err(Revoked::Expired));
}
