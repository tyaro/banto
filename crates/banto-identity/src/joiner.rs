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

/// 発行元へ出した 1 つの要求（引き換え・見直し）の控え。[`NonceTable::remember`] が返す。
///
/// 応答を確かめるときに [`Joiner::verify_exchange`]・[`Joiner::verify_refresh`] へ渡す。確かめは、
/// 応答の `nonce` が**この要求で出した値**であることを見る。表にある別の要求の値は、受けも使い切りも
/// しない（ログインが並行しても、取り違えた応答を別のログインに結び付けない）。
///
/// 複製できない。要求を出した処理（そのログイン・そのセッションの見直し）が持ち、応答を待つ間だけ
/// 生かす。確かめに通らずに終わるとき（失敗・取り消し）は、[`NonceTable::release`] で表から外す
/// （drop では外れない。表を持つのは呼び出し側）。`Debug` に `nonce` の中身は出ない。
#[derive(Debug)]
pub struct PendingRequest {
    nonce: Nonce,
}

impl PendingRequest {
    /// 発行元への要求に添える `nonce`。
    pub fn nonce(&self) -> &Nonce {
        &self.nonce
    }
}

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

    /// 発行元への要求に添える `nonce` を覚え、その要求の控えを返す。`lifetime` は応答を待つ間
    /// （目安は `ttl`）。同じ値が既にあるとき（乱数の取り違え）も断る。
    ///
    /// 返った [`PendingRequest`] は、その要求の応答を確かめるときにだけ使う。
    pub fn remember(
        &mut self,
        nonce: Nonce,
        now: MonotonicTime,
        lifetime: Duration,
    ) -> Result<PendingRequest, NonceTableFull> {
        self.entries.retain(|(_, expires)| now < *expires);
        if self.entries.len() >= self.capacity || self.entries.iter().any(|(n, _)| *n == nonce) {
            return Err(NonceTableFull);
        }
        self.entries.push((nonce, now.saturating_add(lifetime)));
        Ok(PendingRequest { nonce })
    }

    /// その要求の値が、覚えている未使用の値なら消して `true`（1 回だけ）。
    fn take(&mut self, request: &PendingRequest, now: MonotonicTime) -> bool {
        let Some(index) = self.entries.iter().position(|(n, _)| *n == request.nonce) else {
            return false;
        };
        let (_, expires) = self.entries.swap_remove(index);
        now < expires
    }

    /// 応答を待つのをやめた要求の控えを、表から外す（後始末）。確かめに通った後・期限で消えた後・
    /// 2 回目に呼んでも何もしない。
    ///
    /// 確かめに通らなかった要求（違う資格情報の答え・確かめられない応答・届かない・取り消された交換）
    /// の値は、期限まで表に残って枠を塞ぐ。呼び出し側は、**応答の確かめ（鍵の追いつきの後の確かめ直しを
    /// 含む）を終えるまで**控えを保ち、それ以外のどの終わり方でもこれを呼ぶ（drop で呼ぶ guard に包むと
    /// 漏れない）。外した値は未使用のまま捨てる: 後から届いたその `nonce` の応答は、
    /// [`Joiner::verify_exchange`] が [`VerifyError::Nonce`] で断る（1 回限りは崩れない）。
    pub fn release(&mut self, request: &PendingRequest) {
        self.entries.retain(|(n, _)| *n != request.nonce);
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
    /// `aud` → ロール → `nonce`（**`request` で出した**未使用の値。ここで使い切る）→ `ttl`
    /// （`received_at` から `now` までを単調時計で数える）。
    ///
    /// `request` は、この応答を求めた要求の控え（[`NonceTable::remember`] が返したもの）。応答の
    /// `nonce` がその値でなければ [`VerifyError::Nonce`] で断り、表は変えない: 並行する別の要求の値は
    /// 受けも使い切りもせず、`request` の値も残る。`nonce` より前で落ちた証明も、表の `nonce` を
    /// 減らさない。通った後の `request` は使い切られていて、もう一度渡しても通らない。
    /// `perms` をアプリの権限の一覧で絞るのは呼び出し側。
    pub fn verify_exchange(
        &self,
        token: &str,
        request: &PendingRequest,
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
        // 要求に結び付ける: 表にあるだけの値（別の要求のもの）は受けない。表にも触らない。
        if claims.nonce != request.nonce {
            return Err(VerifyError::Nonce);
        }
        if !nonces.take(request, now) {
            return Err(VerifyError::Nonce);
        }
        if now.saturating_since(received_at) > Duration::from_secs(claims.ttl) {
            return Err(VerifyError::Expired);
        }
        Ok(claims)
    }

    /// 見直し: 発行元から返った新しい証明を、引き換えと同じに確かめたうえで、前の証明から
    /// 引き継ぐはずの欄（`sub`・`auth_time`・`sx`・`remember`）が同じであることを見る。
    ///
    /// `request` は、この見直しの要求の控え。別のセッションの見直し・別のログインのために出した
    /// `nonce` の応答は、[`VerifyError::Nonce`] で断る（表は変えない）。
    pub fn verify_refresh(
        &self,
        token: &str,
        previous: &Claims,
        request: &PendingRequest,
        nonces: &mut NonceTable,
        received_at: MonotonicTime,
        now: MonotonicTime,
    ) -> Result<Claims, VerifyError> {
        let claims = self.verify_exchange(token, request, nonces, received_at, now)?;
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
