use std::collections::HashSet;

use serde_json::json;
use sklad_domain::{Permission, validate_positive_qty};
use sklad_postgres::models::{Page, TransferView};
use sklad_postgres::stock as stock_repo;
use sklad_postgres::transfers as repo;
use uuid::Uuid;

use crate::error::ServiceError;
use crate::inputs::{Principal, QtyLineInput, TransferInput, TransferResult};
use crate::{
    Service, TransferCursor, decode_cursor, encode_cursor, new_id, normalize_limit, now, sha256,
};

#[derive(Debug, Clone)]
struct TransferLine {
    product_id: Uuid,
    qty: i64,
}

impl Service {
    pub async fn create_transfer(
        &self,
        principal: &Principal,
        idempotency_key: &str,
        input: TransferInput,
    ) -> Result<TransferResult, ServiceError> {
        self.require(principal, Permission::TransfersCreate)?;
        let key = validate_idempotency_key(idempotency_key)?;
        if input.from_warehouse_id == input.to_warehouse_id {
            return Err(ServiceError::field(
                "to_warehouse_id",
                "склад-получатель должен отличаться от склада-источника",
            ));
        }
        let comment = match input.comment {
            Some(value) => {
                let value = value.trim();
                if value.chars().count() > 2000 {
                    return Err(ServiceError::field("comment", "не более 2000 символов"));
                }
                (!value.is_empty()).then(|| value.to_owned())
            }
            None => None,
        };
        let lines = prepare_lines(&input.lines)?;
        let hash = request_hash(
            input.from_warehouse_id,
            input.to_warehouse_id,
            comment.as_deref(),
            &lines,
        )?;
        let actor_scope = actor_scope(principal);
        let mut tx = self.db.pool.begin().await?;
        let transfer_id = new_id();
        let new_transfer = repo::NewTransfer {
            id: transfer_id,
            from_warehouse_id: input.from_warehouse_id,
            to_warehouse_id: input.to_warehouse_id,
            comment: comment.clone(),
            actor_scope: actor_scope.clone(),
            idempotency_key: key.clone(),
            request_hash: hash.clone(),
            created_by_user_id: Some(principal.user_id),
            api_token_id: principal.api_token_id,
        };
        let inserted = repo::insert_transfer(&mut tx, &new_transfer).await?;
        let Some(inserted_id) = inserted else {
            let (existing_id, existing_hash) =
                repo::find_transfer_by_idempotency(&mut tx, &actor_scope, &key)
                    .await?
                    .ok_or_else(|| {
                        ServiceError::internal("Перемещение идемпотентности не найдено")
                    })?;
            if existing_hash != hash {
                return Err(ServiceError::conflict(
                    "idempotency_key_reused",
                    "Ключ идемпотентности уже использован с другим телом запроса",
                ));
            }
            tx.commit().await?;
            return Ok(TransferResult {
                transfer: load_transfer(&self.db.pool, existing_id).await?,
                replayed: true,
            });
        };

        let from_available = stock_repo::available_location(&mut tx, input.from_warehouse_id)
            .await?
            .ok_or_else(|| ServiceError::not_found("Склад-источник не найден"))?;
        if stock_repo::warehouse_active(&mut tx, input.from_warehouse_id).await? != Some(true) {
            return Err(ServiceError::conflict(
                "warehouse_inactive",
                "Склад-источник отключён",
            ));
        }
        let to_available = stock_repo::available_location(&mut tx, input.to_warehouse_id)
            .await?
            .ok_or_else(|| ServiceError::not_found("Склад-получатель не найден"))?;
        if stock_repo::warehouse_active(&mut tx, input.to_warehouse_id).await? != Some(true) {
            return Err(ServiceError::conflict(
                "warehouse_inactive",
                "Склад-получатель отключён",
            ));
        }

        let source = if principal.offline_device_id.is_some() {
            "offline"
        } else if principal.is_api() {
            "api"
        } else {
            "web"
        };
        let occurred_at = now();
        let out_doc_id = new_id();
        let out_doc = stock_repo::NewDocument {
            id: out_doc_id,
            kind: "transfer_out",
            warehouse_id: input.from_warehouse_id,
            register_id: None,
            source,
            offline: false,
            actor_scope: format!("transfer:{inserted_id}"),
            idempotency_key: "out".into(),
            request_hash: sha256(format!("transfer-out:{inserted_id}").as_bytes()),
            created_by_user_id: Some(principal.user_id),
            telegram_user_id: None,
            api_token_id: principal.api_token_id,
            order_id: None,
            transfer_id: Some(inserted_id),
            payment_method: None,
            payment_note: None,
            client_device_id: None,
            occurred_at,
        };
        if stock_repo::insert_document_head(&mut tx, &out_doc)
            .await?
            .is_none()
        {
            return Err(ServiceError::conflict(
                "transfer_exists",
                "Исходящий документ перемещения уже создан",
            ));
        }
        let in_doc_id = new_id();
        let in_doc = stock_repo::NewDocument {
            id: in_doc_id,
            kind: "transfer_in",
            warehouse_id: input.to_warehouse_id,
            register_id: None,
            source,
            offline: false,
            actor_scope: format!("transfer:{inserted_id}"),
            idempotency_key: "in".into(),
            request_hash: sha256(format!("transfer-in:{inserted_id}").as_bytes()),
            created_by_user_id: Some(principal.user_id),
            telegram_user_id: None,
            api_token_id: principal.api_token_id,
            order_id: None,
            transfer_id: Some(inserted_id),
            payment_method: None,
            payment_note: None,
            client_device_id: None,
            occurred_at,
        };
        if stock_repo::insert_document_head(&mut tx, &in_doc)
            .await?
            .is_none()
        {
            return Err(ServiceError::conflict(
                "transfer_exists",
                "Входящий документ перемещения уже создан",
            ));
        }

        for (index, line) in lines.iter().enumerate() {
            if stock_repo::product_retail_price(&mut tx, line.product_id)
                .await?
                .is_none()
            {
                return Err(ServiceError::field(
                    "lines",
                    format!("товар {} не найден", line.product_id),
                ));
            }
            let line_no = i32::try_from(index + 1)
                .map_err(|_| ServiceError::validation("Слишком много строк"))?;
            let out_line_id = new_id();
            stock_repo::insert_document_line(
                &mut tx,
                out_line_id,
                out_doc_id,
                line_no,
                line.product_id,
                line.qty,
                None,
                None,
            )
            .await?;
            stock_repo::insert_movement(
                &mut tx,
                out_line_id,
                out_doc_id,
                line.product_id,
                input.from_warehouse_id,
                Some(from_available),
                None,
                line.qty,
            )
            .await?;

            let in_line_id = new_id();
            stock_repo::insert_document_line(
                &mut tx,
                in_line_id,
                in_doc_id,
                line_no,
                line.product_id,
                line.qty,
                None,
                None,
            )
            .await?;
            stock_repo::insert_movement(
                &mut tx,
                in_line_id,
                in_doc_id,
                line.product_id,
                input.to_warehouse_id,
                None,
                Some(to_available),
                line.qty,
            )
            .await?;
        }
        tx.commit().await?;
        Ok(TransferResult {
            transfer: load_transfer(&self.db.pool, inserted_id).await?,
            replayed: false,
        })
    }

    pub async fn get_transfer(
        &self,
        principal: &Principal,
        transfer_id: Uuid,
    ) -> Result<TransferView, ServiceError> {
        self.require(principal, Permission::StockRead)?;
        let mut conn = self.db.pool.acquire().await?;
        repo::load_transfer(&mut conn, transfer_id)
            .await?
            .ok_or_else(|| ServiceError::not_found("Перемещение не найдено"))
    }

    pub async fn list_transfers(
        &self,
        principal: &Principal,
        cursor: Option<&str>,
        limit: Option<i64>,
    ) -> Result<Page<TransferView>, ServiceError> {
        self.require(principal, Permission::StockRead)?;
        let limit = normalize_limit(limit)?;
        let cursor = match cursor {
            Some(value) => Some(decode_cursor::<TransferCursor>(value)?.id),
            None => None,
        };
        let mut conn = self.db.pool.acquire().await?;
        let mut items = repo::list_transfers(&mut conn, cursor, limit + 1).await?;
        let has_more = items.len() as i64 > limit;
        if has_more {
            items.pop();
        }
        let next_cursor = if has_more {
            items
                .last()
                .map(|transfer| encode_cursor(&TransferCursor { id: transfer.id }))
                .transpose()?
        } else {
            None
        };
        Ok(Page { items, next_cursor })
    }
}

async fn load_transfer(pool: &sqlx::PgPool, id: Uuid) -> Result<TransferView, ServiceError> {
    let mut conn = pool.acquire().await?;
    repo::load_transfer(&mut conn, id)
        .await?
        .ok_or_else(|| ServiceError::not_found("Перемещение не найдено"))
}

fn prepare_lines(lines: &[QtyLineInput]) -> Result<Vec<TransferLine>, ServiceError> {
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
                "товар не должен повторяться в одном перемещении",
            ));
        }
        prepared.push(TransferLine {
            product_id: line.product_id,
            qty,
        });
    }
    prepared.sort_by_key(|line| line.product_id);
    Ok(prepared)
}

fn request_hash(
    from_warehouse_id: Uuid,
    to_warehouse_id: Uuid,
    comment: Option<&str>,
    lines: &[TransferLine],
) -> Result<Vec<u8>, ServiceError> {
    let line_values: Vec<_> = lines
        .iter()
        .map(|line| json!({"product_id": line.product_id, "qty": line.qty}))
        .collect();
    let payload = json!({
        "kind": "transfer",
        "from_warehouse_id": from_warehouse_id,
        "to_warehouse_id": to_warehouse_id,
        "comment": comment,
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
