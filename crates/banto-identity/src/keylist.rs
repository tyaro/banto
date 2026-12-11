//! 鍵の一覧と、作り直しの引き継ぎの署名（鎖）。ADR-0042 決定 §5。
//!
//! - 鍵の一覧 `bkl1.<payload>.<署名>`: `iss`・今の鍵 `cur`・次の鍵 `next`（無ければ `null`）。
//!   **今の鍵**で署名する。前置きは `banto-identity-keylist-v1`。
//! - 引き継ぎ `bho1.<payload>.<署名>`: `iss`・前の鍵 `from`・次の鍵 `to`。**前の鍵**で署名する。
//!   前置きは `banto-identity-handover-v1`。
//!
//! 鍵は小文字の 16 進 64 桁。どちらも知らない欄・重なった欄・欠けた欄を断る。
//! ここが持つのは形・署名・確かめまで。どこから読むか、置き場の保護、指紋の見比べはアプリの仕事。

use serde::{Deserialize, Deserializer, Serialize};

use crate::encoding::is_hex_id;
use crate::error::{InvalidField, IssueError, VerifyError};
use crate::key::{Kid, SigningKey, VerifyingKey};
use crate::token::{self, Kind};

const KEY_LIST: Kind = Kind {
    prefix: "bkl1",
    context: "banto-identity-keylist-v1",
};
const HANDOVER: Kind = Kind {
    prefix: "bho1",
    context: "banto-identity-handover-v1",
};

/// `Option` の欄を「欠けてもよい」にしない（`null` は書く）。
fn required_option<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer)
}

/// 鍵の一覧。参加のアプリは、確かめた一覧の鍵（[`KeyList::keys`]）を証明の確かめに使う。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeyList {
    pub iss: String,
    /// 今の鍵。新しい証明はこの鍵で署名する。
    #[serde(rename = "cur")]
    pub current: VerifyingKey,
    /// 次の鍵（予定した作り直しの先）。無ければ `None`。
    #[serde(deserialize_with = "required_option")]
    pub next: Option<VerifyingKey>,
}

impl KeyList {
    /// 今の鍵で署名する。`key` が `current` でなければ断る。
    pub fn sign(&self, key: &SigningKey) -> Result<String, IssueError> {
        if key.verifying_key() != self.current {
            return Err(IssueError::WrongSigningKey);
        }
        if !is_hex_id(&self.iss) {
            return Err(InvalidField("iss").into());
        }
        let payload = serde_json::to_vec(self).expect("key list serializes to JSON");
        token::seal(KEY_LIST, key, &payload)
    }

    /// 信じている鍵 `trusted`（固定した今の鍵、または鎖をたどって着いた鍵）で一覧を確かめる。
    /// 一覧の今の鍵が `trusted` で、`iss` が固定した値のときだけ通す。
    pub fn verify(token: &str, iss: &str, trusted: &VerifyingKey) -> Result<Self, VerifyError> {
        let (payload, _) = token::open(KEY_LIST, token, std::slice::from_ref(trusted))?;
        let list: Self = serde_json::from_slice(&payload).map_err(|_| VerifyError::Payload)?;
        if list.current != *trusted {
            return Err(VerifyError::KidMismatch);
        }
        if list.iss != iss {
            return Err(VerifyError::WrongIssuer);
        }
        Ok(list)
    }

    /// 作り直しを逃した後の追いつき: 最後に信じた鍵から鎖を 1 段ずつ確かめ、着いた鍵で一覧を確かめる。
    /// 鎖が途切れていれば失敗する（固定からやり直す）。
    pub fn verify_with_chain<S: AsRef<str>>(
        token: &str,
        iss: &str,
        last_trusted: &VerifyingKey,
        chain: &[S],
    ) -> Result<Self, VerifyError> {
        let current = follow_chain(iss, last_trusted, chain)?;
        Self::verify(token, iss, &current)
    }

    /// 証明の確かめに使う鍵（今の鍵と、あれば次の鍵）。
    pub fn keys(&self) -> Vec<VerifyingKey> {
        std::iter::once(self.current).chain(self.next).collect()
    }
}

/// 予定した作り直しの引き継ぎ「前の鍵 → 次の鍵」。漏れた・失ったときの作り直しでは作らない（鎖を切る）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Handover {
    pub iss: String,
    pub from: VerifyingKey,
    pub to: VerifyingKey,
}

impl Handover {
    /// 前の鍵で署名する。
    pub fn sign(iss: &str, from: &SigningKey, to: &VerifyingKey) -> Result<String, IssueError> {
        if !is_hex_id(iss) {
            return Err(InvalidField("iss").into());
        }
        let handover = Self {
            iss: iss.to_owned(),
            from: from.verifying_key(),
            to: *to,
        };
        let payload = serde_json::to_vec(&handover).expect("handover serializes to JSON");
        token::seal(HANDOVER, from, &payload)
    }

    /// 信じている前の鍵 `from` で確かめる。
    pub fn verify(token: &str, iss: &str, from: &VerifyingKey) -> Result<Self, VerifyError> {
        let (payload, _) = token::open(HANDOVER, token, std::slice::from_ref(from))?;
        let handover: Self = serde_json::from_slice(&payload).map_err(|_| VerifyError::Payload)?;
        if handover.from != *from {
            return Err(VerifyError::KidMismatch);
        }
        if handover.iss != iss {
            return Err(VerifyError::WrongIssuer);
        }
        Ok(handover)
    }
}

/// `start` から引き継ぎを 1 段ずつ確かめ、着いた鍵を返す。鎖が空なら `start`。
pub fn follow_chain<S: AsRef<str>>(
    iss: &str,
    start: &VerifyingKey,
    chain: &[S],
) -> Result<VerifyingKey, VerifyError> {
    let mut trusted = *start;
    for token in chain {
        trusted = Handover::verify(token.as_ref(), iss, &trusted)?.to;
    }
    Ok(trusted)
}

/// 発行元の側: 指定した `kid` から今の鍵までの鎖を返す。
///
/// `keys` は古い順の鍵の並び（最後が今の鍵）、`handovers[i]` は `keys[i]` → `keys[i + 1]` の引き継ぎ。
/// `kid` が並びに無い（鎖を切った作り直しの前の鍵など）・並びの長さが合わないときは `None`。
pub fn chain_from<'a, S>(keys: &[VerifyingKey], handovers: &'a [S], kid: &Kid) -> Option<&'a [S]> {
    if keys.len() != handovers.len() + 1 {
        return None;
    }
    let index = keys.iter().position(|key| key.kid() == *kid)?;
    Some(&handovers[index..])
}
