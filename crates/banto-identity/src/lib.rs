//! 複数のアプリで利用者を共有するための、純粋な部品（[ADR-0042]、Issue #1195 段 B1）。
//!
//! 発行元（利用者とパスワードを持つアプリ）が Ed25519 で署名した**証明**を出し、参加のアプリが
//! それを確かめてセッションを作る。この crate が持つのは、形・署名・確かめ・規則だけ:
//!
//! - [`issue`]・[`Claims`]・[`Assertion`]: 証明の形 `bia1.<payload>.<署名>`（方式は固定。JWT ではない）。
//! - [`SigningKey`]・[`VerifyingKey`]・[`Kid`]: 鍵と `kid`。
//! - [`KeyList`]・[`Handover`]・[`follow_chain`]・[`chain_from`]: 鍵の一覧と、作り直しの引き継ぎの鎖。
//! - [`Joiner`]・[`NonceTable`]・[`PendingRequest`]: 参加の側の確かめ（`aud`・`iss`・`kid`・`nonce`・`ttl`）。
//!   `nonce` は、要求ごとの控えに結び付けて確かめる。
//! - [`open_for_review`]・[`ReviewCandidate`]・[`Renewal`]: 発行元の側の見直しの規則。
//! - [`RefreshPolicy`] は、参加の側の、見直しの時期と、発行元が止まっている間の規則。
//!
//! **IO を持たない**: ファイル・通信・DB・時計・乱数に触らない。鍵の種・`nonce`・時刻は引数で受ける。
//! 鍵の置き場、発行元への通信、`AuthState` への配線は、この crate の外（アプリと、`banto-server`・
//! `banto-admin-services` の feature `identity`）。
//!
//! 証明・`nonce`・秘密の鍵は `Debug` に中身を出さない。ログ・監査の `detail` にも入れないこと。
//!
//! [ADR-0042]: https://github.com/tyaro/banto/blob/main/docs/adr/0042-shared-identity-assertion.md

#![forbid(unsafe_code)]

mod assertion;
mod encoding;
mod error;
mod joiner;
mod key;
mod keylist;
mod policy;
mod review;
mod token;

#[cfg(test)]
mod tests;

pub use assertion::{
    issue, max_assertion_len, Assertion, Audience, Claims, Nonce, DEFAULT_TTL_SECS,
};
pub use error::{InvalidField, IssueError, VerifyError};
pub use joiner::{Joiner, MonotonicTime, NonceTable, NonceTableFull, PendingRequest};
pub use key::{Kid, SigningKey, VerifyingKey};
pub use keylist::{chain_from, follow_chain, Handover, KeyList};
pub use policy::{RefreshAction, RefreshDecision, RefreshOutcome, RefreshPolicy, RefreshState};
pub use review::{open_for_review, Fresh, IssuerState, Renewal, ReviewCandidate, Revoked};
pub use token::MAX_TOKEN_LEN;
