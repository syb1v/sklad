use std::collections::HashSet;

use serde_json::json;
use sklad_domain::{Permission, line_total, validate_money, validate_positive_qty};
use sklad_postgres::models::{OrderView, Page};
use sklad_postgres::orders as repo;
use sklad_postgres::stock as stock_repo;
use sklad_postgres::{constraint_name, is_unique_violation};
use uuid::Uuid;

use crate::error::ServiceError;
use crate::inputs::{
    CreateApiTokenInput, CreateApiTokenResult, CreateOrderInput, FulfillOrderInput, OrderResult,
    Principal, QtyLineInput,
};
use crate::{
    OrderCursor, Service, decode_cursor, encode_cursor, new_id, normalize_limit, now,
    random_secret, sha256,
};

const ALLOWED_SCOPES: &[&str] = &[
    "catalog:read",
    "stock:read",
    "orders:read",
    "orders:write",
    "sales:write",
    "transfers:write",
    "offline:sync",
];

impl Service {
    pub async fn create_api_token(
        &self,
        principal: &Principal,
        input: CreateApiTokenInput,
    ) -> Result<CreateApiTokenResult, ServiceError> {
        self.require(principal, Permission::ApiTokensManage)?;
        let name = input.name.trim();
        if name.is_empty() || name.chars().count() > 128 {
            return Err(ServiceError::field("name", "название от 1 до 128 символов"));
        }
        if input.scopes.is_empty() {
            return Err(ServiceError::field("scopes", "нужен хотя бы один scope"));
        }
        let mut scopes = Vec::new();
        for scope in input.scopes {
            if !ALLOWED_SCOPES.contains(&scope.as_str()) {
                return Err(ServiceError::field(
                    "scopes",
                    format!("неизвестный scope: {scope}"),
                ));
            }
            if !scopes.contains(&scope) {
                scopes.push(scope);
            }
        }
        let prefix = new_id().simple().to_string()[..12].to_owned();
        let token = format!("sklad_{prefix}_{}", random_secret());
        let hash = sha256(token.as_bytes());
        let mut conn = self.db.pool.acquire().await?;
        let view = repo::insert_api_token(
            &mut conn,
            new_id(),
            name,
            &prefix,
            &hash,
            &scopes,
            principal.user_id,
        )
        .await?;
        Ok(CreateApiTokenResult {
            token,
            api_token: view,
        })
    }

    pub async fn list_api_tokens(
        &self,
        principal: &Principal,
    ) -> Result<Vec<sklad_postgres::models::ApiTokenView>, ServiceError> {
        self.require(principal, Permission::ApiTokensManage)?;
        let mut conn = self.db.pool.acquire().await?;
        Ok(repo::list_api_tokens(&mut conn).await?)
    }

    pub async fn revoke_api_token(
        &self,
        principal: &Principal,
        token_id: Uuid,
    ) -> Result<sklad_postgres::models::ApiTokenView, ServiceError> {
        self.require(principal, Permission::ApiTokensManage)?;
        let mut conn = self.db.pool.acquire().await?;
        repo::revoke_api_token(&mut conn, token_id)
            .await?
            .ok_or_else(|| ServiceError::not_found("Активный API-токен не найден"))
    }

    pub async fn create_order(
        &self,
        principal: &Principal,
        idempotency_key: &str,
        input: CreateOrderInput,
    ) -> Result<OrderResult, ServiceError> {
        self.require(principal, Permission::OrdersWrite)?;
        let key = validate_idempotency_key(idempotency_key)?;
        let external_ref = match input.external_ref {
            Some(value) => {
                let value = value.trim();
                if value.is_empty() || value.chars().count() > 128 {
                    return Err(ServiceError::field("external_ref", "от 1 до 128 символов"));
                }
                Some(value.to_owned())
            }
            None => None,
        };
        let comment = validate_optional_text("comment", input.comment)?;
        let payment_method = parse_payment_method(input.payment_method.as_deref())?;
        let payment_note = validate_optional_text("payment_note", input.payment_note)?;
        let lines = prepare_order_lines(&input.lines)?;
        let hash = request_hash(
            input.warehouse_id,
            external_ref.as_deref(),
            comment.as_deref(),
            payment_method,
            payment_note.as_deref(),
            &lines,
        )?;

        let actor_scope = actor_scope(principal);
        let mut tx = self.db.pool.begin().await?;
        let new_order = repo::NewOrder {
            id: new_id(),
            external_ref: external_ref.clone(),
            warehouse_id: input.warehouse_id,
            comment: comment.clone(),
            payment_method,
            payment_note: payment_note.clone(),
            actor_scope: actor_scope.clone(),
            idempotency_key: key.clone(),
            request_hash: hash.clone(),
            created_by_user_id: Some(principal.user_id),
            api_token_id: principal.api_token_id,
        };
        let inserted = repo::insert_order(&mut tx, &new_order)
            .await
            .map_err(map_order_insert_error)?;
        let Some(order_id) = inserted else {
            let (existing_id, existing_hash) =
                repo::find_order_by_idempotency(&mut tx, &actor_scope, &key)
                    .await?
                    .ok_or_else(|| ServiceError::internal("Заказ идемпотентности не найден"))?;
            if existing_hash != hash {
                return Err(ServiceError::conflict(
                    "idempotency_key_reused",
                    "Ключ идемпотентности уже использован с другим телом запроса",
                ));
            }
            tx.commit().await?;
            let order = load_order(&self.db.pool, existing_id).await?;
            return Ok(OrderResult {
                order,
                replayed: true,
            });
        };

        let available = stock_repo::available_location(&mut tx, input.warehouse_id)
            .await?
            .ok_or_else(|| ServiceError::not_found("Склад не найден"))?;
        let source = source_for(principal);
        let order_location_id = new_id();
        stock_repo::insert_order_location(&mut tx, order_location_id, input.warehouse_id, order_id)
            .await?;

        let reserve_doc_id = new_id();
        let reserve_hash = sha256(format!("order-reserve:{order_id}").as_bytes());
        let doc = stock_repo::NewDocument {
            id: reserve_doc_id,
            kind: "order_reserve",
            warehouse_id: input.warehouse_id,
            register_id: None,
            source,
            offline: false,
            actor_scope: format!("order:{order_id}"),
            idempotency_key: "reserve".into(),
            request_hash: reserve_hash,
            created_by_user_id: Some(principal.user_id),
            telegram_user_id: None,
            api_token_id: principal.api_token_id,
            order_id: Some(order_id),
            transfer_id: None,
            payment_method: None,
            payment_note: None,
            client_device_id: None,
            occurred_at: now(),
        };
        let inserted_doc = stock_repo::insert_document_head(&mut tx, &doc).await?;
        if inserted_doc.is_none() {
            return Err(ServiceError::conflict(
                "order_reserve_exists",
                "Резерв заказа уже создан",
            ));
        }

        for (index, line) in lines.iter().enumerate() {
            let price = stock_repo::product_retail_price(&mut tx, line.product_id)
                .await?
                .ok_or_else(|| {
                    ServiceError::field("lines", format!("товар {} не найден", line.product_id))
                })?;
            let price = validate_money(price)
                .map_err(|_| ServiceError::validation("Некорректная розничная цена товара"))?;
            let total = line_total(price, line.qty)
                .map_err(|_| ServiceError::validation("Сумма строки заказа слишком велика"))?;
            let line_no = i32::try_from(index + 1)
                .map_err(|_| ServiceError::validation("Слишком много строк"))?;
            let order_line_id = new_id();
            repo::insert_order_line(
                &mut tx,
                order_line_id,
                order_id,
                line_no,
                line.product_id,
                line.qty,
                price,
                total,
            )
            .await?;

            let doc_line_id = new_id();
            stock_repo::insert_document_line(
                &mut tx,
                doc_line_id,
                reserve_doc_id,
                line_no,
                line.product_id,
                line.qty,
                None,
                None,
            )
            .await?;
            stock_repo::insert_movement(
                &mut tx,
                doc_line_id,
                reserve_doc_id,
                line.product_id,
                input.warehouse_id,
                Some(available),
                Some(order_location_id),
                line.qty,
            )
            .await?;
        }
        tx.commit().await?;
        let order = load_order(&self.db.pool, order_id).await?;
        Ok(OrderResult {
            order,
            replayed: false,
        })
    }

    pub async fn get_order(
        &self,
        principal: &Principal,
        order_id: Uuid,
    ) -> Result<OrderView, ServiceError> {
        self.require(principal, Permission::OrdersRead)?;
        let mut conn = self.db.pool.acquire().await?;
        repo::load_order(&mut conn, order_id)
            .await?
            .ok_or_else(|| ServiceError::not_found("Заказ не найден"))
    }

    pub async fn list_orders(
        &self,
        principal: &Principal,
        status: Option<&str>,
        cursor: Option<&str>,
        limit: Option<i64>,
    ) -> Result<Page<OrderView>, ServiceError> {
        self.require(principal, Permission::OrdersRead)?;
        let limit = normalize_limit(limit)?;
        if let Some(status) = status
            && !matches!(status, "reserved" | "fulfilled" | "cancelled")
        {
            return Err(ServiceError::field(
                "status",
                "допустимо reserved, fulfilled или cancelled",
            ));
        }
        let cursor = match cursor {
            Some(value) => Some(decode_cursor::<OrderCursor>(value)?.id),
            None => None,
        };
        let mut conn = self.db.pool.acquire().await?;
        let mut items = repo::list_orders(&mut conn, status, cursor, limit + 1).await?;
        let has_more = items.len() as i64 > limit;
        if has_more {
            items.pop();
        }
        let next_cursor = if has_more {
            items
                .last()
                .map(|order| encode_cursor(&OrderCursor { id: order.id }))
                .transpose()?
        } else {
            None
        };
        Ok(Page { items, next_cursor })
    }

    pub async fn cancel_order(
        &self,
        principal: &Principal,
        order_id: Uuid,
    ) -> Result<OrderResult, ServiceError> {
        self.require(principal, Permission::OrdersWrite)?;
        let mut tx = self.db.pool.begin().await?;
        let Some((status, warehouse_id)) = repo::lock_order(&mut tx, order_id).await? else {
            return Err(ServiceError::not_found("Заказ не найден"));
        };
        if status == "cancelled" {
            tx.commit().await?;
            return Ok(OrderResult {
                order: load_order(&self.db.pool, order_id).await?,
                replayed: true,
            });
        }
        if status == "fulfilled" {
            return Err(ServiceError::conflict(
                "order_already_fulfilled",
                "Заказ уже выдан",
            ));
        }
        let order = repo::load_order(&mut tx, order_id)
            .await?
            .ok_or_else(|| ServiceError::not_found("Заказ не найден"))?;
        let order_location = stock_repo::order_location(&mut tx, order_id)
            .await?
            .ok_or_else(|| ServiceError::internal("У заказа нет локации резерва"))?;
        let available = stock_repo::available_location(&mut tx, warehouse_id)
            .await?
            .ok_or_else(|| ServiceError::internal("У склада нет available-локации"))?;
        let doc_id = new_id();
        let doc = stock_repo::NewDocument {
            id: doc_id,
            kind: "order_release",
            warehouse_id,
            register_id: None,
            source: source_for(principal),
            offline: false,
            actor_scope: format!("order:{order_id}"),
            idempotency_key: "release".into(),
            request_hash: sha256(format!("order-release:{order_id}").as_bytes()),
            created_by_user_id: Some(principal.user_id),
            telegram_user_id: None,
            api_token_id: principal.api_token_id,
            order_id: Some(order_id),
            transfer_id: None,
            payment_method: None,
            payment_note: None,
            client_device_id: None,
            occurred_at: now(),
        };
        if stock_repo::insert_document_head(&mut tx, &doc)
            .await?
            .is_none()
        {
            return Err(ServiceError::conflict(
                "order_release_exists",
                "Резерв заказа уже освобождён",
            ));
        }
        for (index, line) in order.lines.iter().enumerate() {
            let line_no = i32::try_from(index + 1)
                .map_err(|_| ServiceError::validation("Слишком много строк"))?;
            let doc_line_id = new_id();
            stock_repo::insert_document_line(
                &mut tx,
                doc_line_id,
                doc_id,
                line_no,
                line.product_id,
                line.qty,
                None,
                None,
            )
            .await?;
            stock_repo::insert_movement(
                &mut tx,
                doc_line_id,
                doc_id,
                line.product_id,
                warehouse_id,
                Some(order_location),
                Some(available),
                line.qty,
            )
            .await?;
        }
        repo::update_order_status(&mut tx, order_id, "cancelled", None, None).await?;
        tx.commit().await?;
        Ok(OrderResult {
            order: load_order(&self.db.pool, order_id).await?,
            replayed: false,
        })
    }

    pub async fn fulfill_order(
        &self,
        principal: &Principal,
        order_id: Uuid,
        input: FulfillOrderInput,
    ) -> Result<OrderResult, ServiceError> {
        self.require(principal, Permission::OrderFulfill)?;
        let payment_method = parse_payment_method(Some(input.payment_method.as_str()))?
            .ok_or_else(|| ServiceError::field("payment_method", "укажите способ оплаты"))?;
        let payment_note = validate_optional_text("payment_note", input.payment_note)?;
        let mut tx = self.db.pool.begin().await?;
        let Some((status, warehouse_id)) = repo::lock_order(&mut tx, order_id).await? else {
            return Err(ServiceError::not_found("Заказ не найден"));
        };
        if status == "fulfilled" {
            tx.commit().await?;
            return Ok(OrderResult {
                order: load_order(&self.db.pool, order_id).await?,
                replayed: true,
            });
        }
        if status == "cancelled" {
            return Err(ServiceError::conflict("order_cancelled", "Заказ отменён"));
        }
        let order = repo::load_order(&mut tx, order_id)
            .await?
            .ok_or_else(|| ServiceError::not_found("Заказ не найден"))?;
        let order_location = stock_repo::order_location(&mut tx, order_id)
            .await?
            .ok_or_else(|| ServiceError::internal("У заказа нет локации резерва"))?;
        let doc_id = new_id();
        let doc = stock_repo::NewDocument {
            id: doc_id,
            kind: "sale",
            warehouse_id,
            register_id: None,
            source: source_for(principal),
            offline: principal.offline_device_id.is_some(),
            actor_scope: format!("order:{order_id}"),
            idempotency_key: "fulfill".into(),
            request_hash: sha256(format!("order-fulfill:{order_id}").as_bytes()),
            created_by_user_id: Some(principal.user_id),
            telegram_user_id: None,
            api_token_id: principal.api_token_id,
            order_id: Some(order_id),
            transfer_id: None,
            payment_method: Some(payment_method),
            payment_note: payment_note.clone(),
            client_device_id: principal.offline_device_id,
            occurred_at: now(),
        };
        if stock_repo::insert_document_head(&mut tx, &doc)
            .await?
            .is_none()
        {
            return Err(ServiceError::conflict(
                "order_already_fulfilled",
                "Заказ уже выдан",
            ));
        }
        for (index, line) in order.lines.iter().enumerate() {
            let line_no = i32::try_from(index + 1)
                .map_err(|_| ServiceError::validation("Слишком много строк"))?;
            let doc_line_id = new_id();
            stock_repo::insert_document_line(
                &mut tx,
                doc_line_id,
                doc_id,
                line_no,
                line.product_id,
                line.qty,
                Some(line.unit_price),
                Some(line.line_total),
            )
            .await?;
            stock_repo::insert_movement(
                &mut tx,
                doc_line_id,
                doc_id,
                line.product_id,
                warehouse_id,
                Some(order_location),
                None,
                line.qty,
            )
            .await?;
        }
        repo::update_order_status(
            &mut tx,
            order_id,
            "fulfilled",
            Some(payment_method),
            payment_note.as_deref(),
        )
        .await?;
        tx.commit().await?;
        Ok(OrderResult {
            order: load_order(&self.db.pool, order_id).await?,
            replayed: false,
        })
    }
}

async fn load_order(pool: &sqlx::PgPool, order_id: Uuid) -> Result<OrderView, ServiceError> {
    let mut conn = pool.acquire().await?;
    repo::load_order(&mut conn, order_id)
        .await?
        .ok_or_else(|| ServiceError::not_found("Заказ не найден"))
}

#[derive(Debug, Clone)]
struct OrderLine {
    product_id: Uuid,
    qty: i64,
}

fn prepare_order_lines(lines: &[QtyLineInput]) -> Result<Vec<OrderLine>, ServiceError> {
    if lines.is_empty() {
        return Err(ServiceError::field("lines", "нужна хотя бы одна строка"));
    }
    let mut prepared = Vec::with_capacity(lines.len());
    let mut seen = HashSet::new();
    for (index, line) in lines.iter().enumerate() {
        let qty = validate_positive_qty(line.qty)
            .map_err(|_| ServiceError::field(format!("lines[{index}].qty"), "должно быть > 0"))?;
        if !seen.insert(line.product_id) {
            return Err(ServiceError::field(
                "lines",
                "товар не должен повторяться в одном заказе",
            ));
        }
        prepared.push(OrderLine {
            product_id: line.product_id,
            qty,
        });
    }
    prepared.sort_by_key(|line| line.product_id);
    Ok(prepared)
}

fn request_hash(
    warehouse_id: Uuid,
    external_ref: Option<&str>,
    comment: Option<&str>,
    payment_method: Option<&str>,
    payment_note: Option<&str>,
    lines: &[OrderLine],
) -> Result<Vec<u8>, ServiceError> {
    let line_values: Vec<_> = lines
        .iter()
        .map(|line| json!({"product_id": line.product_id, "qty": line.qty}))
        .collect();
    let payload = json!({
        "kind": "order",
        "warehouse_id": warehouse_id,
        "external_ref": external_ref,
        "comment": comment,
        "payment_method": payment_method,
        "payment_note": payment_note,
        "lines": line_values,
    });
    let bytes = serde_json::to_vec(&payload)
        .map_err(|_| ServiceError::internal("Не удалось вычислить хеш запроса"))?;
    Ok(sha256(&bytes))
}

fn actor_scope(principal: &Principal) -> String {
    match principal.api_token_id {
        Some(token_id) => format!("token:{token_id}"),
        None => format!("user:{}", principal.user_id),
    }
}

fn source_for(principal: &Principal) -> &'static str {
    if principal.offline_device_id.is_some() {
        "offline"
    } else if principal.is_api() {
        "api"
    } else {
        "web"
    }
}

fn parse_payment_method(value: Option<&str>) -> Result<Option<&'static str>, ServiceError> {
    match value {
        None => Ok(None),
        Some("cash") => Ok(Some("cash")),
        Some("crypto") => Ok(Some("crypto")),
        Some("other") => Ok(Some("other")),
        Some(_) => Err(ServiceError::field(
            "payment_method",
            "допустимо cash, crypto или other",
        )),
    }
}

fn validate_idempotency_key(value: &str) -> Result<String, ServiceError> {
    let value = value.trim();
    if value.is_empty() || value.chars().count() > 128 {
        return Err(ServiceError::field(
            "Idempotency-Key",
            "нужен непустой ключ длиной до 128 символов",
        ));
    }
    Ok(value.to_owned())
}

fn validate_optional_text(
    field: &str,
    value: Option<String>,
) -> Result<Option<String>, ServiceError> {
    match value {
        None => Ok(None),
        Some(value) => {
            let value = value.trim();
            if value.chars().count() > 2000 {
                return Err(ServiceError::field(field, "не более 2000 символов"));
            }
            Ok((!value.is_empty()).then(|| value.to_owned()))
        }
    }
}

fn map_order_insert_error(error: sqlx::Error) -> ServiceError {
    match constraint_name(&error) {
        Some("orders_external_ref_uq") => ServiceError::conflict(
            "external_ref_exists",
            "Заказ с таким external_ref уже создан этим API-токеном",
        ),
        _ if is_unique_violation(&error) => {
            ServiceError::conflict("order_exists", "Заказ уже существует")
        }
        _ => error.into(),
    }
}
