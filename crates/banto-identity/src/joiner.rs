//! 参加のアプリの側の確かめ（ADR-0042 決定 §4 の表の右の列）。
//!
//! 壁の時計を比べない。新しさは `nonce`、期限は呼び出し側が渡す単調時計（[`MonotonicTime`]）で数える。

use std::time::Duration;

use crate::assertion::{self, Audience, Claims, Nonce};
use crate::error::VerifyError;
use crate::key::VerifyingKey;

/// 単調時計の時刻。呼び出し側が、決めた起点からの経過時間で渡す（プロセスの起動からの経過など）。
/// 壁の時計の値を入れない。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct MonotonicTime(Duration);

impl MonotonicTime {
    pub fn from_elapsed(since_origin: Duration) -> Self {
        Self(since_origin)
    }

    /// `earlier` からの経過。`earlier` の方が後なら 0。
    pub fn saturating_since(self, earlier: Self) -> Duration {
        self.0.saturating_sub(earlier.0)
    }

    pub fn saturating_add(self, duration: Duration) -> Self {
        Self(self.0.saturating_add(duration))
    }
}

/// 表がいっぱいで `nonce` を覚えられない（期限の切れたものを捨てた後でも）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("nonce table is full")]
pub struct NonceTableFull;

/// 自分が出した未使用の `nonce` を、期限の間だけ覚える上限つきの表。
pub struct NonceTable {
    capacity: usize,
    entries: Vec<(Nonce, MonotonicTime)>,
}

impl NonceTable {
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity,
            entries: Vec::new(),
        }
    }

    /// 発行元への要求に添える `nonce` を覚える。`lifetime` は応答を待つ間（目安は `ttl`）。
    /// 同じ値が既にあるとき（乱数の取り違え）も断る。
    pub fn remember(
        &mut self,
        nonce: Nonce,
        now: MonotonicTime,
        lifetime: Duration,
    ) -> Result<(), NonceTableFull> {
        self.entries.retain(|(_, expires)| now < *expires);
        if self.entries.len() >= self.capacity || self.entries.iter().any(|(n, _)| *n == nonce) {
            return Err(NonceTableFull);
        }
        self.entries.push((nonce, now.saturating_add(lifetime)));
        Ok(())
    }

    /// 覚えている未使用の値なら消して `true`（1 回だけ）。
    fn take(&mut self, nonce: &Nonce, now: MonotonicTime) -> bool {
        let Some(index) = self.entries.iter().position(|(n, _)| n == nonce) else {
            return false;
        };
        let (_, expires) = self.entries.swap_remove(index);
        now < expires
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// 参加のときに固定した値。
#[derive(Clone, Copy, Debug)]
pub struct Joiner<'a> {
    /// 固定した発行元の id。
    pub iss: &'a str,
    /// 自分の宛先。完全に一致するものだけを受ける。
    pub aud: &'a Audience,
    /// 固定した鍵の一覧の鍵（[`crate::KeyList::keys`]）。
    pub keys: &'a [VerifyingKey],
    /// アプリが知っているロール。一覧に無い値は断る。
    pub roles: &'a [&'a str],
}

impl Joiner<'_> {
    /// 引き換え: 発行元から返った証明を確かめる。
    ///
    /// 順に、長さ → 形 → 署名 → payload（知らない欄・重なった欄・欠けた欄）→ `kid` → `iss` →
    /// `aud` → ロール → `nonce`（自分が出した未使用の値。ここで使い切る）→ `ttl`（`received_at` から
    /// `now` までを単調時計で数える）。`nonce` より前で落ちた証明は、表の `nonce` を減らさない。
    /// `perms` をアプリの権限の一覧で絞るのは呼び出し側。
    pub fn verify_exchange(
        &self,
        token: &str,
        nonces: &mut NonceTable,
        received_at: MonotonicTime,
        now: MonotonicTime,
    ) -> Result<Claims, VerifyError> {
        let claims = assertion::open(token, self.keys)?;
        if claims.iss != self.iss {
            return Err(VerifyError::WrongIssuer);
        }
        if claims.aud != *self.aud {
            return Err(VerifyError::WrongAudience);
        }
        if !self.roles.contains(&claims.role.as_str()) {
            return Err(VerifyError::RoleNotAllowed);
        }
        if !nonces.take(&claims.nonce, now) {
            return Err(VerifyError::Nonce);
        }
        if now.saturating_since(received_at) > Duration::from_secs(claims.ttl) {
            return Err(VerifyError::Expired);
        }
        Ok(claims)
    }

    /// 見直し: 発行元から返った新しい証明を、引き換えと同じに確かめたうえで、前の証明から
    /// 引き継ぐはずの欄（`sub`・`auth_time`・`sx`・`remember`）が同じであることを見る。
    pub fn verify_refresh(
        &self,
        token: &str,
        previous: &Claims,
        nonces: &mut NonceTable,
        received_at: MonotonicTime,
        now: MonotonicTime,
    ) -> Result<Claims, VerifyError> {
        let claims = self.verify_exchange(token, nonces, received_at, now)?;
        let carried = [
            ("sub", claims.sub == previous.sub),
            ("auth_time", claims.auth_time == previous.auth_time),
            ("sx", claims.sx == previous.sx),
            ("remember", claims.remember == previous.remember),
        ];
        if let Some((field, _)) = carried.iter().find(|(_, same)| !same) {
            return Err(VerifyError::NotCarriedOver(field));
        }
        Ok(claims)
    }
}
