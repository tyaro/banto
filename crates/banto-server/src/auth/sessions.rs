//! The administrator's view of the sessions this state holds (Issue #1363):
//! list them, and end one of them by the id the list gave it.
//!
//! What is listed is what would be let through right now. Reading the list
//! is not use of the listed sessions: their idle windows stay where they
//! are (the administrator's own request slid its own, like any request).

use std::collections::HashMap;
use std::time::{Duration, SystemTime};

use banto_core::datetime::iso_datetime_from_system_time;
use banto_core::BantoError;
use serde::Serialize;

use super::*;
use crate::grant::GrantKind;

/// One session in the list (`GET /api/sessions`, the Tauri `sessions_list`).
///
/// Carries no token and nothing derived from one: `id` is a random value of
/// its own, good only for [`AuthState::revoke_session`]. `#[non_exhaustive]`:
/// fields may be added.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct SessionEntry {
    /// The id of this session in the list. Fresh for every session.
    pub id: String,
    /// The account's username ([`Identity::id`]), or a grant's fixed id.
    pub username: String,
    /// The row id of the account the session belongs to (its
    /// [`SessionStamp`]) - what `POST /api/users/{id}/end-sessions` takes, so
    /// that "end all of this one's sessions" cannot reach another account
    /// that was given the same username since. `None` for a grant session and
    /// for a joining app's session: there is no account of this app.
    pub account_id: Option<i64>,
    pub display_name: String,
    pub role: String,
    /// `account`, or the grant kind (the strings of `identity.kind`).
    pub kind: String,
    /// When the session began, `YYYY-MM-DD HH:MM:SS` (UTC) - the format of
    /// the other timestamps of the API. Made from the wall clock at the
    /// moment of the answer minus the session's age; not stored.
    pub started_at: String,
    /// The last request of the session, same format. An open event stream's
    /// periodic re-check is not a request.
    pub last_active_at: String,
    /// Whether it was issued with "Remember me".
    pub remembered: bool,
    /// The address the session was established from, when known. Behind a
    /// reverse proxy this is the proxy's address (`X-Forwarded-For` is never
    /// read).
    pub ip: Option<String>,
    /// Whether this is the session that asked for the list.
    pub current: bool,
}

/// The answer of [`AuthState::list_sessions`]. `#[non_exhaustive]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct SessionList {
    /// Oldest first.
    pub sessions: Vec<SessionEntry>,
    /// How many public-viewer sessions (kind `publicViewer`) are live. They
    /// are anonymous and can be many, so they are counted, not listed.
    pub public_viewers: usize,
}

/// What [`AuthState::revoke_session`] ended, for the caller's audit row.
/// Deliberately without the address and without any token.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct RevokedSession {
    pub username: String,
    /// `account` (a grant session is never revoked this way).
    pub kind: String,
    /// Same format as [`SessionEntry::started_at`].
    pub started_at: String,
}

/// The refusal of ending the session the request itself came through.
pub const REVOKE_CURRENT_SESSION_MESSAGE: &str =
    "今のセッションは、ここからは終了できません。ログアウトを使ってください";

/// The refusal of ending a session that needs no credentials: its client
/// simply takes a new one.
pub const REVOKE_GRANT_SESSION_MESSAGE: &str =
    "資格情報なしのセッションは、ここからは終了できません";

/// A listed session while it is being checked.
struct Candidate {
    list_id: String,
    /// The stamp the next lookup is judged against.
    stamp: Option<SessionStamp>,
    /// Must the account be read again before this is shown?
    account: bool,
    username: String,
    entry: Option<SessionEntry>,
}

fn kind_text(grant: Option<&GrantKind>) -> String {
    grant.map_or("account", GrantKind::as_str).to_string()
}

/// `elapsed` on the state's clock as a wall-clock text, given that the
/// clock reads `now` at the wall-clock time `wall`.
fn wall_text(wall: SystemTime, now: Duration, elapsed: Duration) -> String {
    let age = now.saturating_sub(elapsed);
    iso_datetime_from_system_time(wall.checked_sub(age).unwrap_or(SystemTime::UNIX_EPOCH))
}

impl AuthState {
    /// Would `record` be let through right now, as far as memory can tell
    /// (lifetime and auth mode)? Never slides or removes anything.
    fn record_is_live(&self, tokens: &TokenTable, record: &TokenRecord, now: Duration) -> bool {
        !record.is_expired(now, &self.inner.policy_for(record)) && tokens.mode_admits(record)
    }

    /// Is `record` an account session this state would refuse whatever the
    /// account says - a joining app's token with no assertion behind it?
    fn unbound_external(&self, record: &TokenRecord) -> bool {
        #[cfg(feature = "identity")]
        {
            self.inner.external.is_some() && record.grant.is_none() && record.external.is_none()
        }
        #[cfg(not(feature = "identity"))]
        {
            let _ = record;
            false
        }
    }

    fn entry_of(
        &self,
        record: &TokenRecord,
        identity: &Identity,
        current: bool,
        wall: SystemTime,
        now: Duration,
    ) -> SessionEntry {
        SessionEntry {
            id: record.list_id.clone(),
            username: identity.id.clone(),
            account_id: record.stamp.map(|stamp| stamp.account_id),
            display_name: identity.name.clone(),
            role: identity.role.clone(),
            kind: kind_text(record.grant.as_ref()),
            started_at: wall_text(wall, now, record.issued_at),
            last_active_at: wall_text(wall, now, record.last_used),
            remembered: record.remembered,
            ip: record.login_ip.map(|ip| ip.to_string()),
            current,
        }
    }

    /// The sessions this state would let through right now (Issue #1363),
    /// for an administrator. `current_token` is the bearer token of the
    /// request asking (it marks [`SessionEntry::current`]); `None` when the
    /// caller is not one of these sessions (the desktop window).
    ///
    /// Left out: expired tokens, tokens the auth mode does not admit, and -
    /// while a [`SessionLookup`] is installed - account sessions whose
    /// account is gone or whose [`SessionStamp`] no longer matches (they end
    /// at their next request). Each account is read once. Public-viewer
    /// sessions are only counted. A joining app's sessions are listed as
    /// their last verified assertion describes them.
    ///
    /// Reading the list does not use the listed sessions: no idle window
    /// moves and nothing is removed. No lock is held while an account is
    /// read; afterwards the table is looked at once more, so a session that
    /// ended meanwhile (logout, revocation, expiry) is not shown, and when a
    /// session was re-bound meanwhile (its own password change) the accounts
    /// are read once more and every account session is judged again.
    ///
    /// `Err` when the account store could not answer: the whole list fails
    /// rather than show sessions nobody could check.
    pub async fn list_sessions(
        &self,
        current_token: Option<&str>,
    ) -> Result<SessionList, BantoError> {
        let lookup = self.session_lookup().cloned();
        let mut candidates: Vec<Candidate> = {
            let now = self.inner.clock.now();
            let tokens = self.inner.tokens.read().expect("auth token lock poisoned");
            tokens
                .records
                .values()
                .filter(|record| self.record_is_live(&tokens, record, now))
                .filter(|record| !self.unbound_external(record))
                .map(|record| Candidate {
                    list_id: record.list_id.clone(),
                    stamp: record.stamp,
                    account: lookup.is_some() && record.grant.is_none(),
                    username: record.identity.id.clone(),
                    entry: None,
                })
                .collect()
        };

        // Round 1 decides everything except a session re-bound while its
        // account was being read. Round 2 then reads the accounts once more
        // and judges EVERY account session again, so a session the first
        // read let through on an account state that was already changing is
        // not shown either.
        for _ in 0..2 {
            let mut accounts: HashMap<String, Option<SessionAccount>> = HashMap::new();
            if let Some(lookup) = &lookup {
                for candidate in candidates.iter().filter(|c| c.account) {
                    if !accounts.contains_key(&candidate.username) {
                        let account = lookup(candidate.username.clone()).await?;
                        accounts.insert(candidate.username.clone(), account);
                    }
                }
            }

            // The table as it is NOW, after every await of this round.
            let wall = SystemTime::now();
            let now = self.inner.clock.now();
            let tokens = self.inner.tokens.read().expect("auth token lock poisoned");
            let by_id: HashMap<&str, (&String, &TokenRecord)> = tokens
                .records
                .iter()
                .filter(|(_, record)| self.record_is_live(&tokens, record, now))
                .map(|(token, record)| (record.list_id.as_str(), (token, record)))
                .collect();
            candidates.retain_mut(|candidate| {
                let Some((token, record)) = by_id.get(candidate.list_id.as_str()) else {
                    return false;
                };
                let current = current_token == Some(token.as_str());
                if !candidate.account {
                    candidate.entry =
                        Some(self.entry_of(record, &record.identity, current, wall, now));
                    return true;
                }
                let account = accounts.get(&candidate.username).and_then(Option::as_ref);
                match account {
                    Some(account) if record.stamp == Some(account.stamp) => {
                        candidate.stamp = record.stamp;
                        candidate.entry =
                            Some(self.entry_of(record, &account.identity, current, wall, now));
                        true
                    }
                    // Still bound to what this round started from, and the
                    // store says otherwise: it ends at its next request.
                    _ if record.stamp == candidate.stamp => false,
                    // Re-bound meanwhile: this read cannot decide it.
                    _ => {
                        candidate.stamp = record.stamp;
                        candidate.entry = None;
                        true
                    }
                }
            });
            if candidates.iter().all(|candidate| candidate.entry.is_some()) {
                break;
            }
        }

        let mut public_viewers = 0;
        let mut sessions: Vec<SessionEntry> = Vec::new();
        for entry in candidates.into_iter().filter_map(|c| c.entry) {
            if entry.kind == GrantKind::PUBLIC_VIEWER {
                public_viewers += 1;
            } else {
                sessions.push(entry);
            }
        }
        sessions.sort_by(|a, b| (&a.started_at, &a.id).cmp(&(&b.started_at, &b.id)));
        Ok(SessionList {
            sessions,
            public_viewers,
        })
    }

    /// End the one session the list named `id` (Issue #1363): its token is
    /// removed, so its next request is refused like after a logout. A request
    /// already authorized runs to its end.
    ///
    /// Decided and removed under one lock:
    ///
    /// - no live session has this id (never existed, already ended, expired)
    ///   -> `NotFound` (resource `sessions`; the id is NOT echoed, so a
    ///   caller that sent something else by mistake does not get it back in
    ///   an error);
    /// - it is the session `current_token` belongs to -> refused
    ///   ([`REVOKE_CURRENT_SESSION_MESSAGE`]): that is what logout is for;
    /// - it is a grant session -> refused ([`REVOKE_GRANT_SESSION_MESSAGE`]):
    ///   its client would take a new one at once. Close the kind's condition
    ///   instead ([`AuthState::revoke_grant_tokens`]).
    ///
    /// An id is fresh for every issued token, so the id of a session that
    /// ended can never end a later one.
    pub fn revoke_session(
        &self,
        id: &str,
        current_token: Option<&str>,
    ) -> Result<RevokedSession, BantoError> {
        let wall = SystemTime::now();
        let now = self.inner.clock.now();
        let mut tokens = self.inner.tokens.write().expect("auth token lock poisoned");
        let found = tokens
            .records
            .iter()
            .find(|(_, record)| record.list_id == id)
            .filter(|(_, record)| self.record_is_live(&tokens, record, now))
            .map(|(token, record)| {
                (
                    token.clone(),
                    record.grant.is_some(),
                    RevokedSession {
                        username: record.identity.id.clone(),
                        kind: kind_text(record.grant.as_ref()),
                        started_at: wall_text(wall, now, record.issued_at),
                    },
                )
            });
        let Some((token, is_grant, revoked)) = found else {
            return Err(BantoError::NotFound {
                resource: "sessions".to_string(),
                id: String::new(),
            });
        };
        if current_token == Some(token.as_str()) {
            return Err(BantoError::Other(
                REVOKE_CURRENT_SESSION_MESSAGE.to_string(),
            ));
        }
        if is_grant {
            return Err(BantoError::Other(REVOKE_GRANT_SESSION_MESSAGE.to_string()));
        }
        tokens.records.remove(&token);
        Ok(revoked)
    }
}
