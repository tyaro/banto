//! Machine credentials (#1295). Local to this application, including when
//! accounts come from another issuer. The lookup and use stamp are atomic.
use crate::{settings::SettingsService, Role};
use argon2::password_hash::rand_core::{OsRng, RngCore};
use banto_core::BantoError;
use banto_storage::{storage_error, Db};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::time::{SystemTime, UNIX_EPOCH};

pub const MACHINE_TOKEN_PREFIX: &str = "bmt_";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MachineTokenInput {
    pub name: String,
    pub role: Role,
    pub expires_at: Option<i64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MachineTokenInfo {
    pub id: String,
    pub name: String,
    pub role: Role,
    pub expires_at: Option<i64>,
    pub last_used_at: Option<i64>,
    pub revoked: bool,
}

/// The one-time answer. Deliberately no Debug implementation.
#[derive(Serialize)]
pub struct IssuedMachineToken {
    pub token: String,
    pub info: MachineTokenInfo,
}

fn now() -> Result<i64, BantoError> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .map_err(|_| BantoError::Other("システム時刻を確認してください".into()))
}

fn verifier(token: &str) -> String {
    Sha256::digest(token.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

// SQLx supports numbered dollar parameters on both databases.
macro_rules! on_db {
    ($db:expr, $pool:ident => $query:expr) => {
        match $db {
            Db::Sqlite($pool) => $query.await,
            #[cfg(feature = "postgres")]
            Db::Postgres($pool) => $query.await,
        }
        .map_err(storage_error)
    };
}

impl SettingsService {
    pub async fn machine_tokens(&self) -> Result<Vec<MachineTokenInfo>, BantoError> {
        type Row = (String, String, String, Option<i64>, Option<i64>, bool);
        on_db!(self.db(), pool => sqlx::query_as::<_,Row>(
            "SELECT id,name,role,expires_at,last_used_at,revoked FROM machine_tokens ORDER BY name"
        ).fetch_all(pool))?
        .into_iter()
        .map(|(id, name, role, expires_at, last_used_at, revoked)| {
            Ok(MachineTokenInfo {
                id,
                name,
                role: role.parse()?,
                expires_at,
                last_used_at,
                revoked,
            })
        })
        .collect()
    }

    pub async fn issue_machine_token(
        &self,
        input: MachineTokenInput,
    ) -> Result<IssuedMachineToken, BantoError> {
        let name = input.name.trim().to_owned();
        if name.is_empty() || name.chars().count() > 64 || name.chars().any(char::is_control) {
            return Err(BantoError::BadRequest(
                "トークン名は制御文字を含めず、1〜64文字で指定してください".into(),
            ));
        }
        let issued = now()?;
        if input
            .expires_at
            .is_some_and(|expiration| expiration <= issued || expiration > 253_402_300_799)
        {
            return Err(BantoError::BadRequest(
                "有効期限に未来の日時を指定してください".into(),
            ));
        }
        let mut bytes = [0u8; 32];
        OsRng
            .try_fill_bytes(&mut bytes)
            .map_err(|_| BantoError::Other("トークンを生成できませんでした".into()))?;
        let secret: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        let token = format!("{MACHINE_TOKEN_PREFIX}{secret}");
        let id = uuid::Uuid::new_v4().to_string();
        let inserted = on_db!(self.db(),pool=>sqlx::query_scalar::<_,String>(
            "INSERT INTO machine_tokens(id,name,role,verifier,expires_at) VALUES ($1,$2,$3,$4,$5) ON CONFLICT(name) DO NOTHING RETURNING id"
        ).bind(&id).bind(&name).bind(input.role.as_str()).bind(verifier(&token)).bind(input.expires_at).fetch_optional(pool))?;
        if inserted.is_none() {
            return Err(BantoError::BadRequest(
                "このトークン名はすでに使われています".into(),
            ));
        }
        Ok(IssuedMachineToken {
            token,
            info: MachineTokenInfo {
                id,
                name,
                role: input.role,
                expires_at: input.expires_at,
                last_used_at: None,
                revoked: false,
            },
        })
    }

    pub async fn revoke_machine_token(&self, id: &str) -> Result<(), BantoError> {
        on_db!(self.db(),pool=>sqlx::query_scalar::<_,String>(
            "UPDATE machine_tokens SET revoked=TRUE WHERE id=$1 AND NOT revoked RETURNING id"
        ).bind(id).fetch_optional(pool))?
        .ok_or_else(|| BantoError::NotFound {
            resource: "machine_tokens".into(),
            id: id.into(),
        })?;
        Ok(())
    }

    pub async fn use_machine_token(
        &self,
        token: &str,
    ) -> Result<Option<(String, Role)>, BantoError> {
        let Some(secret) = token.strip_prefix(MACHINE_TOKEN_PREFIX) else {
            return Ok(None);
        };
        if secret.len() != 64 || !secret.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Ok(None);
        }
        let stamp = now()?;
        let row = on_db!(self.db(),pool=>sqlx::query_as::<_,(String,String)>(
            "UPDATE machine_tokens SET last_used_at=$1 WHERE verifier=$2 AND NOT revoked AND (expires_at IS NULL OR expires_at>$1) RETURNING name,role"
        ).bind(stamp).bind(verifier(token)).fetch_optional(pool))?;
        row.map(|(name, role)| Ok((name, role.parse()?)))
            .transpose()
    }
}
