use axum::Json;
use axum::extract::{Path, State};
use axum::http::header::{self, HeaderMap};
use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sklad_application::PostDocumentResult;
use sklad_application::error::ServiceError;
use sklad_application::inputs::{
    BarcodeInput, BrandInput, CategoryInput, CreateUserInput, LoginInput, ProductCreateInput,
    ProductUpdateInput, ReceiptInput, RegisterCreateInput, SaleInput, UpdateUserInput,
    WarehouseCreateInput, WarehouseUpdateInput, WriteoffInput,
};
use sklad_application::models::{
    BrandView, CategoryView, DocumentView, MovementView, Page, ProductView, RegisterView,
    StockBalanceView, UserView, WarehouseView,
};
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
) -> Result<Json<ProductView>, ApiError> {
    Ok(Json(
        state
            .service
            .get_product(&principal, id)
            .await
            .map_err(ApiError)?,
    ))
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
) -> Result<Json<ProductView>, ApiError> {
    Ok(Json(
        state
            .service
            .find_product_by_barcode(&principal, &barcode)
            .await
            .map_err(ApiError)?,
    ))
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
