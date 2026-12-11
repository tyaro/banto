//! Ed25519 の鍵と `kid`（ADR-0042 決定 §2・§4）。
//!
//! 署名の crate（`ed25519-dalek`）の型は、この crate の公開 API に出さない。

use std::fmt;

use ed25519_dalek::Signer as _;
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use crate::encoding::{hex_decode, hex_encode};
use crate::error::InvalidField;

/// 署名する対象は「用途の前置き＋改行＋ payload のバイト列」。用途をまたいで署名を使い回せない。
fn message(context: &str, payload: &[u8]) -> Vec<u8> {
    let mut msg = Vec::with_capacity(context.len() + 1 + payload.len());
    msg.extend_from_slice(context.as_bytes());
    msg.push(b'\n');
    msg.extend_from_slice(payload);
    msg
}

/// 鍵の id: 公開鍵（32 バイト）の SHA-256 の先頭 16 バイト。文字列では小文字の 16 進 32 桁。
#[derive(Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Kid([u8; 16]);

impl Kid {
    fn of(public_key: &[u8; 32]) -> Self {
        let digest = Sha256::digest(public_key);
        let mut id = [0u8; 16];
        id.copy_from_slice(&digest[..16]);
        Self(id)
    }

    /// 小文字の 16 進 32 桁から読む。
    pub fn parse(s: &str) -> Result<Self, InvalidField> {
        hex_decode(s).map(Self).ok_or(InvalidField("kid"))
    }
}

impl fmt::Display for Kid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&hex_encode(&self.0))
    }
}

impl fmt::Debug for Kid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Kid({self})")
    }
}

impl TryFrom<String> for Kid {
    type Error = InvalidField;
    fn try_from(s: String) -> Result<Self, Self::Error> {
        Self::parse(&s)
    }
}

impl From<Kid> for String {
    fn from(kid: Kid) -> Self {
        kid.to_string()
    }
}

/// 発行元の秘密の鍵。32 バイトの種から作る（種は呼び出し側が OS の乱数から渡す）。
///
/// 落とすときに中身を消す（`ed25519-dalek` の `zeroize`）。`Debug` には `kid` だけを出す。
/// `Clone` は持たない。
pub struct SigningKey {
    inner: ed25519_dalek::SigningKey,
}

impl SigningKey {
    /// 種から鍵を作る。種の写しは持たない（渡した側の種は、渡した側が消す）。
    pub fn from_seed(seed: &[u8; 32]) -> Self {
        Self {
            inner: ed25519_dalek::SigningKey::from_bytes(seed),
        }
    }

    pub fn verifying_key(&self) -> VerifyingKey {
        VerifyingKey {
            inner: self.inner.verifying_key(),
        }
    }

    pub fn kid(&self) -> Kid {
        self.verifying_key().kid()
    }

    pub(crate) fn sign(&self, context: &str, payload: &[u8]) -> [u8; 64] {
        self.inner.sign(&message(context, payload)).to_bytes()
    }
}

impl fmt::Debug for SigningKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SigningKey")
            .field("kid", &self.kid())
            .finish_non_exhaustive()
    }
}

/// 公開鍵。文字列では小文字の 16 進 64 桁。
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct VerifyingKey {
    inner: ed25519_dalek::VerifyingKey,
}

impl VerifyingKey {
    /// 曲線の上に無い点と、小さい位数の点（どの文にも通る署名が作れる）は断る。
    pub fn from_bytes(bytes: &[u8; 32]) -> Result<Self, InvalidField> {
        let inner =
            ed25519_dalek::VerifyingKey::from_bytes(bytes).map_err(|_| InvalidField("key"))?;
        if inner.is_weak() {
            return Err(InvalidField("key"));
        }
        Ok(Self { inner })
    }

    pub fn from_hex(s: &str) -> Result<Self, InvalidField> {
        let bytes = hex_decode::<32>(s).ok_or(InvalidField("key"))?;
        Self::from_bytes(&bytes)
    }

    pub fn to_bytes(&self) -> [u8; 32] {
        self.inner.to_bytes()
    }

    pub fn to_hex(&self) -> String {
        hex_encode(&self.to_bytes())
    }

    pub fn kid(&self) -> Kid {
        Kid::of(&self.to_bytes())
    }

    /// `verify_strict`: 小さい位数の公開鍵と、正規でない署名を断る（ADR-0042 決定 §2）。
    pub(crate) fn verify(&self, context: &str, payload: &[u8], signature: &[u8; 64]) -> bool {
        let signature = ed25519_dalek::Signature::from_bytes(signature);
        self.inner
            .verify_strict(&message(context, payload), &signature)
            .is_ok()
    }
}

impl fmt::Debug for VerifyingKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "VerifyingKey({})", self.kid())
    }
}

impl TryFrom<String> for VerifyingKey {
    type Error = InvalidField;
    fn try_from(s: String) -> Result<Self, Self::Error> {
        Self::from_hex(&s)
    }
}

impl From<VerifyingKey> for String {
    fn from(key: VerifyingKey) -> Self {
        key.to_hex()
    }
}
