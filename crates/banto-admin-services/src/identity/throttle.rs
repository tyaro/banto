//! 発行元の、ログインの失敗の上限（ADR-0042 決定 §6・「オーナーの決定」5）。
//!
//! 数える枠は 3 つ: 「`aud`＋利用者の IP＋利用者名」「`aud`＋利用者の IP」「`aud` の全体」。
//! どの枠も `aud` が先頭なので、他人が利用者名を指定しても、別のアプリ・別の IP の枠は埋められない。
//! `aud` の全体の上限は、1 つの参加のアプリの暴走を抑える。
//!
//! `banto-server` の `AuthState` のスロットル（`RateLimitPolicy`）は、この crate より上の層にあり、
//! トークンの表と一体なので使い回せない。規則は同じにしてある: **重い検証（パスワードのハッシュ）の
//! 前に枠を予約**し、処理中の試行も失敗と同じに数える（conventions §6、Issue #279）。予約は RAII で、
//! 成功・失敗・エラー・future のキャンセルのどれでも戻る。
//!
//! 時計は引数（単調時計の経過時間）で受ける。

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::users::MAX_USERNAME_LEN;

/// 上限の値。既定は `banto-server` の `RateLimitPolicy` と同じ 5・20・60 秒に、`aud` の全体 200。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IssuerThrottlePolicy {
    /// 「`aud`＋IP＋利用者名」の枠の上限。
    pub max_failures: u32,
    /// 「`aud`＋IP」の枠の上限（利用者名を変えながらの連打を抑える）。
    pub max_ip_failures: u32,
    /// `aud` の全体の上限。既定の 200（`lockout` の 60 秒あたり）は**初期値**で、導入の試験で
    /// 見直す（ADR-0042「オーナーの決定」2026-12-11）。アプリが [`super::IssuerConfig::throttle`] で変える。
    pub max_app_failures: u32,
    /// 最後の失敗からこの時間が過ぎると、枠の数えを 0 に戻す。
    pub lockout: Duration,
}

impl Default for IssuerThrottlePolicy {
    fn default() -> Self {
        Self {
            max_failures: 5,
            max_ip_failures: 20,
            max_app_failures: 200,
            lockout: Duration::from_secs(60),
        }
    }
}

/// 処理中の試行だけで枠が埋まっているとき（失敗の記録は無い）に返す待ち時間。
const SATURATED_RETRY_AFTER: Duration = Duration::from_secs(1);

/// 表がこれより大きくなったら、生きていない枠を掃く。
const PRUNE_ABOVE: usize = 4096;

#[derive(Default)]
struct Bucket {
    failures: u32,
    last_failure: Duration,
    in_flight: u32,
}

impl Bucket {
    fn expire(&mut self, now: Duration, lockout: Duration) {
        if self.failures > 0 && now.saturating_sub(self.last_failure) >= lockout {
            self.failures = 0;
        }
    }

    fn is_idle(&self) -> bool {
        self.failures == 0 && self.in_flight == 0
    }
}

pub(super) struct Throttle {
    policy: IssuerThrottlePolicy,
    buckets: Mutex<HashMap<String, Bucket>>,
}

/// 予約した枠。落とすと処理中の数えが戻る。
pub(super) struct Reservation {
    throttle: Arc<Throttle>,
    keys: [String; 3],
}

impl Throttle {
    pub(super) fn new(policy: IssuerThrottlePolicy) -> Self {
        Self {
            policy,
            buckets: Mutex::new(HashMap::new()),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Bucket>> {
        self.buckets
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// 3 つの枠を予約する。どれかが上限なら、待ち時間を返す（何も予約しない）。
    pub(super) fn reserve(
        self: &Arc<Self>,
        now: Duration,
        aud: &str,
        ip: &str,
        username: &str,
    ) -> Result<Reservation, Duration> {
        // 上限より長い名前のアカウントは無い。攻撃者が決める長さを鍵にしない（Issue #278）。
        let username = if username.chars().count() > MAX_USERNAME_LEN {
            "\u{0}too-long"
        } else {
            username
        };
        // `aud`・IP は文法を確かめた値で、区切りの `\n` を含まない。
        let keys = [
            format!("u\n{aud}\n{ip}\n{username}"),
            format!("i\n{aud}\n{ip}"),
            format!("a\n{aud}"),
        ];
        let limits = [
            self.policy.max_failures,
            self.policy.max_ip_failures,
            self.policy.max_app_failures,
        ];
        let lockout = self.policy.lockout;
        let mut buckets = self.lock();
        if buckets.len() > PRUNE_ABOVE {
            buckets.retain(|_, bucket| {
                bucket.expire(now, lockout);
                !bucket.is_idle()
            });
        }
        let mut retry_after: Option<Duration> = None;
        for (key, limit) in keys.iter().zip(limits) {
            let Some(bucket) = buckets.get_mut(key) else {
                if limit == 0 {
                    retry_after = Some(retry_after.unwrap_or_default().max(lockout));
                }
                continue;
            };
            bucket.expire(now, lockout);
            if bucket.failures.saturating_add(bucket.in_flight) >= limit {
                let wait = if bucket.failures > 0 {
                    lockout.saturating_sub(now.saturating_sub(bucket.last_failure))
                } else {
                    SATURATED_RETRY_AFTER
                };
                retry_after = Some(retry_after.unwrap_or_default().max(wait));
            }
        }
        if let Some(wait) = retry_after {
            return Err(wait);
        }
        for key in &keys {
            buckets.entry(key.clone()).or_default().in_flight += 1;
        }
        Ok(Reservation {
            throttle: self.clone(),
            keys,
        })
    }
}

impl Reservation {
    /// 失敗（利用者名かパスワードが違う）: 3 つの枠に 1 つずつ数える。
    pub(super) fn fail(self, now: Duration) {
        let mut buckets = self.throttle.lock();
        for key in &self.keys {
            let bucket = buckets.entry(key.clone()).or_default();
            bucket.failures = bucket.failures.saturating_add(1);
            bucket.last_failure = now;
        }
    }

    /// 成功: 「`aud`＋IP＋利用者名」の枠の数えだけを消す。IP・`aud` の枠は消さない
    /// （知っている 1 つのアカウントで、連打の数えを戻せないようにする）。
    pub(super) fn succeed(self) {
        let mut buckets = self.throttle.lock();
        if let Some(bucket) = buckets.get_mut(&self.keys[0]) {
            bucket.failures = 0;
        }
    }
}

impl Drop for Reservation {
    fn drop(&mut self) {
        let mut buckets = self.throttle.lock();
        for key in &self.keys {
            if let Some(bucket) = buckets.get_mut(key) {
                bucket.in_flight = bucket.in_flight.saturating_sub(1);
                if bucket.is_idle() {
                    buckets.remove(key);
                }
            }
        }
    }
}
