//! 発行元の鍵・`iss`・`igen`（ADR-0042 決定 §5）。
//!
//! **DB にもバックアップにも入れない**値なので、置き場は [`IssuerKeyStore`] でアプリが差し込む。
//! 置き場の保護（所有者・ACL）の確かめ、指紋の見比べはアプリの仕事で、ここは持たない
//! （ADR-0042 決定 §5・§9）。ファイルの既定の実装も持たない（試験用の [`MemoryIssuerKeyStore`] だけ）。
//!
//! [`IssuerSecrets`] は、置き場に書く 1 つのまとまり:
//!
//! - `iss`（発行元の id）と `igen`（発行元の世代）。
//! - 今の鍵の種と、あれば次の鍵の種（予定した作り直しの先）。
//! - 退いた鍵（公開鍵だけ）と、その鍵から次の鍵への引き継ぎの署名。古い順で、最後の引き継ぎの先が
//!   今の鍵。引き継ぎは消さない（作り直しを何回か逃したアプリが鎖で追いつくため）。

use std::fmt;
use std::sync::Mutex;

use argon2::password_hash::rand_core::{OsRng, RngCore};
use banto_core::BantoError;
use banto_identity::{chain_from, follow_chain, Handover, KeyList, Kid, SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};

/// 置き場に書く形の版。
const FORMAT_VERSION: u32 = 1;

fn random<const N: usize>() -> [u8; N] {
    let mut bytes = [0u8; N];
    OsRng.fill_bytes(&mut bytes);
    bytes
}

pub(super) fn hex_encode(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// 小文字の 16 進 64 桁だけを読む。
fn hex_decode_32(s: &str) -> Option<[u8; 32]> {
    let bytes = s.as_bytes();
    if bytes.len() != 64 {
        return None;
    }
    let nibble = |c: u8| match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        _ => None,
    };
    let mut out = [0u8; 32];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = (nibble(bytes[2 * i])? << 4) | nibble(bytes[2 * i + 1])?;
    }
    Some(out)
}

fn key_error(what: &str) -> BantoError {
    BantoError::Other(format!("identity: 発行元の鍵の置き場: {what}"))
}

#[derive(Clone)]
struct RetiredKey {
    key: VerifyingKey,
    /// `key` → 次の鍵（次に退いた鍵か、今の鍵）の引き継ぎ `bho1.…`。
    handover: String,
    /// 退いた時刻（発行元の時計、Unix 秒）。見直しに使える間を数える。
    retired_at: u64,
}

/// 発行元の秘密のまとまり。`Debug` には `iss`・`igen`・今の鍵の `kid` だけを出す。
///
/// 種はメモリの上で消さない（この crate は `zeroize` を持たない）。署名のたびに作る
/// [`SigningKey`] は、落とすときに中身を消す。
#[derive(Clone)]
pub struct IssuerSecrets {
    iss: String,
    igen: u64,
    current: [u8; 32],
    next: Option<[u8; 32]>,
    retired: Vec<RetiredKey>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Wire {
    v: u32,
    iss: String,
    igen: u64,
    current: String,
    next: Option<String>,
    retired: Vec<WireRetired>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct WireRetired {
    key: VerifyingKey,
    handover: String,
    retired_at: u64,
}

impl IssuerSecrets {
    /// 新しい発行元を作る: `iss`（128 ビットの乱数）と今の鍵を OS の乱数から作り、`igen` は 1。
    ///
    /// 呼ぶのは発行元を作るときの 1 回だけ（アプリの `prepare-identity` など）。置き場が空のときに
    /// [`super::IssuerService::open`] が黙って作ることはしない（発行元が入れ替わるのを黙って通さない）。
    pub fn generate() -> Self {
        Self {
            iss: hex_encode(&random::<16>()),
            igen: 1,
            current: random(),
            next: None,
            retired: Vec::new(),
        }
    }

    /// 置き場に書くバイト列（JSON）。**秘密の鍵の種を含む**。
    pub fn encode(&self) -> Vec<u8> {
        let wire = Wire {
            v: FORMAT_VERSION,
            iss: self.iss.clone(),
            igen: self.igen,
            current: hex_encode(&self.current),
            next: self.next.as_ref().map(|seed| hex_encode(seed)),
            retired: self
                .retired
                .iter()
                .map(|retired| WireRetired {
                    key: retired.key,
                    handover: retired.handover.clone(),
                    retired_at: retired.retired_at,
                })
                .collect(),
        };
        serde_json::to_vec(&wire).expect("issuer secrets serialize to JSON")
    }

    /// [`IssuerSecrets::encode`] のバイト列を読む。知らない欄・版・壊れた鍵・今の鍵に着かない鎖は断る。
    /// エラーの文に中身は入れない。
    pub fn decode(bytes: &[u8]) -> Result<Self, BantoError> {
        let wire: Wire = serde_json::from_slice(bytes).map_err(|_| key_error("読めない形"))?;
        if wire.v != FORMAT_VERSION {
            return Err(key_error("知らない版"));
        }
        let seed = |hex: &str| hex_decode_32(hex).ok_or_else(|| key_error("鍵の種が読めない"));
        let secrets = Self {
            iss: wire.iss,
            igen: wire.igen,
            current: seed(&wire.current)?,
            next: wire.next.as_deref().map(seed).transpose()?,
            retired: wire
                .retired
                .into_iter()
                .map(|retired| RetiredKey {
                    key: retired.key,
                    handover: retired.handover,
                    retired_at: retired.retired_at,
                })
                .collect(),
        };
        secrets.check()?;
        Ok(secrets)
    }

    /// `iss` の文法と、退いた鍵の鎖が今の鍵に着くこと。
    fn check(&self) -> Result<(), BantoError> {
        // 鍵の一覧に署名できる `iss`（小文字の 16 進、8〜32 バイト）か。
        self.key_list().map_err(|_| key_error("iss の形が違う"))?;
        if let Some(first) = self.retired.first() {
            let handovers: Vec<&str> = self.handovers();
            let reached = follow_chain(&self.iss, &first.key, &handovers)
                .map_err(|_| key_error("引き継ぎの鎖が確かめられない"))?;
            if reached != self.current_key() {
                return Err(key_error("引き継ぎの鎖が今の鍵に着かない"));
            }
        }
        Ok(())
    }

    fn handovers(&self) -> Vec<&str> {
        self.retired
            .iter()
            .map(|retired| retired.handover.as_str())
            .collect()
    }

    /// 発行元の id（証明の `iss`）。
    pub fn iss(&self) -> &str {
        &self.iss
    }

    /// 発行元の世代（証明の `igen`）。
    pub fn igen(&self) -> u64 {
        self.igen
    }

    /// 今の鍵（公開鍵）。指紋の見比べに使う。
    pub fn current_key(&self) -> VerifyingKey {
        self.signing_key().verifying_key()
    }

    /// 次の鍵（予定した作り直しの先）。用意していなければ `None`。
    pub fn next_key(&self) -> Option<VerifyingKey> {
        self.next
            .as_ref()
            .map(|seed| SigningKey::from_seed(seed).verifying_key())
    }

    /// `igen` を 1 つ進める（DB の復元・置き換えのとき）。進める前に出た証明は、同じ `sub`・`gen` でも
    /// 見直せなくなる（ADR-0042 決定 §4）。
    ///
    /// 動いている発行元では [`super::IssuerService::advance_igen`] を使う。こちらは、サービスを
    /// 組み立てる前（起動時のリストアの適用など）に、置き場の値を直接進めるための口。
    pub fn advance_igen(&mut self) -> Result<u64, BantoError> {
        self.igen = self
            .igen
            .checked_add(1)
            .ok_or_else(|| key_error("igen をこれ以上進められない"))?;
        Ok(self.igen)
    }

    pub(super) fn signing_key(&self) -> SigningKey {
        SigningKey::from_seed(&self.current)
    }

    /// 見直しで前の証明の署名を確かめる鍵: 今の鍵と、退いてから `window_secs` の内の鍵。
    /// 鎖を切った作り直しの前の鍵は、`retired` に残っていないので入らない。
    pub(super) fn review_keys(&self, now: u64, window_secs: u64) -> Vec<VerifyingKey> {
        std::iter::once(self.current_key())
            .chain(
                self.retired
                    .iter()
                    .filter(|retired| now < retired.retired_at.saturating_add(window_secs))
                    .map(|retired| retired.key),
            )
            .collect()
    }

    /// 今の鍵で署名した鍵の一覧 `bkl1.…`。
    pub(super) fn key_list(&self) -> Result<String, BantoError> {
        KeyList {
            iss: self.iss.clone(),
            current: self.current_key(),
            next: self.next_key(),
        }
        .sign(&self.signing_key())
        .map_err(|err| key_error(&err.to_string()))
    }

    /// `kid` の鍵から今の鍵までの引き継ぎの鎖。`kid` が今の鍵なら空。鎖に無い鍵は `None`。
    pub(super) fn chain_from(&self, kid: &Kid) -> Option<Vec<String>> {
        let keys: Vec<VerifyingKey> = self
            .retired
            .iter()
            .map(|retired| retired.key)
            .chain(std::iter::once(self.current_key()))
            .collect();
        let handovers = self.handovers();
        chain_from(&keys, &handovers, kid)
            .map(|chain| chain.iter().map(|token| (*token).to_owned()).collect())
    }

    /// 次の鍵を用意する（既にあればそのまま）。鍵の一覧の `next` に載る。
    pub(super) fn prepare_next(&mut self) -> VerifyingKey {
        let seed = self.next.get_or_insert_with(random);
        SigningKey::from_seed(seed).verifying_key()
    }

    /// 予定した作り直し: 「今の鍵 → 次の鍵」の引き継ぎを今の鍵で署名し、今の鍵を退かせる。
    /// 次の鍵を用意していなければ、ここで作る。
    pub(super) fn rotate(&mut self, now: u64) -> Result<VerifyingKey, BantoError> {
        let next_seed = self.next.take().unwrap_or_else(random);
        let from = self.signing_key();
        let to = SigningKey::from_seed(&next_seed).verifying_key();
        let handover =
            Handover::sign(&self.iss, &from, &to).map_err(|err| key_error(&err.to_string()))?;
        self.retired.push(RetiredKey {
            key: from.verifying_key(),
            handover,
            retired_at: now,
        });
        self.current = next_seed;
        Ok(to)
    }

    /// 漏れた・失ったときの作り直し: 引き継ぎを作らず、退いた鍵と鎖を捨てる（鎖を切る）。
    /// 前の鍵で署名した証明は見直せなくなり、参加のアプリは固定からやり直す。
    pub(super) fn replace(&mut self) -> VerifyingKey {
        self.current = random();
        self.next = None;
        self.retired.clear();
        self.current_key()
    }
}

impl fmt::Debug for IssuerSecrets {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("IssuerSecrets")
            .field("iss", &self.iss)
            .field("igen", &self.igen)
            .field("kid", &self.current_key().kid())
            .finish_non_exhaustive()
    }
}

/// 発行元の秘密の置き場（DB の外の、保護した置き場。ADR-0042 決定 §5）。アプリが実装する。
///
/// - 呼ぶのは [`super::IssuerService::open`]（読む）と、鍵・`igen` を変える操作（書く）だけ。
///   証明を出す・見直すたびには呼ばない（サービスがメモリに持つ）。
/// - `save` は、**書き終えてから**戻る（途中で落ちても前の内容か新しい内容のどちらかが残る形で書く）。
///   サービスは `save` が通ってから、メモリの値を入れ替える。
/// - 同期の関数にしてある。置き場は小さいファイル 1 つの想定で、操作はまれ（管理者の操作）。
pub trait IssuerKeyStore: Send + Sync {
    /// 置き場の中身。まだ作っていなければ `None`。
    fn load(&self) -> Result<Option<IssuerSecrets>, BantoError>;
    fn save(&self, secrets: &IssuerSecrets) -> Result<(), BantoError>;
}

/// メモリの置き場。**試験用**（プロセスが終われば鍵が消え、出した証明は全部見直せなくなる）。
#[derive(Default)]
pub struct MemoryIssuerKeyStore {
    slot: Mutex<Option<IssuerSecrets>>,
}

impl MemoryIssuerKeyStore {
    /// 空の置き場。
    pub fn empty() -> Self {
        Self::default()
    }

    /// `secrets` の入った置き場。
    pub fn with(secrets: IssuerSecrets) -> Self {
        Self {
            slot: Mutex::new(Some(secrets)),
        }
    }
}

impl IssuerKeyStore for MemoryIssuerKeyStore {
    fn load(&self) -> Result<Option<IssuerSecrets>, BantoError> {
        Ok(self
            .slot
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone())
    }

    fn save(&self, secrets: &IssuerSecrets) -> Result<(), BantoError> {
        *self
            .slot
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(secrets.clone());
        Ok(())
    }
}
