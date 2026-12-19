pub mod auth;
pub mod catalog;
pub mod cursor;
pub mod error;
pub mod inputs;
pub mod media;
pub mod offline;
pub mod orders;
pub mod stock;
pub mod transfers;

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
pub use crate::media::ImageFile;
pub use sklad_postgres::models;

#[derive(Clone)]
pub struct Service {
    pub db: Db,
    pub media_root: std::sync::Arc<std::path::PathBuf>,
}

impl Service {
    pub fn new(db: Db) -> Self {
        Self {
            db,
            media_root: std::sync::Arc::new(std::path::PathBuf::from("./data/media")),
        }
    }

    pub fn with_media_root(db: Db, media_root: impl Into<std::path::PathBuf>) -> Self {
        Self {
            db,
            media_root: std::sync::Arc::new(media_root.into()),
        }
    }

    pub fn require(
        &self,
        principal: &Principal,
        permission: Permission,
    ) -> Result<(), ServiceError> {
        if principal.is_api() && !api_scope_allows(&principal.api_scopes, permission) {
            return Err(ServiceError::forbidden(format!(
                "API-токен не имеет scope для {permission:?}"
            )));
        }
        if principal.role.can(permission) {
            Ok(())
        } else {
            Err(ServiceError::forbidden(format!(
                "роль {} не имеет права {permission:?}",
                principal.role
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

fn api_scope_allows(scopes: &[String], permission: Permission) -> bool {
    let has = |scope: &str| scopes.iter().any(|value| value == scope);
    match permission {
        Permission::CatalogRead | Permission::WarehousesRead | Permission::StockRead => {
            has("catalog:read") || has("stock:read") || has("offline:sync")
        }
        Permission::OrdersRead => has("orders:read") || has("orders:write") || has("offline:sync"),
        Permission::OrdersWrite => has("orders:write"),
        Permission::OrderFulfill | Permission::SaleCreate => {
            has("orders:write") || has("sales:write") || has("offline:sync")
        }
        Permission::SalesReadAll => has("orders:read") || has("orders:write") || has("sales:write"),
        Permission::WriteoffCreate | Permission::TransfersCreate => {
            has("offline:sync") || has("transfers:write")
        }
        Permission::OfflineSync => has("offline:sync"),
        Permission::PurchasePriceRead
        | Permission::CatalogWrite
        | Permission::LedgerRead
        | Permission::ReceiptCreate
        | Permission::RegisterTopup
        | Permission::RegisterReturn
        | Permission::UsersManage
        | Permission::WarehousesManage
        | Permission::RegistersManage
        | Permission::RegistersRead
        | Permission::SalesReadOwn
        | Permission::ApiTokensManage => false,
    }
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

#[derive(Debug, serde::Serialize, Deserialize)]
pub(crate) struct OrderCursor {
    pub id: Uuid,
}

#[derive(Debug, serde::Serialize, Deserialize)]
pub(crate) struct TransferCursor {
    pub id: Uuid,
}
