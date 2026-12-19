pub mod auth;
pub mod catalog;
pub mod cursor;
pub mod error;
pub mod inputs;
pub mod stock;

use argon2::Argon2;
use argon2::password_hash::phc::PasswordHash;
use argon2::password_hash::{PasswordHasher, PasswordVerifier};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use sklad_domain::{Permission, Role};
use sklad_postgres::Db;
use uuid::Uuid;

use crate::error::ServiceError;

pub use crate::inputs::*;
pub use sklad_postgres::models;

#[derive(Clone)]
pub struct Service {
    pub db: Db,
}

impl Service {
    pub fn new(db: Db) -> Self {
        Self { db }
    }

    pub fn require(
        &self,
        principal: &Principal,
        permission: Permission,
    ) -> Result<(), ServiceError> {
        if principal.role.can(permission) {
            Ok(())
        } else {
            Err(ServiceError::forbidden(format!(
                "роль {} не имеет права {:?}",
                principal.role, permission
            )))
        }
    }

    pub fn verify_csrf(&self, principal: &Principal, token: &str) -> bool {
        let digest = sha256(token.as_bytes());
        digest == principal.csrf_hash
    }

    pub fn db_pool(&self) -> &sqlx::PgPool {
        &self.db.pool
    }
}

pub const DEFAULT_LIMIT: i64 = 50;
pub const MAX_LIMIT: i64 = 200;

pub fn normalize_limit(limit: Option<i64>) -> Result<i64, ServiceError> {
    let limit = limit.unwrap_or(DEFAULT_LIMIT);
    if !(1..=MAX_LIMIT).contains(&limit) {
        return Err(ServiceError::field(
            "limit",
            format!("допустимо от 1 до {MAX_LIMIT}"),
        ));
    }
    Ok(limit)
}

pub(crate) fn now() -> chrono::DateTime<chrono::Utc> {
    chrono::Utc::now()
}

pub(crate) fn new_id() -> Uuid {
    Uuid::now_v7()
}

pub(crate) fn sha256(bytes: &[u8]) -> Vec<u8> {
    Sha256::digest(bytes).to_vec()
}

pub(crate) fn random_secret() -> String {
    format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple())
}

pub(crate) fn hash_password(password: &str) -> Result<String, ServiceError> {
    Argon2::default()
        .hash_password(password.as_bytes())
        .map(|hash| hash.to_string())
        .map_err(|error| {
            tracing::error!(%error, "password hashing failed");
            ServiceError::internal("Не удалось сохранить пароль")
        })
}

pub(crate) fn verify_password(hash: &str, password: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(hash) else {
        return false;
    };
    Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok()
}

pub(crate) fn parse_role(value: &str) -> Result<Role, ServiceError> {
    value
        .parse::<Role>()
        .map_err(|_| ServiceError::field("role", "неизвестная роль"))
}

pub(crate) fn encode_cursor<T: serde::Serialize>(value: &T) -> Result<String, ServiceError> {
    cursor::encode(value)
}

pub(crate) fn decode_cursor<T: serde::de::DeserializeOwned>(
    value: &str,
) -> Result<T, ServiceError> {
    cursor::decode(value)
}

#[derive(Debug, serde::Serialize, Deserialize)]
pub(crate) struct DocumentCursor {
    pub id: Uuid,
}

#[derive(Debug, serde::Serialize, Deserialize)]
pub(crate) struct ProductCursor {
    pub article: String,
    pub id: Uuid,
}

#[derive(Debug, serde::Serialize, Deserialize)]
pub(crate) struct StockCursor {
    pub product_id: Uuid,
    pub warehouse_id: Uuid,
}

#[derive(Debug, serde::Serialize, Deserialize)]
pub(crate) struct MovementCursor {
    pub id: i64,
}
