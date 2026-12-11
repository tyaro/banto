//! 発行元の側の見直しの規則（ADR-0042 決定 §4「見直しの契約」・§6）。
//!
//! IO を持たない。照合に要る値（登録した `aud`・今の `auth_epoch`・発行元の世代・発行元の時計）は
//! 引数で受ける。流れは 2 段:
//!
//! 1. [`open_for_review`] は、前の証明の署名（今の鍵か退いた鍵）・`iss`・`aud`（資格の登録と一致）を確かめる。
//!    ここで `sub` が分かる。**`iat`・`ttl` は見ない**（見直しに出す前の証明は `ttl` を過ぎているのがふつう）。
//! 2. [`ReviewCandidate::decide`] は、`sub` の利用者の今の値と照合する（`gen`・`igen`・`sx`）。
//!    通れば [`Renewal`] が、引き継ぐ欄（`auth_time`・`sx`・`remember` など）を保ったまま新しい証明の
//!    payload を作る。**`sx` は延長しない**。

use thiserror::Error;

use crate::assertion::{self, Assertion, Audience, Claims, Nonce};
use crate::error::{IssueError, VerifyError};
use crate::key::{SigningKey, VerifyingKey};

/// 見直しの「失効」の理由。1 つでも外れたら失効で、参加のアプリはセッションを切る。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum Revoked {
    /// 前の証明が確かめられない（署名が今の鍵でも退いた鍵でも通らない・`iss` が違う・形が違う）。
    #[error("previous assertion does not verify: {0}")]
    Invalid(#[from] VerifyError),
    /// `aud` が、見直しを頼んだアプリの資格の登録と違う。
    #[error("audience is not the one registered for this app")]
    Audience,
    /// `sub` の利用者がいない、または無効。
    #[error("account is missing or disabled")]
    Account,
    /// `gen` が今の `auth_epoch` と違う。
    #[error("account generation has advanced")]
    Generation,
    /// `igen` が今の発行元の世代と違う（DB の復元・置き換えの前に出た証明）。
    #[error("issuer generation has advanced")]
    IssuerGeneration,
    /// `sx` を過ぎた（期限）。ログインし直しになる。
    #[error("refresh deadline (sx) has passed")]
    Expired,
}

/// 発行元の今の値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IssuerState {
    /// `sub` の利用者の今の `auth_epoch`。いない・無効なら `None`。
    pub auth_epoch: Option<u64>,
    /// 今の発行元の世代。
    pub igen: u64,
    /// 発行元の時計（Unix 秒）。`sx` と比べるのはこの時計だけ。
    pub now: u64,
}

/// 署名・`iss`・`aud` まで確かめた前の証明。
#[derive(Debug)]
pub struct ReviewCandidate {
    previous: Claims,
}

/// 見直しの 1 段目。
///
/// - `keys`: 今の鍵と、退いた鍵（見直しが起こりうる間だけ持つ）。鎖を切った作り直しの前の鍵は入れない。
/// - `registered_aud`: 要求に付いていたアプリごとの資格に登録された宛先。
pub fn open_for_review(
    previous: &str,
    iss: &str,
    keys: &[VerifyingKey],
    registered_aud: &Audience,
) -> Result<ReviewCandidate, Revoked> {
    let previous = assertion::open(previous, keys)?;
    if previous.iss != iss {
        return Err(VerifyError::WrongIssuer.into());
    }
    if previous.aud != *registered_aud {
        return Err(Revoked::Audience);
    }
    Ok(ReviewCandidate { previous })
}

impl ReviewCandidate {
    /// 照合に使う利用者の id。
    pub fn sub(&self) -> &str {
        &self.previous.sub
    }

    pub fn claims(&self) -> &Claims {
        &self.previous
    }

    /// 見直しの 2 段目。`sx` は「発行元の時計がこれより前」のときだけ通す。
    pub fn decide(self, state: IssuerState) -> Result<Renewal, Revoked> {
        let Some(auth_epoch) = state.auth_epoch else {
            return Err(Revoked::Account);
        };
        if self.previous.generation != auth_epoch {
            return Err(Revoked::Generation);
        }
        if self.previous.igen != state.igen {
            return Err(Revoked::IssuerGeneration);
        }
        if state.now >= self.previous.sx {
            return Err(Revoked::Expired);
        }
        Ok(Renewal {
            previous: self.previous,
        })
    }
}

/// 新しい証明に入れる、今の値。
#[derive(Clone, Debug)]
pub struct Fresh {
    /// 見直しの要求に添えられた新しい `nonce`。
    pub nonce: Nonce,
    pub name: String,
    pub dn: String,
    /// 今のロール。
    pub role: String,
    /// 今の権限（この宛先のものだけ）。
    pub perms: Vec<String>,
    /// 発行元の時計（Unix 秒）。
    pub iat: u64,
    pub ttl: u64,
}

/// 通った見直し。新しい証明は、前の証明の `iss`・`aud`・`sub`・`gen`・`igen`・`auth_time`・`sx`・
/// `remember` をそのまま引き継ぐ。
#[derive(Debug)]
pub struct Renewal {
    previous: Claims,
}

impl Renewal {
    /// 新しい証明に署名する。`key` は**今の鍵**（前の証明が退いた鍵の署名でも、新しい証明は今の鍵で出す）。
    pub fn issue(&self, key: &SigningKey, fresh: Fresh) -> Result<Assertion, IssueError> {
        assertion::issue(key, &self.claims(key, fresh))
    }

    /// 新しい証明の payload。
    pub fn claims(&self, key: &SigningKey, fresh: Fresh) -> Claims {
        let previous = &self.previous;
        Claims {
            iss: previous.iss.clone(),
            kid: key.kid(),
            aud: previous.aud.clone(),
            nonce: fresh.nonce,
            sub: previous.sub.clone(),
            name: fresh.name,
            dn: fresh.dn,
            role: fresh.role,
            perms: fresh.perms,
            generation: previous.generation,
            igen: previous.igen,
            auth_time: previous.auth_time,
            sx: previous.sx,
            iat: fresh.iat,
            ttl: fresh.ttl,
            remember: previous.remember,
        }
    }
}
