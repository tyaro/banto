//! 証明の形 `bia1.<payload>.<署名>`（ADR-0042 決定 §4）。
//!
//! `bia1` が版と方式（Ed25519）を表し、証明の中に方式を選ぶ欄は無い。payload は JSON の
//! オブジェクトで、知らない欄・重なった欄・欠けた欄は断る（欄を足すときは版を上げる）。

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::encoding::{hex_decode, hex_encode, is_hex_id, is_segment};
use crate::error::{InvalidField, IssueError, VerifyError};
use crate::key::{Kid, SigningKey, VerifyingKey};
use crate::token::{self, Kind};

const ASSERTION: Kind = Kind {
    prefix: "bia1",
    context: "banto-identity-assertion-v1",
};

/// 引き換えに使える秒数（`ttl`）の既定（ADR-0042「オーナーの決定」8）。
pub const DEFAULT_TTL_SECS: u64 = 120;

const MAX_SUB_LEN: usize = 64;
const MAX_NAME_CHARS: usize = 128;
const MAX_DISPLAY_NAME_CHARS: usize = 256;
const MAX_ROLE_LEN: usize = 64;

/// 宛先 `<アプリの種類>:<インスタンスの id>`。種類は `[a-z][a-z0-9_]*`、id は小文字の 16 進
/// （8〜32 バイト）。種類の一覧は持たない（下流のもの）。
#[derive(Clone, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Audience {
    kind: String,
    instance: String,
}

impl Audience {
    pub fn new(kind: &str, instance: &str) -> Result<Self, InvalidField> {
        if !is_segment(kind) || !is_hex_id(instance) {
            return Err(InvalidField("aud"));
        }
        Ok(Self {
            kind: kind.to_owned(),
            instance: instance.to_owned(),
        })
    }

    pub fn parse(s: &str) -> Result<Self, InvalidField> {
        let (kind, instance) = s.split_once(':').ok_or(InvalidField("aud"))?;
        Self::new(kind, instance)
    }

    /// アプリの種類。権限の名前の先頭の区切りと同じ。
    pub fn kind(&self) -> &str {
        &self.kind
    }

    pub fn instance(&self) -> &str {
        &self.instance
    }
}

impl fmt::Display for Audience {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.kind, self.instance)
    }
}

impl TryFrom<String> for Audience {
    type Error = InvalidField;
    fn try_from(s: String) -> Result<Self, Self::Error> {
        Self::parse(&s)
    }
}

impl From<Audience> for String {
    fn from(aud: Audience) -> Self {
        aud.to_string()
    }
}

/// 使い捨ての値（128 ビット）。乱数は呼び出し側が OS から取って渡す。文字列では小文字の 16 進 32 桁。
///
/// `Debug` に中身を出さない（ログ・監査に入れない値）。
#[derive(Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Nonce([u8; 16]);

impl Nonce {
    pub fn from_bytes(bytes: [u8; 16]) -> Self {
        Self(bytes)
    }

    pub fn parse(s: &str) -> Result<Self, InvalidField> {
        hex_decode(s).map(Self).ok_or(InvalidField("nonce"))
    }

    /// 発行元への要求に添える文字列。
    pub fn to_hex(&self) -> String {
        hex_encode(&self.0)
    }
}

impl fmt::Debug for Nonce {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Nonce(..)")
    }
}

impl TryFrom<String> for Nonce {
    type Error = InvalidField;
    fn try_from(s: String) -> Result<Self, Self::Error> {
        Self::parse(&s)
    }
}

impl From<Nonce> for String {
    fn from(nonce: Nonce) -> Self {
        nonce.to_hex()
    }
}

/// 証明の payload（ADR-0042 決定 §4 の欄の表）。欄の並びが、署名する JSON の並びになる。
///
/// 時刻（`auth_time`・`sx`・`iat`）は発行元の時計の Unix 秒。参加の側はどれも自分の時計と比べない。
/// `Debug` には、見分けに要る欄（`iss`・`kid`・`aud`・`sub`）だけを出す。
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Claims {
    /// 発行元の id（小文字の 16 進、8〜32 バイト）。
    pub iss: String,
    /// 署名した鍵の id。
    pub kid: Kid,
    /// 宛先。
    pub aud: Audience,
    /// 参加のアプリが要求に添えた使い捨ての値。
    pub nonce: Nonce,
    /// 変わらない id（`users.account_uid`）。監査の鍵。認可の入力にしない（例外は「この行の書き手は
    /// 自分か」だけ。ADR-0042 の追記、Issue #1365）。
    pub sub: String,
    /// 利用者名。
    pub name: String,
    /// 表示名（空でもよい）。
    pub dn: String,
    /// この宛先でのロール。
    pub role: String,
    /// この宛先の権限（名前の先頭の区切りが `aud` の種類と同じもの）。
    pub perms: Vec<String>,
    /// 発行元の `users.auth_epoch`。
    #[serde(rename = "gen")]
    pub generation: u64,
    /// 発行元の世代（DB の外に持つ数）。
    pub igen: u64,
    /// パスワードを確かめた時刻。
    pub auth_time: u64,
    /// 見直しの打ち切り時刻。見直しで延びない。
    pub sx: u64,
    /// 出した時刻。
    pub iat: u64,
    /// 引き換えに使える秒数。
    pub ttl: u64,
    /// 「保持」のログインか。
    pub remember: bool,
}

impl Claims {
    /// 最初の引き換えのときの `sx`: `auth_time`＋セッションの最長の期限。
    pub fn initial_sx(auth_time: u64, max_session_secs: u64) -> u64 {
        auth_time.saturating_add(max_session_secs)
    }

    /// 欄の文法（長さと文字）。署名するときと、署名を確かめて読んだ後の両方で見る。
    pub fn validate(&self) -> Result<(), InvalidField> {
        fn printable(s: &str, max_chars: usize) -> bool {
            s.chars().count() <= max_chars && !s.chars().any(char::is_control)
        }
        if !is_hex_id(&self.iss) {
            return Err(InvalidField("iss"));
        }
        if self.sub.is_empty()
            || self.sub.len() > MAX_SUB_LEN
            || !self.sub.bytes().all(|c| c.is_ascii_graphic())
        {
            return Err(InvalidField("sub"));
        }
        if self.name.is_empty() || !printable(&self.name, MAX_NAME_CHARS) {
            return Err(InvalidField("name"));
        }
        if !printable(&self.dn, MAX_DISPLAY_NAME_CHARS) {
            return Err(InvalidField("dn"));
        }
        if self.role.is_empty()
            || self.role.len() > MAX_ROLE_LEN
            || !self.role.bytes().all(|c| c.is_ascii_graphic())
        {
            return Err(InvalidField("role"));
        }
        // 権限は `<aud の種類>.<区切り>...`。別のアプリの権限は載せない。
        let in_namespace = |perm: &str| {
            let mut segments = perm.split('.');
            segments.next() == Some(self.aud.kind())
                && segments.clone().next().is_some()
                && segments.all(is_segment)
        };
        if !self.perms.iter().all(|perm| in_namespace(perm)) {
            return Err(InvalidField("perms"));
        }
        if self.sx <= self.auth_time {
            return Err(InvalidField("sx"));
        }
        if self.ttl == 0 {
            return Err(InvalidField("ttl"));
        }
        Ok(())
    }
}

impl fmt::Debug for Claims {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Claims")
            .field("iss", &self.iss)
            .field("kid", &self.kid)
            .field("aud", &self.aud)
            .field("sub", &self.sub)
            .finish_non_exhaustive()
    }
}

/// 署名つきの証明の文字列。`Debug` に中身を出さない。ブラウザ・ログ・監査の `detail` へ出さない。
#[derive(Clone, PartialEq, Eq)]
pub struct Assertion(String);

impl Assertion {
    /// 保存しておいた文字列を包む（確かめはしない）。
    pub fn from_string(token: String) -> Self {
        Self(token)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn into_string(self) -> String {
        self.0
    }
}

impl fmt::Debug for Assertion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Assertion(..)")
    }
}

/// 証明に署名する。`claims.kid` は `key` の `kid` と同じでなければ断る（取り違えを黙って直さない）。
pub fn issue(key: &SigningKey, claims: &Claims) -> Result<Assertion, IssueError> {
    if claims.kid != key.kid() {
        return Err(IssueError::KidMismatch);
    }
    claims.validate()?;
    token::seal(ASSERTION, key, &encode_payload(claims)).map(Assertion)
}

/// 宛先 `aud` に `perms` を全部載せた証明の、いちばん長い場合の長さ（バイト）。
///
/// ほかの欄は、どれも [`Claims::validate`] の通す上限いっぱいとして数える（`iss` 32 バイト、`sub`・
/// `role` 64 バイト、`name` 128 文字・`dn` 256 文字がどれも UTF-8 で 4 バイトの文字、数は `u64` の最大）。
/// だから、これが [`crate::MAX_TOKEN_LEN`] 以下なら、`aud` と `perms` がこのままのどの証明も
/// [`issue`] の長さの上限に掛からない。発行元が、権限の一覧を受け取る時点で予算を確かめるのに使う
/// （出すときになって載り切らない、を起こさない）。`perms` の文法は見ない。
pub fn max_assertion_len(aud: &Audience, perms: &[String]) -> usize {
    token::sealed_len(ASSERTION, encode_payload(&longest_claims(aud, perms)).len())
}

/// [`max_assertion_len`] が数える、いちばん長い場合の payload。
pub(crate) fn longest_claims(aud: &Audience, perms: &[String]) -> Claims {
    // JSON にすると、制御文字でない文字は長くても 4 バイト（`"`・`\` の 2 バイトより長い）。
    let widest = |chars: usize| "\u{10FFFF}".repeat(chars);
    Claims {
        iss: "f".repeat(64),
        kid: Kid::parse(&"f".repeat(32)).expect("32 hex digits"),
        aud: aud.clone(),
        nonce: Nonce::from_bytes([0xff; 16]),
        sub: "x".repeat(MAX_SUB_LEN),
        name: widest(MAX_NAME_CHARS),
        dn: widest(MAX_DISPLAY_NAME_CHARS),
        role: "x".repeat(MAX_ROLE_LEN),
        perms: perms.to_vec(),
        generation: u64::MAX,
        igen: u64::MAX,
        auth_time: u64::MAX,
        sx: u64::MAX,
        iat: u64::MAX,
        ttl: u64::MAX,
        remember: false,
    }
}

pub(crate) fn encode_payload(claims: &Claims) -> Vec<u8> {
    // 文字列・数・真偽・文字列の配列だけの struct なので、JSON への変換は失敗しない。
    serde_json::to_vec(claims).expect("claims serialize to JSON")
}

/// 署名を確かめてから payload を読み、形（欄・文法・`kid`）まで見る。
/// `iss`・`aud`・`nonce` などの意味の確かめは呼び出し側（`joiner`・`review`）。
pub(crate) fn open(token: &str, keys: &[VerifyingKey]) -> Result<Claims, VerifyError> {
    let (payload, key) = token::open(ASSERTION, token, keys)?;
    let claims: Claims = serde_json::from_slice(&payload).map_err(|_| VerifyError::Payload)?;
    if claims.kid != key.kid() {
        return Err(VerifyError::KidMismatch);
    }
    claims.validate()?;
    Ok(claims)
}

#[cfg(test)]
pub(crate) fn seal_raw_payload(key: &SigningKey, payload: &[u8]) -> String {
    token::seal(ASSERTION, key, payload).expect("within the length limit")
}
