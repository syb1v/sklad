use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use sklad_postgres::models::{
    ApiTokenView, AttributeField, DocumentView, OrderView, ProductView, TransferView, UserView,
};

#[derive(Debug, Clone)]
pub struct Principal {
    pub user_id: Uuid,
    pub login: String,
    pub role: sklad_domain::Role,
    pub session_id: Uuid,
    pub csrf_hash: Vec<u8>,
    pub api_token_id: Option<Uuid>,
    pub api_scopes: Vec<String>,
    pub offline_device_id: Option<Uuid>,
}

impl Principal {
    pub fn is_api(&self) -> bool {
        self.api_token_id.is_some()
    }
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
    #[serde(default)]
    pub attribute_fields: Option<Vec<AttributeField>>,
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
    #[serde(default)]
    pub name: Option<String>,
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
    #[serde(default)]
    pub name: Option<String>,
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
    #[serde(default)]
    pub register_id: Option<Uuid>,
    #[serde(default)]
    pub warehouse_id: Option<Uuid>,
    #[serde(default)]
    pub payment_method: Option<String>,
    #[serde(default)]
    pub payment_note: Option<String>,
    pub lines: Vec<QtyLineInput>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PostDocumentResult {
    pub document: DocumentView,
    pub replayed: bool,
}

#[derive(Debug, Deserialize)]
pub struct CreateApiTokenInput {
    pub name: String,
    pub scopes: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct CreateApiTokenResult {
    pub token: String,
    pub api_token: ApiTokenView,
}

#[derive(Debug, Deserialize)]
pub struct ReorderImagesInput {
    pub image_ids: Vec<Uuid>,
}

#[derive(Debug, Deserialize)]
pub struct CreateOrderInput {
    pub warehouse_id: Uuid,
    pub external_ref: Option<String>,
    pub comment: Option<String>,
    pub payment_method: Option<String>,
    pub payment_note: Option<String>,
    pub lines: Vec<QtyLineInput>,
}

#[derive(Debug, Deserialize)]
pub struct FulfillOrderInput {
    pub payment_method: String,
    pub payment_note: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct OrderResult {
    pub order: OrderView,
    pub replayed: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct OfflineSyncOpInput {
    pub client_op_id: Uuid,
    pub sequence: i64,
    pub kind: String,
    pub occurred_at: chrono::DateTime<chrono::Utc>,
    pub payload: serde_json::Value,
}

#[derive(Debug, Deserialize)]
pub struct OfflineSyncInput {
    pub device_id: Uuid,
    pub device_kind: String,
    pub label: Option<String>,
    pub ops: Vec<OfflineSyncOpInput>,
}

#[derive(Debug, Serialize)]
pub struct OfflineSyncOpResult {
    pub client_op_id: Uuid,
    pub sequence: i64,
    pub status: String,
    pub document_id: Option<Uuid>,
    pub error_code: Option<String>,
    pub error_detail: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct OfflineSyncResult {
    pub results: Vec<OfflineSyncOpResult>,
}

#[derive(Debug, Serialize)]
pub struct SearchProductResult {
    #[serde(flatten)]
    pub product: ProductView,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub available_qty: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct TransferInput {
    pub from_warehouse_id: Uuid,
    pub to_warehouse_id: Uuid,
    #[serde(default)]
    pub comment: Option<String>,
    pub lines: Vec<QtyLineInput>,
}

#[derive(Debug, Serialize)]
pub struct TransferResult {
    pub transfer: TransferView,
    pub replayed: bool,
}
