//! `<版>.<payload の base64url>.<署名の base64url>` の組み立てと開封。証明・鍵の一覧・引き継ぎで共通。
//!
//! 開封は、**署名を確かめてから** payload を返す（JSON を読むのは呼び出し側で、その後）。
//! payload は受けたバイト列のまま扱い、正規化しない。

use crate::encoding::{b64url_decode, b64url_encode};
use crate::error::{IssueError, VerifyError};
use crate::key::{SigningKey, VerifyingKey};

/// 全体の長さの上限（バイト）。復号の前に見る（ADR-0042 決定 §4）。
pub const MAX_TOKEN_LEN: usize = 4096;

/// 版と用途。`prefix` は文字列の先頭、`context` は署名の前置き。
#[derive(Clone, Copy)]
pub(crate) struct Kind {
    pub prefix: &'static str,
    pub context: &'static str,
}

pub(crate) fn seal(kind: Kind, key: &SigningKey, payload: &[u8]) -> Result<String, IssueError> {
    let signature = key.sign(kind.context, payload);
    let token = format!(
        "{}.{}.{}",
        kind.prefix,
        b64url_encode(payload),
        b64url_encode(&signature)
    );
    if token.len() > MAX_TOKEN_LEN {
        return Err(IssueError::TooLong);
    }
    Ok(token)
}

/// payload が `payload_len` バイトのときの、[`seal`] が作る文字列の長さ（署名はしない）。
pub(crate) fn sealed_len(kind: Kind, payload_len: usize) -> usize {
    // base64url（パディングなし）は n バイトを ceil(4n/3) 文字にする。署名は 64 バイト。
    let b64_len = |n: usize| (n * 4).div_ceil(3);
    kind.prefix.len() + 1 + b64_len(payload_len) + 1 + b64_len(64)
}

/// 渡した鍵のどれかで署名が通れば、payload とその鍵を返す。
pub(crate) fn open<'k>(
    kind: Kind,
    token: &str,
    keys: &'k [VerifyingKey],
) -> Result<(Vec<u8>, &'k VerifyingKey), VerifyError> {
    if token.len() > MAX_TOKEN_LEN {
        return Err(VerifyError::TooLong);
    }
    let mut parts = token.split('.');
    let (Some(prefix), Some(payload), Some(signature), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(VerifyError::Format);
    };
    if prefix != kind.prefix {
        return Err(VerifyError::Format);
    }
    let payload = b64url_decode(payload).ok_or(VerifyError::Encoding)?;
    let signature = b64url_decode(signature).ok_or(VerifyError::Encoding)?;
    let signature: [u8; 64] = signature.try_into().map_err(|_| VerifyError::Format)?;
    let key = keys
        .iter()
        .find(|key| key.verify(kind.context, &payload, &signature))
        .ok_or(VerifyError::BadSignature)?;
    Ok((payload, key))
}
