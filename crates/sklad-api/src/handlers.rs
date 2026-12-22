use axum::Json;
use axum::extract::{Multipart, Path, State};
use axum::http::header::{self, HeaderMap};
use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sklad_application::error::ServiceError;
use sklad_application::inputs::{
    BarcodeInput, BrandInput, CategoryInput, CreateApiTokenInput, CreateApiTokenResult,
    CreateOrderInput, CreateUserInput, FulfillOrderInput, LoginInput, OfflineSyncInput,
    OfflineSyncResult, ProductCreateInput, ProductUpdateInput, ReceiptInput, RegisterCreateInput,
    ReorderImagesInput, SaleInput, SearchProductResult, TransferInput, UpdateUserInput,
    WarehouseCreateInput, WarehouseUpdateInput, WriteoffInput,
};
use sklad_application::models::{
    ApiTokenView, BrandView, CategoryView, DocumentView, MovementView, OrderView, Page,
    ProductImageView, ProductView, RegisterView, StockBalanceView, TransferView, UserView,
    WarehouseView,
};
use sklad_application::{ImageFile, PostDocumentResult};
use uuid::Uuid;

use crate::AppState;
use crate::error::ApiError;
use crate::extract::{ApiJson, ApiQuery, AuthUser};

#[derive(Debug, Deserialize)]
pub struct CursorQuery {
    cursor: Option<String>,
    limit: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct ProductsQuery {
    search: Option<String>,
    category_id: Option<Uuid>,
    brand_id: Option<Uuid>,
    cursor: Option<String>,
    limit: Option<i64>,
    #[serde(default)]
    include_images: bool,
}

#[derive(Debug, Deserialize)]
pub struct SearchQuery {
    q: String,
    warehouse_id: Option<Uuid>,
    limit: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct ProductAvailabilityQuery {
    warehouse_id: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
pub struct OrdersQuery {
    status: Option<String>,
    cursor: Option<String>,
    limit: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct StockQuery {
    warehouse_id: Option<Uuid>,
    cursor: Option<String>,
    limit: Option<i64>,
}

#[derive(Debug, Serialize)]
struct LoginResponse {
    user: UserView,
    csrf_token: String,
    expires_at: DateTime<Utc>,
    #[serde(skip_serializing_if = "Option::is_none")]
    token: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct MeResponse {
    id: Uuid,
    login: String,
    role: String,
}

pub async fn health(State(state): State<AppState>) -> Result<Json<serde_json::Value>, ApiError> {
    sqlx::query_scalar::<_, i32>("SELECT 1")
        .fetch_one(state.service.db_pool())
        .await
        .map_err(|error| ApiError(ServiceError::from(error)))?;
    Ok(Json(serde_json::json!({
        "status": "ok",
        "version": state.version,
    })))
}

pub async fn login(
    State(state): State<AppState>,
    headers: HeaderMap,
    ApiJson(input): ApiJson<LoginInput>,
) -> Result<Response, ApiError> {
    let result = state.service.login(input).await.map_err(ApiError)?;
    let desktop = headers
        .get("x-client")
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.eq_ignore_ascii_case("desktop"));
    let cookie = session_cookie(&result.token, state.cookie_secure);
    let response = LoginResponse {
        user: result.user,
        csrf_token: result.csrf_token,
        expires_at: result.expires_at,
        token: desktop.then_some(result.token),
    };
    Ok(([(header::SET_COOKIE, cookie)], Json(response)).into_response())
}

pub async fn logout(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
) -> Result<Response, ApiError> {
    state.service.logout(&principal).await.map_err(ApiError)?;
    let cookie = clear_cookie(state.cookie_secure);
    Ok((StatusCode::NO_CONTENT, [(header::SET_COOKIE, cookie)]).into_response())
}

pub async fn me(AuthUser(principal): AuthUser) -> Json<MeResponse> {
    Json(MeResponse {
        id: principal.user_id,
        login: principal.login,
        role: principal.role.as_str().to_owned(),
    })
}

pub async fn list_users(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
) -> Result<Json<Vec<UserView>>, ApiError> {
    Ok(Json(
        state
            .service
            .list_users(&principal)
            .await
            .map_err(ApiError)?,
    ))
}

pub async fn create_user(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    ApiJson(input): ApiJson<CreateUserInput>,
) -> Result<(StatusCode, Json<UserView>), ApiError> {
    let user = state
        .service
        .create_user(&principal, input)
        .await
        .map_err(ApiError)?;
    Ok((StatusCode::CREATED, Json(user)))
}

pub async fn update_user(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(id): Path<Uuid>,
    ApiJson(input): ApiJson<UpdateUserInput>,
) -> Result<Json<UserView>, ApiError> {
    Ok(Json(
        state
            .service
            .update_user(&principal, id, input)
            .await
            .map_err(ApiError)?,
    ))
}

pub async fn list_categories(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
) -> Result<Json<Vec<CategoryView>>, ApiError> {
    Ok(Json(
        state
            .service
            .list_categories(&principal)
            .await
            .map_err(ApiError)?,
    ))
}

pub async fn create_category(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    ApiJson(input): ApiJson<CategoryInput>,
) -> Result<(StatusCode, Json<CategoryView>), ApiError> {
    let category = state
        .service
        .create_category(&principal, input)
        .await
        .map_err(ApiError)?;
    Ok((StatusCode::CREATED, Json(category)))
}

pub async fn update_category(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(id): Path<Uuid>,
    ApiJson(input): ApiJson<CategoryInput>,
) -> Result<Json<CategoryView>, ApiError> {
    Ok(Json(
        state
            .service
            .update_category(&principal, id, input)
            .await
            .map_err(ApiError)?,
    ))
}

pub async fn delete_category(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    state
        .service
        .delete_category(&principal, id)
        .await
        .map_err(ApiError)?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn list_brands(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
) -> Result<Json<Vec<BrandView>>, ApiError> {
    Ok(Json(
        state
            .service
            .list_brands(&principal)
            .await
            .map_err(ApiError)?,
    ))
}

pub async fn create_brand(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    ApiJson(input): ApiJson<BrandInput>,
) -> Result<(StatusCode, Json<BrandView>), ApiError> {
    let brand = state
        .service
        .create_brand(&principal, input)
        .await
        .map_err(ApiError)?;
    Ok((StatusCode::CREATED, Json(brand)))
}

pub async fn update_brand(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(id): Path<Uuid>,
    ApiJson(input): ApiJson<BrandInput>,
) -> Result<Json<BrandView>, ApiError> {
    Ok(Json(
        state
            .service
            .update_brand(&principal, id, input)
            .await
            .map_err(ApiError)?,
    ))
}

pub async fn delete_brand(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    state
        .service
        .delete_brand(&principal, id)
        .await
        .map_err(ApiError)?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn list_products(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    ApiQuery(query): ApiQuery<ProductsQuery>,
) -> Result<Json<Page<ProductView>>, ApiError> {
    let page = state
        .service
        .list_products(
            &principal,
            query.search.as_deref(),
            query.category_id,
            query.brand_id,
            query.cursor.as_deref(),
            query.limit,
            query.include_images,
        )
        .await
        .map_err(ApiError)?;
    Ok(Json(page))
}

pub async fn create_product(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    ApiJson(input): ApiJson<ProductCreateInput>,
) -> Result<(StatusCode, Json<ProductView>), ApiError> {
    let product = state
        .service
        .create_product(&principal, input)
        .await
        .map_err(ApiError)?;
    Ok((StatusCode::CREATED, Json(product)))
}

pub async fn get_product(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(id): Path<Uuid>,
    ApiQuery(query): ApiQuery<ProductAvailabilityQuery>,
) -> Result<Json<SearchProductResult>, ApiError> {
    let product = state
        .service
        .get_product(&principal, id)
        .await
        .map_err(ApiError)?;
    let available_qty = match query.warehouse_id {
        Some(warehouse_id) => state
            .service
            .product_availability(&principal, product.id, warehouse_id)
            .await
            .map_err(ApiError)?,
        None => None,
    };
    Ok(Json(SearchProductResult {
        product,
        available_qty,
    }))
}

pub async fn update_product(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(id): Path<Uuid>,
    ApiJson(input): ApiJson<ProductUpdateInput>,
) -> Result<Json<ProductView>, ApiError> {
    Ok(Json(
        state
            .service
            .update_product(&principal, id, input)
            .await
            .map_err(ApiError)?,
    ))
}

pub async fn delete_product(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    state
        .service
        .delete_product(&principal, id)
        .await
        .map_err(ApiError)?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn add_barcode(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(id): Path<Uuid>,
    ApiJson(input): ApiJson<BarcodeInput>,
) -> Result<Json<ProductView>, ApiError> {
    Ok(Json(
        state
            .service
            .add_barcode(&principal, id, input)
            .await
            .map_err(ApiError)?,
    ))
}

pub async fn delete_barcode(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path((id, barcode)): Path<(Uuid, String)>,
) -> Result<Json<ProductView>, ApiError> {
    Ok(Json(
        state
            .service
            .delete_barcode(&principal, id, &barcode)
            .await
            .map_err(ApiError)?,
    ))
}

pub async fn lookup_barcode(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(barcode): Path<String>,
    ApiQuery(query): ApiQuery<ProductAvailabilityQuery>,
) -> Result<Json<SearchProductResult>, ApiError> {
    let product = state
        .service
        .find_product_by_barcode(&principal, &barcode)
        .await
        .map_err(ApiError)?;
    let available_qty = match query.warehouse_id {
        Some(warehouse_id) => state
            .service
            .product_availability(&principal, product.id, warehouse_id)
            .await
            .map_err(ApiError)?,
        None => None,
    };
    Ok(Json(SearchProductResult {
        product,
        available_qty,
    }))
}

pub async fn list_warehouses(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
) -> Result<Json<Vec<WarehouseView>>, ApiError> {
    Ok(Json(
        state
            .service
            .list_warehouses(&principal)
            .await
            .map_err(ApiError)?,
    ))
}

pub async fn create_warehouse(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    ApiJson(input): ApiJson<WarehouseCreateInput>,
) -> Result<(StatusCode, Json<WarehouseView>), ApiError> {
    let warehouse = state
        .service
        .create_warehouse(&principal, input)
        .await
        .map_err(ApiError)?;
    Ok((StatusCode::CREATED, Json(warehouse)))
}

pub async fn update_warehouse(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(id): Path<Uuid>,
    ApiJson(input): ApiJson<WarehouseUpdateInput>,
) -> Result<Json<WarehouseView>, ApiError> {
    Ok(Json(
        state
            .service
            .update_warehouse(&principal, id, input)
            .await
            .map_err(ApiError)?,
    ))
}

pub async fn list_registers(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
) -> Result<Json<Vec<RegisterView>>, ApiError> {
    Ok(Json(
        state
            .service
            .list_registers(&principal)
            .await
            .map_err(ApiError)?,
    ))
}

pub async fn create_register(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    ApiJson(input): ApiJson<RegisterCreateInput>,
) -> Result<(StatusCode, Json<RegisterView>), ApiError> {
    let register = state
        .service
        .create_register(&principal, input)
        .await
        .map_err(ApiError)?;
    Ok((StatusCode::CREATED, Json(register)))
}

pub async fn list_stock_balances(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    ApiQuery(query): ApiQuery<StockQuery>,
) -> Result<Json<Page<StockBalanceView>>, ApiError> {
    let page = state
        .service
        .list_stock_balances(
            &principal,
            query.warehouse_id,
            query.cursor.as_deref(),
            query.limit,
        )
        .await
        .map_err(ApiError)?;
    Ok(Json(page))
}

pub async fn list_movements(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    ApiQuery(query): ApiQuery<CursorQuery>,
) -> Result<Json<Page<MovementView>>, ApiError> {
    let page = state
        .service
        .list_movements(&principal, query.cursor.as_deref(), query.limit)
        .await
        .map_err(ApiError)?;
    Ok(Json(page))
}

pub async fn post_receipt(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    headers: HeaderMap,
    ApiJson(input): ApiJson<ReceiptInput>,
) -> Result<Response, ApiError> {
    let key = idempotency_key(&headers)?;
    let result = state
        .service
        .post_receipt(&principal, &key, input)
        .await
        .map_err(ApiError)?;
    Ok(document_post_response(result))
}

pub async fn list_receipts(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    ApiQuery(query): ApiQuery<CursorQuery>,
) -> Result<Json<Page<DocumentView>>, ApiError> {
    list_documents(&state, &principal, Some("receipt"), query).await
}

pub async fn get_receipt(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(id): Path<Uuid>,
) -> Result<Json<DocumentView>, ApiError> {
    get_typed_document(&state, &principal, id, "receipt").await
}

pub async fn post_writeoff(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    headers: HeaderMap,
    ApiJson(input): ApiJson<WriteoffInput>,
) -> Result<Response, ApiError> {
    let key = idempotency_key(&headers)?;
    let result = state
        .service
        .post_writeoff(&principal, &key, input)
        .await
        .map_err(ApiError)?;
    Ok(document_post_response(result))
}

pub async fn list_writeoffs(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    ApiQuery(query): ApiQuery<CursorQuery>,
) -> Result<Json<Page<DocumentView>>, ApiError> {
    list_documents(&state, &principal, Some("writeoff"), query).await
}

pub async fn get_writeoff(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(id): Path<Uuid>,
) -> Result<Json<DocumentView>, ApiError> {
    get_typed_document(&state, &principal, id, "writeoff").await
}

pub async fn post_sale(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    headers: HeaderMap,
    ApiJson(input): ApiJson<SaleInput>,
) -> Result<Response, ApiError> {
    let key = idempotency_key(&headers)?;
    let result = state
        .service
        .post_sale(&principal, &key, input)
        .await
        .map_err(ApiError)?;
    Ok(document_post_response(result))
}

pub async fn list_sales(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    ApiQuery(query): ApiQuery<CursorQuery>,
) -> Result<Json<Page<DocumentView>>, ApiError> {
    list_documents(&state, &principal, Some("sale"), query).await
}

pub async fn get_sale(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(id): Path<Uuid>,
) -> Result<Json<DocumentView>, ApiError> {
    get_typed_document(&state, &principal, id, "sale").await
}

async fn list_documents(
    state: &AppState,
    principal: &sklad_application::inputs::Principal,
    kind: Option<&str>,
    query: CursorQuery,
) -> Result<Json<Page<DocumentView>>, ApiError> {
    let page = state
        .service
        .list_documents(principal, kind, query.cursor.as_deref(), query.limit)
        .await
        .map_err(ApiError)?;
    Ok(Json(page))
}

async fn get_typed_document(
    state: &AppState,
    principal: &sklad_application::inputs::Principal,
    id: Uuid,
    kind: &str,
) -> Result<Json<DocumentView>, ApiError> {
    let doc = state
        .service
        .get_document(principal, id)
        .await
        .map_err(ApiError)?;
    if doc.kind != kind {
        return Err(ApiError(ServiceError::not_found("Документ не найден")));
    }
    Ok(Json(doc))
}

fn document_post_response(result: PostDocumentResult) -> Response {
    let status = if result.replayed {
        StatusCode::OK
    } else {
        StatusCode::CREATED
    };
    let mut headers = HeaderMap::new();
    if result.replayed {
        headers.insert("idempotency-replayed", HeaderValue::from_static("true"));
    }
    (status, headers, Json(result.document)).into_response()
}

fn idempotency_key(headers: &HeaderMap) -> Result<String, ApiError> {
    headers
        .get("idempotency-key")
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| {
            ApiError(ServiceError::field(
                "Idempotency-Key",
                "заголовок обязателен",
            ))
        })
}

fn session_cookie(token: &str, secure: bool) -> String {
    format!(
        "sklad_session={token}; HttpOnly; SameSite=Lax; Path=/; Max-Age=604800{}",
        if secure { "; Secure" } else { "" }
    )
}

fn clear_cookie(secure: bool) -> String {
    format!(
        "sklad_session=; HttpOnly; SameSite=Lax; Path=/; Max-Age=0{}",
        if secure { "; Secure" } else { "" }
    )
}

pub async fn search_products(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    ApiQuery(query): ApiQuery<SearchQuery>,
) -> Result<Json<Vec<SearchProductResult>>, ApiError> {
    let results = state
        .service
        .search_products(&principal, &query.q, query.warehouse_id, query.limit)
        .await
        .map_err(ApiError)?;
    Ok(Json(results))
}

pub async fn list_api_tokens(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
) -> Result<Json<Vec<ApiTokenView>>, ApiError> {
    Ok(Json(
        state
            .service
            .list_api_tokens(&principal)
            .await
            .map_err(ApiError)?,
    ))
}

pub async fn create_api_token(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    ApiJson(input): ApiJson<CreateApiTokenInput>,
) -> Result<(StatusCode, Json<CreateApiTokenResult>), ApiError> {
    let result = state
        .service
        .create_api_token(&principal, input)
        .await
        .map_err(ApiError)?;
    Ok((StatusCode::CREATED, Json(result)))
}

pub async fn revoke_api_token(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(id): Path<Uuid>,
) -> Result<Json<ApiTokenView>, ApiError> {
    Ok(Json(
        state
            .service
            .revoke_api_token(&principal, id)
            .await
            .map_err(ApiError)?,
    ))
}

pub async fn list_product_images(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(id): Path<Uuid>,
) -> Result<Json<Vec<ProductImageView>>, ApiError> {
    Ok(Json(
        state
            .service
            .list_product_images(&principal, id)
            .await
            .map_err(ApiError)?,
    ))
}

pub async fn upload_product_image(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(id): Path<Uuid>,
    mut multipart: Multipart,
) -> Result<(StatusCode, Json<ProductImageView>), ApiError> {
    let mut bytes: Option<Vec<u8>> = None;
    let mut position: Option<i16> = None;
    loop {
        let field = multipart
            .next_field()
            .await
            .map_err(|error| ApiError(ServiceError::validation(format!("multipart: {error}"))))?;
        let Some(field) = field else { break };
        let name = field.name().unwrap_or_default().to_owned();
        match name.as_str() {
            "file" => {
                let data = field
                    .bytes()
                    .await
                    .map_err(|error| ApiError(ServiceError::validation(error.to_string())))?;
                bytes = Some(data.to_vec());
            }
            "position" => {
                let text = field
                    .text()
                    .await
                    .map_err(|error| ApiError(ServiceError::validation(error.to_string())))?;
                if !text.trim().is_empty() {
                    position = Some(text.trim().parse::<i16>().map_err(|_| {
                        ApiError(ServiceError::field("position", "позиция от 1 до 10"))
                    })?);
                }
            }
            _ => {}
        }
    }
    let bytes = bytes.ok_or_else(|| ApiError(ServiceError::field("file", "файл не передан")))?;
    let image = state
        .service
        .upload_product_image(&principal, id, bytes, position)
        .await
        .map_err(ApiError)?;
    Ok((StatusCode::CREATED, Json(image)))
}

pub async fn delete_product_image(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path((id, image_id)): Path<(Uuid, Uuid)>,
) -> Result<StatusCode, ApiError> {
    state
        .service
        .delete_product_image(&principal, id, image_id)
        .await
        .map_err(ApiError)?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn reorder_product_images(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(id): Path<Uuid>,
    ApiJson(input): ApiJson<ReorderImagesInput>,
) -> Result<Json<Vec<ProductImageView>>, ApiError> {
    Ok(Json(
        state
            .service
            .reorder_product_images(&principal, id, input)
            .await
            .map_err(ApiError)?,
    ))
}

pub async fn get_product_image(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(image_id): Path<Uuid>,
) -> Result<Response, ApiError> {
    let file: ImageFile = state
        .service
        .get_product_image_file(&principal, image_id)
        .await
        .map_err(ApiError)?;
    let etag = format!("\"{}\"", hex_bytes(&file.sha256));
    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(&file.mime).map_err(|_| ApiError(ServiceError::internal("MIME")))?,
    );
    headers.insert(
        header::ETAG,
        HeaderValue::from_str(&etag).map_err(|_| ApiError(ServiceError::internal("ETag")))?,
    );
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, max-age=3600"),
    );
    Ok((headers, file.bytes).into_response())
}

fn hex_bytes(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
    }
    out
}

pub async fn create_order(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    headers: HeaderMap,
    ApiJson(input): ApiJson<CreateOrderInput>,
) -> Result<Response, ApiError> {
    let key = idempotency_key(&headers)?;
    let result = state
        .service
        .create_order(&principal, &key, input)
        .await
        .map_err(ApiError)?;
    let muted = result.replayed;
    let order = result.order;
    let status = if muted {
        StatusCode::OK
    } else {
        StatusCode::CREATED
    };
    let mut out_headers = HeaderMap::new();
    if muted {
        out_headers.insert("idempotency-replayed", HeaderValue::from_static("true"));
    }
    Ok((status, out_headers, Json(order)).into_response())
}

pub async fn list_orders(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    ApiQuery(query): ApiQuery<OrdersQuery>,
) -> Result<Json<Page<OrderView>>, ApiError> {
    let page = state
        .service
        .list_orders(
            &principal,
            query.status.as_deref(),
            query.cursor.as_deref(),
            query.limit,
        )
        .await
        .map_err(ApiError)?;
    Ok(Json(page))
}

pub async fn get_order(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(id): Path<Uuid>,
) -> Result<Json<OrderView>, ApiError> {
    Ok(Json(
        state
            .service
            .get_order(&principal, id)
            .await
            .map_err(ApiError)?,
    ))
}

pub async fn cancel_order(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(id): Path<Uuid>,
) -> Result<Response, ApiError> {
    let result = state
        .service
        .cancel_order(&principal, id)
        .await
        .map_err(ApiError)?;
    let replayed = result.replayed;
    let mut headers = HeaderMap::new();
    if replayed {
        headers.insert("idempotency-replayed", HeaderValue::from_static("true"));
    }
    Ok((StatusCode::OK, headers, Json(result.order)).into_response())
}

pub async fn fulfill_order(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(id): Path<Uuid>,
    ApiJson(input): ApiJson<FulfillOrderInput>,
) -> Result<Response, ApiError> {
    let result = state
        .service
        .fulfill_order(&principal, id, input)
        .await
        .map_err(ApiError)?;
    let replayed = result.replayed;
    let mut headers = HeaderMap::new();
    if replayed {
        headers.insert("idempotency-replayed", HeaderValue::from_static("true"));
    }
    Ok((StatusCode::OK, headers, Json(result.order)).into_response())
}

pub async fn offline_sync(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    ApiJson(input): ApiJson<OfflineSyncInput>,
) -> Result<Json<OfflineSyncResult>, ApiError> {
    Ok(Json(
        state
            .service
            .sync_offline(&principal, input)
            .await
            .map_err(ApiError)?,
    ))
}

pub async fn create_transfer(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    headers: HeaderMap,
    ApiJson(input): ApiJson<TransferInput>,
) -> Result<Response, ApiError> {
    let key = idempotency_key(&headers)?;
    let result = state
        .service
        .create_transfer(&principal, &key, input)
        .await
        .map_err(ApiError)?;
    let status = if result.replayed {
        StatusCode::OK
    } else {
        StatusCode::CREATED
    };
    let mut out_headers = HeaderMap::new();
    if result.replayed {
        out_headers.insert("idempotency-replayed", HeaderValue::from_static("true"));
    }
    Ok((status, out_headers, Json(result.transfer)).into_response())
}

pub async fn list_transfers(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    ApiQuery(query): ApiQuery<CursorQuery>,
) -> Result<Json<Page<TransferView>>, ApiError> {
    let page = state
        .service
        .list_transfers(&principal, query.cursor.as_deref(), query.limit)
        .await
        .map_err(ApiError)?;
    Ok(Json(page))
}

pub async fn get_transfer(
    State(state): State<AppState>,
    AuthUser(principal): AuthUser,
    Path(id): Path<Uuid>,
) -> Result<Json<TransferView>, ApiError> {
    Ok(Json(
        state
            .service
            .get_transfer(&principal, id)
            .await
            .map_err(ApiError)?,
    ))
}
