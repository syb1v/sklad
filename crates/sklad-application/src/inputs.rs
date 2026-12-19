use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use sklad_postgres::models::{DocumentView, UserView};

#[derive(Debug, Clone)]
pub struct Principal {
    pub user_id: Uuid,
    pub login: String,
    pub role: sklad_domain::Role,
    pub session_id: Uuid,
    pub csrf_hash: Vec<u8>,
}

#[derive(Debug, Deserialize)]
pub struct LoginInput {
    pub login: String,
    pub password: String,
}

#[derive(Debug, Serialize)]
pub struct LoginResult {
    pub user: UserView,
    pub token: String,
    pub csrf_token: String,
    pub expires_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct CreateUserInput {
    pub login: String,
    pub password: String,
    pub role: String,
}

#[derive(Debug, Deserialize)]
pub struct UpdateUserInput {
    pub role: Option<String>,
    pub is_active: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct CategoryInput {
    pub name: String,
    pub attribute_schema: Option<Value>,
}

#[derive(Debug, Deserialize)]
pub struct BrandInput {
    pub name: String,
}

#[derive(Debug, Deserialize)]
pub struct ProductCreateInput {
    pub article: String,
    pub category_id: Uuid,
    pub brand_id: Option<Uuid>,
    pub model: String,
    pub attributes: Option<Value>,
    pub purchase_price: Decimal,
    pub retail_price: Decimal,
    pub barcodes: Option<Vec<String>>,
}

#[derive(Debug, Deserialize)]
pub struct ProductUpdateInput {
    pub article: String,
    pub category_id: Uuid,
    pub brand_id: Option<Uuid>,
    pub model: String,
    pub attributes: Option<Value>,
    pub purchase_price: Decimal,
    pub retail_price: Decimal,
    pub row_version: i64,
}

#[derive(Debug, Deserialize)]
pub struct BarcodeInput {
    pub barcode: String,
}

#[derive(Debug, Deserialize)]
pub struct WarehouseCreateInput {
    pub code: String,
    pub name: String,
}

#[derive(Debug, Deserialize)]
pub struct WarehouseUpdateInput {
    pub name: String,
    pub is_active: bool,
}

#[derive(Debug, Deserialize)]
pub struct RegisterCreateInput {
    pub warehouse_id: Uuid,
    pub name: String,
}

#[derive(Debug, Deserialize)]
pub struct ReceiptInput {
    pub warehouse_id: Uuid,
    pub lines: Vec<ReceiptLineInput>,
}

#[derive(Debug, Deserialize)]
pub struct ReceiptLineInput {
    pub product_id: Uuid,
    pub qty: i64,
    pub unit_price: Decimal,
}

#[derive(Debug, Deserialize)]
pub struct QtyLineInput {
    pub product_id: Uuid,
    pub qty: i64,
}

#[derive(Debug, Deserialize)]
pub struct WriteoffInput {
    pub warehouse_id: Uuid,
    pub lines: Vec<QtyLineInput>,
}

#[derive(Debug, Deserialize)]
pub struct SaleInput {
    pub register_id: Uuid,
    pub lines: Vec<QtyLineInput>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PostDocumentResult {
    pub document: DocumentView,
    pub replayed: bool,
}
