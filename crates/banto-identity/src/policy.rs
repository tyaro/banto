//! 参加のアプリの側の、見直しの時期・止まっている間の上限・結果の扱い（ADR-0042 決定 §6）。
//!
//! 経過時間を引数に取る純粋な規則で、タイマーも時計も持たない。REST の `AuthState` と Tauri の
//! セッションが同じ規則を呼ぶ（conventions §1）。数えるのはアプリの単調時計。ここの上限は、発行元の
//! 打ち切り時刻 `sx` とは別の、アプリの側の歯止め。

use std::time::Duration;

use crate::joiner::MonotonicTime;

/// 見直しの既定値（ADR-0042「オーナーの決定」8）。設定で変えられるように、値は struct で渡す。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RefreshPolicy {
    /// 最後の確かめからこの時間を過ぎた要求で、見直しに出す。既定 60 秒。
    pub interval: Duration,
    /// 発行元に届かなかった後、次の試みまで置く間（要求のたびに待たせない）。既定 10 秒。
    pub retry_after: Duration,
    /// 「保持」のセッションの、止まっている間の上限（最後に成功した見直しから）。既定 24 時間。
    /// 通常のセッションの上限は、セッションの期限。
    pub remembered_outage_limit: Duration,
}

impl Default for RefreshPolicy {
    fn default() -> Self {
        Self {
            interval: Duration::from_secs(60),
            retry_after: Duration::from_secs(10),
            remembered_outage_limit: Duration::from_secs(24 * 60 * 60),
        }
    }
}

/// セッションごとに覚える、見直しの状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RefreshState {
    /// 最後に**確かめられた応答**（引き換え・成功した見直し）を得た時刻。
    pub last_verified: MonotonicTime,
    /// 最後に「届かない」で終わった試みの時刻。確かめられた応答で消える。
    pub last_unreachable: Option<MonotonicTime>,
    /// セッションの期限（アプリが決めたもの）。
    pub session_expires_at: MonotonicTime,
    /// 「保持」のログインか（証明の `remember`）。
    pub remember: bool,
}

impl RefreshState {
    /// 引き換えが通った直後の状態。
    pub fn new(now: MonotonicTime, session_expires_at: MonotonicTime, remember: bool) -> Self {
        Self {
            last_verified: now,
            last_unreachable: None,
            session_expires_at,
            remember,
        }
    }
}

/// 要求が来たときの判断。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefreshDecision {
    /// 最後の証明のまま通す（まだ新しい、または「届かない」の後の間を置いている）。
    Pass,
    /// 前の証明と新しい `nonce` を発行元へ出す。結果は [`RefreshPolicy::apply`] に渡す。
    Refresh,
    /// セッションを切る（期限、または止まっている間の上限を過ぎた）。
    End,
}

/// 見直しの結果（4 通り）。「届かない」と「確かめられない」は混ぜない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefreshOutcome {
    /// ① 新しい証明を確かめられた。
    Renewed,
    /// ② 発行元がはっきり「失効」と答えた（確かめられた応答）。
    Revoked,
    /// ③ 発行元に届かない（接続できない・時間切れ）。
    Unreachable,
    /// ④ 応答は来たが確かめられない（接続先の身元・署名・`aud`・`nonce` などが合わない）。
    Unverifiable,
}

/// 結果を受けて、その要求とセッションをどうするか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefreshAction {
    /// ロール・権限を新しい証明のものに入れ替えて通す。
    Replace,
    /// セッションを切る。
    End,
    /// 最後の証明のまま通す（次の上限まで）。
    PassWithLast,
    /// その要求を断る。権限は更新せず、運用に知らせる。セッションは切らない。
    Reject,
}

impl RefreshPolicy {
    /// 要求が来たときに、見直しに出すかを決める。
    pub fn decide(&self, state: &RefreshState, now: MonotonicTime) -> RefreshDecision {
        if self.is_over(state, now) {
            return RefreshDecision::End;
        }
        let since_verified = now.saturating_since(state.last_verified);
        if since_verified < self.interval {
            return RefreshDecision::Pass;
        }
        match state.last_unreachable {
            Some(at) if now.saturating_since(at) < self.retry_after => RefreshDecision::Pass,
            _ => RefreshDecision::Refresh,
        }
    }

    /// セッションの期限、または「保持」のセッションの止まっている間の上限を、`now` で過ぎているか。
    fn is_over(&self, state: &RefreshState, now: MonotonicTime) -> bool {
        now >= state.session_expires_at
            || (state.remember
                && now.saturating_since(state.last_verified) > self.remembered_outage_limit)
    }

    /// 見直しの結果を状態に反映し、その要求の扱いを返す。`now` は**応答を受けた時刻**
    /// （要求を出した時刻ではない）。
    ///
    /// 期限は、ここでも確かめる: [`decide`](Self::decide) の後、応答を待つ間にセッションの期限か
    /// 止まっている間の上限を過ぎていれば、結果が何であっても [`RefreshAction::End`] を返し、状態は
    /// 変えない（上限の直前に出した見直しの応答で、切れたセッションを生き返らせない）。
    ///
    /// 復旧の判断（見直しの時刻を進める・「届かない」を消す）は、確かめられた応答（①）でだけ行う。
    /// ④ は状態を変えない: 次の要求でまた見直しに出る。
    pub fn apply(
        &self,
        state: &mut RefreshState,
        outcome: RefreshOutcome,
        now: MonotonicTime,
    ) -> RefreshAction {
        if self.is_over(state, now) {
            return RefreshAction::End;
        }
        match outcome {
            RefreshOutcome::Renewed => {
                state.last_verified = now;
                state.last_unreachable = None;
                RefreshAction::Replace
            }
            RefreshOutcome::Revoked => RefreshAction::End,
            RefreshOutcome::Unreachable => {
                state.last_unreachable = Some(now);
                RefreshAction::PassWithLast
            }
            RefreshOutcome::Unverifiable => RefreshAction::Reject,
        }
    }
}
