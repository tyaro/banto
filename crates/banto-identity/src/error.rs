//! エラーの型。どれも秘密（証明・`nonce`・鍵）を文に含めない。

use thiserror::Error;

/// 欄の値が文法に合わない。中身は欄の名前だけ（値は出さない）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("invalid field: {0}")]
pub struct InvalidField(pub &'static str);

/// 署名するときの失敗。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum IssueError {
    /// 欄 `kid` が、署名する鍵の `kid` と違う。
    #[error("kid does not match the signing key")]
    KidMismatch,
    /// 鍵の一覧の「今の鍵」・引き継ぎの「前の鍵」が、署名する鍵と違う。
    #[error("the signing key is not the key named in the payload")]
    WrongSigningKey,
    #[error(transparent)]
    InvalidField(#[from] InvalidField),
    /// 全体が上限（[`crate::MAX_TOKEN_LEN`]）を超える。
    #[error("token is longer than the limit")]
    TooLong,
}

/// 確かめの失敗。参加の側では「確かめられない応答」（ADR-0042 決定 §6 の ④）に当たる。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum VerifyError {
    /// 全体が上限を超える（復号の前に見る）。
    #[error("token is longer than the limit")]
    TooLong,
    /// `<版>.<payload>.<署名>` の形でない、版が違う、署名が 64 バイトでない。
    #[error("token is not in the expected form")]
    Format,
    /// base64url として正規でない。
    #[error("token is not canonical base64url")]
    Encoding,
    /// 渡した鍵のどれでも署名が通らない。
    #[error("signature does not verify with any trusted key")]
    BadSignature,
    /// payload が読めない: JSON でない・知らない欄・重なった欄・欠けた欄・型が違う。
    #[error("payload is malformed (unknown, duplicate or missing field)")]
    Payload,
    #[error(transparent)]
    InvalidField(#[from] InvalidField),
    /// 欄 `kid`（一覧では今の鍵、引き継ぎでは前の鍵）が、署名の通った鍵と違う。
    #[error("the key named in the payload is not the key that signed it")]
    KidMismatch,
    #[error("issuer does not match")]
    WrongIssuer,
    #[error("audience does not match")]
    WrongAudience,
    #[error("role is not in the allowed list")]
    RoleNotAllowed,
    /// `nonce` が、自分が出した未使用の値でない（知らない・使った・期限が切れた）。
    #[error("nonce is unknown, already used or expired")]
    Nonce,
    /// 受け取ってから `ttl` 秒を過ぎた（引き換えのときだけ見る）。
    #[error("assertion was not redeemed within its ttl")]
    Expired,
    /// 見直しで返った証明が、前の証明から引き継ぐはずの欄（中身は欄の名前）を変えている。
    #[error("refreshed assertion does not carry over: {0}")]
    NotCarriedOver(&'static str),
}
