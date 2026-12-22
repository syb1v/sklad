use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserView {
    pub id: Uuid,
    pub login: String,
    pub role: String,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub row_version: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AttributeField {
    pub key: String,
    pub label: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub options: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CategoryView {
    pub id: Uuid,
    pub name: String,
    pub attribute_schema: serde_json::Value,
    pub attribute_fields: Vec<AttributeField>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub row_version: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct BrandView {
    pub id: Uuid,
    pub name: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub row_version: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProductView {
    pub id: Uuid,
    pub article: String,
    pub category_id: Uuid,
    pub category_name: String,
    pub brand_id: Option<Uuid>,
    pub brand_name: Option<String>,
    pub name: String,
    pub model: String,
    pub attributes: serde_json::Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub purchase_price: Option<Decimal>,
    pub retail_price: Decimal,
    pub barcodes: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<ProductImageView>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub row_version: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct ProductImageView {
    pub id: Uuid,
    pub product_id: Uuid,
    pub position: i16,
    pub mime: String,
    pub bytes: i64,
    pub width: i32,
    pub height: i32,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct ProductImageRecord {
    pub id: Uuid,
    pub product_id: Uuid,
    pub position: i16,
    pub original_key: String,
    pub card_key: Option<String>,
    pub thumb_key: Option<String>,
    pub mime: String,
    pub bytes: i64,
    pub width: i32,
    pub height: i32,
    pub sha256: Vec<u8>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct WarehouseView {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub row_version: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct RegisterView {
    pub id: Uuid,
    pub warehouse_id: Uuid,
    pub name: String,
    pub is_active: bool,
    pub location_id: Uuid,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub row_version: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct StockBalanceView {
    pub product_id: Uuid,
    pub article: String,
    pub model: String,
    pub category_name: String,
    pub brand_name: Option<String>,
    pub warehouse_id: Uuid,
    pub warehouse_name: String,
    pub on_hand_qty: i64,
    pub available_qty: i64,
    pub register_qty: i64,
    pub order_qty: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub purchase_price: Option<Decimal>,
    pub retail_price: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct DocumentLineView {
    pub line_no: i32,
    pub product_id: Uuid,
    pub article: String,
    pub model: String,
    pub qty: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit_price: Option<Decimal>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line_total: Option<Decimal>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentView {
    pub id: Uuid,
    pub kind: String,
    pub warehouse_id: Uuid,
    pub register_id: Option<Uuid>,
    pub source: String,
    pub offline: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub order_id: Option<Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub payment_method: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub payment_note: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub created_by_user_id: Option<Uuid>,
    pub occurred_at: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
    pub lines: Vec<DocumentLineView>,
    pub total: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct MovementView {
    pub id: i64,
    pub document_id: Uuid,
    pub document_kind: String,
    pub source: String,
    pub warehouse_id: Uuid,
    pub product_id: Uuid,
    pub article: String,
    pub model: String,
    pub qty_delta: i64,
    pub from_kind: Option<String>,
    pub to_kind: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone)]
pub struct SessionUser {
    pub session_id: Uuid,
    pub user_id: Uuid,
    pub login: String,
    pub role: String,
    pub is_active: bool,
    pub csrf_hash: Vec<u8>,
    pub expires_at: DateTime<Utc>,
    pub revoked_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocumentKind {
    Receipt,
    Sale,
    Writeoff,
}

impl DocumentKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            DocumentKind::Receipt => "receipt",
            DocumentKind::Sale => "sale",
            DocumentKind::Writeoff => "writeoff",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Backoffice,
    Pos,
}

impl Source {
    pub const fn as_str(self) -> &'static str {
        match self {
            Source::Backoffice => "backoffice",
            Source::Pos => "pos",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct OrderLineView {
    pub line_no: i32,
    pub product_id: Uuid,
    pub article: String,
    pub name: String,
    pub model: String,
    pub qty: i64,
    pub unit_price: Decimal,
    pub line_total: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrderView {
    pub id: Uuid,
    pub external_ref: Option<String>,
    pub warehouse_id: Uuid,
    pub status: String,
    pub comment: Option<String>,
    pub payment_method: Option<String>,
    pub payment_note: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub row_version: i64,
    pub lines: Vec<OrderLineView>,
    pub total: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct TransferLineView {
    pub line_no: i32,
    pub product_id: Uuid,
    pub article: String,
    pub name: String,
    pub model: String,
    pub qty: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransferView {
    pub id: Uuid,
    pub from_warehouse_id: Uuid,
    pub from_warehouse_name: String,
    pub to_warehouse_id: Uuid,
    pub to_warehouse_name: String,
    pub comment: Option<String>,
    pub created_at: DateTime<Utc>,
    pub lines: Vec<TransferLineView>,
    pub total_qty: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct ApiTokenView {
    pub id: Uuid,
    pub name: String,
    pub prefix: String,
    pub scopes: Vec<String>,
    pub created_at: DateTime<Utc>,
    pub expires_at: Option<DateTime<Utc>>,
    pub revoked_at: Option<DateTime<Utc>>,
    pub last_used_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone)]
pub struct ApiTokenAuth {
    pub token_id: Uuid,
    pub scopes: Vec<String>,
    pub created_by_user_id: Uuid,
    pub login: String,
    pub role: String,
    pub is_active: bool,
}

#[derive(Debug, Clone)]
pub enum DocFilter {
    All,
    Kind(DocumentKind),
}

impl DocFilter {
    pub fn kind_str(&self) -> Option<&'static str> {
        match self {
            DocFilter::All => None,
            DocFilter::Kind(kind) => Some(kind.as_str()),
        }
    }
}
