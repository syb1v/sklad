use std::collections::HashSet;

use rust_decimal::Decimal;
use serde::Serialize;
use sklad_domain::{Permission, line_total, validate_money, validate_positive_qty};
use sklad_postgres::models::{
    DocumentView, MovementView, Page, RegisterView, StockBalanceView, WarehouseView,
};
use sklad_postgres::stock as repo;
use sklad_postgres::{constraint_name, is_unique_violation};
use uuid::Uuid;

use crate::error::ServiceError;
use crate::inputs::{
    Principal, QtyLineInput, ReceiptInput, RegisterCreateInput, SaleInput, WarehouseCreateInput,
    WarehouseUpdateInput, WriteoffInput,
};
use crate::{
    DocumentCursor, MovementCursor, Service, StockCursor, decode_cursor, encode_cursor, new_id,
    normalize_limit, now, sha256,
};

#[derive(Debug, Clone, Serialize)]
struct RequestHashLine {
    product_id: Uuid,
    qty: i64,
    unit_price: Option<Decimal>,
}

#[derive(Debug, Serialize)]
struct RequestHashEnvelope<'a> {
    kind: &'a str,
    warehouse_id: Uuid,
    register_id: Option<Uuid>,
    lines: &'a [RequestHashLine],
}

#[derive(Debug, Clone)]
struct PreparedLine {
    product_id: Uuid,
    qty: i64,
    unit_price: Option<Decimal>,
    line_total: Option<Decimal>,
}

impl Service {
    pub async fn list_warehouses(
        &self,
        principal: &Principal,
    ) -> Result<Vec<WarehouseView>, ServiceError> {
        self.require(principal, Permission::WarehousesRead)?;
        let mut conn = self.db.pool.acquire().await?;
        Ok(repo::list_warehouses(&mut conn).await?)
    }

    pub async fn create_warehouse(
        &self,
        principal: &Principal,
        input: WarehouseCreateInput,
    ) -> Result<WarehouseView, ServiceError> {
        self.require(principal, Permission::WarehousesManage)?;
        let code = validate_text("code", &input.code, 32)?;
        let name = validate_text("name", &input.name, 128)?;
        let mut conn = self.db.pool.acquire().await?;
        match repo::insert_warehouse(&mut conn, new_id(), &code, &name).await {
            Ok(warehouse) => Ok(warehouse),
            Err(error) if is_unique_violation(&error) => Err(ServiceError::conflict(
                "warehouse_exists",
                "Склад с таким кодом уже существует",
            )),
            Err(error) => Err(error.into()),
        }
    }

    pub async fn update_warehouse(
        &self,
        principal: &Principal,
        warehouse_id: Uuid,
        input: WarehouseUpdateInput,
    ) -> Result<WarehouseView, ServiceError> {
        self.require(principal, Permission::WarehousesManage)?;
        let name = validate_text("name", &input.name, 128)?;
        let mut conn = self.db.pool.acquire().await?;
        repo::update_warehouse(&mut conn, warehouse_id, &name, input.is_active)
            .await?
            .ok_or_else(|| ServiceError::not_found("Склад не найден"))
    }

    pub async fn list_registers(
        &self,
        principal: &Principal,
    ) -> Result<Vec<RegisterView>, ServiceError> {
        self.require(principal, Permission::RegistersRead)?;
        let mut conn = self.db.pool.acquire().await?;
        Ok(repo::list_registers(&mut conn).await?)
    }

    pub async fn create_register(
        &self,
        principal: &Principal,
        input: RegisterCreateInput,
    ) -> Result<RegisterView, ServiceError> {
        self.require(principal, Permission::RegistersManage)?;
        let name = validate_text("name", &input.name, 128)?;
        let mut conn = self.db.pool.acquire().await?;
        match repo::insert_register(&mut conn, new_id(), input.warehouse_id, &name).await {
            Ok(register) => Ok(register),
            Err(error)
                if matches!(
                    constraint_name(&error),
                    Some("cash_registers_warehouse_id_fkey")
                ) =>
            {
                Err(ServiceError::field("warehouse_id", "склад не найден"))
            }
            Err(error) => Err(error.into()),
        }
    }

    pub async fn list_stock_balances(
        &self,
        principal: &Principal,
        warehouse_id: Option<Uuid>,
        cursor: Option<&str>,
        limit: Option<i64>,
    ) -> Result<Page<StockBalanceView>, ServiceError> {
        self.require(principal, Permission::StockRead)?;
        let limit = normalize_limit(limit)?;
        let cursor = match cursor {
            Some(value) => {
                let decoded: StockCursor = decode_cursor(value)?;
                Some((decoded.product_id, decoded.warehouse_id))
            }
            None => None,
        };
        let mut conn = self.db.pool.acquire().await?;
        let mut items = repo::stock_balances(&mut conn, warehouse_id, cursor, limit + 1).await?;
        let has_more = items.len() as i64 > limit;
        if has_more {
            items.pop();
        }
        let next_cursor = if has_more {
            items
                .last()
                .map(|item| {
                    encode_cursor(&StockCursor {
                        product_id: item.product_id,
                        warehouse_id: item.warehouse_id,
                    })
                })
                .transpose()?
        } else {
            None
        };
        if principal.is_api() || !principal.role.can(Permission::PurchasePriceRead) {
            for item in &mut items {
                item.purchase_price = None;
            }
        }
        Ok(Page { items, next_cursor })
    }

    pub async fn list_movements(
        &self,
        principal: &Principal,
        cursor: Option<&str>,
        limit: Option<i64>,
    ) -> Result<Page<MovementView>, ServiceError> {
        self.require(principal, Permission::LedgerRead)?;
        let limit = normalize_limit(limit)?;
        let cursor = match cursor {
            Some(value) => {
                let decoded: MovementCursor = decode_cursor(value)?;
                Some(decoded.id)
            }
            None => None,
        };
        let mut conn = self.db.pool.acquire().await?;
        let mut items = repo::list_movements(&mut conn, cursor, limit + 1).await?;
        let has_more = items.len() as i64 > limit;
        if has_more {
            items.pop();
        }
        let next_cursor = if has_more {
            items
                .last()
                .map(|item| encode_cursor(&MovementCursor { id: item.id }))
                .transpose()?
        } else {
            None
        };
        Ok(Page { items, next_cursor })
    }

    pub async fn post_receipt(
        &self,
        principal: &Principal,
        idempotency_key: &str,
        input: ReceiptInput,
    ) -> Result<crate::PostDocumentResult, ServiceError> {
        self.require(principal, Permission::ReceiptCreate)?;
        let key = validate_idempotency_key(idempotency_key)?;
        if input.lines.is_empty() {
            return Err(ServiceError::field("lines", "нужна хотя бы одна строка"));
        }
        let mut prepared = Vec::with_capacity(input.lines.len());
        for (index, line) in input.lines.iter().enumerate() {
            let qty = validate_positive_qty(line.qty).map_err(|_| {
                ServiceError::field(format!("lines[{index}].qty"), "должно быть > 0")
            })?;
            let price = validate_price_value(line.unit_price).map_err(|_| {
                ServiceError::field(format!("lines[{index}].unit_price"), "некорректная цена")
            })?;
            let total = line_total(price, qty).map_err(|_| {
                ServiceError::field(format!("lines[{index}]"), "сумма строки слишком велика")
            })?;
            prepared.push(PreparedLine {
                product_id: line.product_id,
                qty,
                unit_price: Some(price),
                line_total: Some(total),
            });
        }
        prepared.sort_by_key(|line| line.product_id);
        ensure_unique_products(&prepared)?;

        let hash = request_hash("receipt", input.warehouse_id, None, &prepared)?;
        self.post_document(
            principal,
            &key,
            "receipt",
            input.warehouse_id,
            None,
            "backoffice",
            hash,
            prepared,
        )
        .await
    }

    pub async fn post_writeoff(
        &self,
        principal: &Principal,
        idempotency_key: &str,
        input: WriteoffInput,
    ) -> Result<crate::PostDocumentResult, ServiceError> {
        self.require(principal, Permission::WriteoffCreate)?;
        let key = validate_idempotency_key(idempotency_key)?;
        let prepared = prepare_qty_lines(&input.lines)?;
        let hash = request_hash("writeoff", input.warehouse_id, None, &prepared)?;
        let source = if principal.offline_device_id.is_some() {
            "offline"
        } else {
            "backoffice"
        };
        self.post_document(
            principal,
            &key,
            "writeoff",
            input.warehouse_id,
            None,
            source,
            hash,
            prepared,
        )
        .await
    }

    pub async fn post_sale(
        &self,
        principal: &Principal,
        idempotency_key: &str,
        input: SaleInput,
    ) -> Result<crate::PostDocumentResult, ServiceError> {
        self.require(principal, Permission::SaleCreate)?;
        let key = validate_idempotency_key(idempotency_key)?;
        let mut prepared = prepare_qty_lines(&input.lines)?;

        let payment_method = parse_payment_method(input.payment_method.as_deref())?;
        let payment_note = match input.payment_note {
            Some(value) => {
                let value = value.trim();
                if value.chars().count() > 2000 {
                    return Err(ServiceError::field(
                        "payment_note",
                        "не более 2000 символов",
                    ));
                }
                (!value.is_empty()).then(|| value.to_owned())
            }
            None => None,
        };
        let mut tx = self.db.pool.begin().await?;
        let (warehouse_id, register_id, source) = if let Some(register_id) = input.register_id {
            let register = repo::get_register(&mut tx, register_id)
                .await?
                .ok_or_else(|| ServiceError::not_found("Касса не найдена"))?;
            if !register.is_active {
                return Err(ServiceError::conflict(
                    "register_inactive",
                    "Касса отключена",
                ));
            }
            (register.warehouse_id, Some(register.id), "pos")
        } else if let Some(warehouse_id) = input.warehouse_id {
            if repo::available_location(&mut tx, warehouse_id)
                .await?
                .is_none()
            {
                return Err(ServiceError::not_found("Склад не найден"));
            }
            let source = if principal.offline_device_id.is_some() {
                "offline"
            } else if principal.is_api() {
                "api"
            } else {
                "web"
            };
            (warehouse_id, None, source)
        } else {
            return Err(ServiceError::field(
                "warehouse_id",
                "укажите склад (или кассу для старого запроса)",
            ));
        };
        for line in &mut prepared {
            let price = repo::product_retail_price(&mut tx, line.product_id)
                .await?
                .ok_or_else(|| {
                    ServiceError::field("lines", format!("товар {} не найден", line.product_id))
                })?;
            let price = validate_price_value(price)?;
            let total = line_total(price, line.qty)
                .map_err(|_| ServiceError::validation("Сумма строки слишком велика"))?;
            line.unit_price = Some(price);
            line.line_total = Some(total);
        }
        let hash = request_hash("sale", warehouse_id, register_id, &prepared)?;
        let doc_id = self
            .insert_document_tx(
                &mut tx,
                principal,
                &key,
                "sale",
                warehouse_id,
                register_id,
                source,
                &hash,
                &prepared,
                payment_method,
                payment_note.as_deref(),
                principal.offline_device_id.is_some(),
                principal.offline_device_id,
            )
            .await?;

        match doc_id {
            InsertOutcome::Inserted(id) => {
                tx.commit().await?;
                let doc = self.load_document(id).await?;
                Ok(crate::PostDocumentResult {
                    document: doc,
                    replayed: false,
                })
            }
            InsertOutcome::Replayed(id) => {
                tx.commit().await?;
                let doc = self.load_document(id).await?;
                Ok(crate::PostDocumentResult {
                    document: doc,
                    replayed: true,
                })
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn post_document(
        &self,
        principal: &Principal,
        key: &str,
        kind: &'static str,
        warehouse_id: Uuid,
        register_id: Option<Uuid>,
        source: &'static str,
        hash: Vec<u8>,
        prepared: Vec<PreparedLine>,
    ) -> Result<crate::PostDocumentResult, ServiceError> {
        let mut tx = self.db.pool.begin().await?;
        if repo::available_location(&mut tx, warehouse_id)
            .await?
            .is_none()
        {
            return Err(ServiceError::not_found("Склад не найден"));
        }
        let outcome = self
            .insert_document_tx(
                &mut tx,
                principal,
                key,
                kind,
                warehouse_id,
                register_id,
                source,
                &hash,
                &prepared,
                None,
                None,
                principal.offline_device_id.is_some(),
                principal.offline_device_id,
            )
            .await?;
        match outcome {
            InsertOutcome::Inserted(id) => {
                tx.commit().await?;
                let document = self.load_document(id).await?;
                Ok(crate::PostDocumentResult {
                    document,
                    replayed: false,
                })
            }
            InsertOutcome::Replayed(id) => {
                tx.commit().await?;
                let document = self.load_document(id).await?;
                Ok(crate::PostDocumentResult {
                    document,
                    replayed: true,
                })
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn insert_document_tx(
        &self,
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        principal: &Principal,
        key: &str,
        kind: &'static str,
        warehouse_id: Uuid,
        register_id: Option<Uuid>,
        source: &'static str,
        hash: &[u8],
        prepared: &[PreparedLine],
        payment_method: Option<&'static str>,
        payment_note: Option<&str>,
        offline: bool,
        client_device_id: Option<Uuid>,
    ) -> Result<InsertOutcome, ServiceError> {
        let document_id = new_id();
        let actor_scope = match principal.api_token_id {
            Some(token_id) => format!("token:{token_id}"),
            None => format!("user:{}", principal.user_id),
        };
        let doc = repo::NewDocument {
            id: document_id,
            kind,
            warehouse_id,
            register_id,
            source,
            offline,
            actor_scope: actor_scope.clone(),
            idempotency_key: key.to_owned(),
            request_hash: hash.to_vec(),
            created_by_user_id: Some(principal.user_id),
            telegram_user_id: None,
            api_token_id: principal.api_token_id,
            order_id: None,
            transfer_id: None,
            payment_method,
            payment_note: payment_note.map(str::to_owned),
            client_device_id,
            occurred_at: now(),
        };
        let inserted = repo::insert_document_head(tx, &doc).await?;
        let Some(document_id) = inserted else {
            let (existing_id, existing_hash) =
                repo::find_document_by_idempotency(tx, &actor_scope, key)
                    .await?
                    .ok_or_else(|| ServiceError::internal("Документ идемпотентности не найден"))?;
            if existing_hash != hash {
                return Err(ServiceError::conflict(
                    "idempotency_key_reused",
                    "Ключ идемпотентности уже использован с другим телом запроса",
                ));
            }
            return Ok(InsertOutcome::Replayed(existing_id));
        };

        let available = repo::available_location(tx, warehouse_id)
            .await?
            .ok_or_else(|| ServiceError::internal("У склада нет available-локации"))?;

        for (index, line) in prepared.iter().enumerate() {
            let line_id = new_id();
            let line_no = i32::try_from(index + 1)
                .map_err(|_| ServiceError::validation("Слишком много строк"))?;
            repo::insert_document_line(
                tx,
                line_id,
                document_id,
                line_no,
                line.product_id,
                line.qty,
                line.unit_price,
                line.line_total,
            )
            .await?;
            let (from_location, to_location) = if kind == "receipt" {
                (None, Some(available))
            } else {
                (Some(available), None)
            };
            repo::insert_movement(
                tx,
                line_id,
                document_id,
                line.product_id,
                warehouse_id,
                from_location,
                to_location,
                line.qty,
            )
            .await?;
        }
        Ok(InsertOutcome::Inserted(document_id))
    }

    async fn load_document(&self, id: Uuid) -> Result<DocumentView, ServiceError> {
        let mut conn = self.db.pool.acquire().await?;
        repo::load_document(&mut conn, id)
            .await?
            .ok_or_else(|| ServiceError::internal("Созданный документ не найден"))
    }

    pub async fn list_documents(
        &self,
        principal: &Principal,
        kind: Option<&str>,
        cursor: Option<&str>,
        limit: Option<i64>,
    ) -> Result<Page<DocumentView>, ServiceError> {
        let limit = normalize_limit(limit)?;
        let created_by = self.document_list_filter(principal, kind)?;
        let kind_filter = match kind {
            Some("receipt") | Some("writeoff") | Some("sale") => Some(kind.unwrap()),
            Some("") | None => None,
            Some(_) => {
                return Err(ServiceError::field(
                    "kind",
                    "допустимо receipt, writeoff или sale",
                ));
            }
        };
        let cursor = match cursor {
            Some(value) => Some(decode_cursor::<DocumentCursor>(value)?.id),
            None => None,
        };
        let mut conn = self.db.pool.acquire().await?;
        let mut items =
            repo::list_documents(&mut conn, kind_filter, cursor, limit + 1, created_by).await?;
        let has_more = items.len() as i64 > limit;
        if has_more {
            items.pop();
        }
        let next_cursor = if has_more {
            items
                .last()
                .map(|item| encode_cursor(&DocumentCursor { id: item.id }))
                .transpose()?
        } else {
            None
        };
        Ok(Page { items, next_cursor })
    }

    fn document_list_filter(
        &self,
        principal: &Principal,
        kind: Option<&str>,
    ) -> Result<Option<Uuid>, ServiceError> {
        match kind {
            Some("sale") => {
                if principal.role.can(Permission::SalesReadAll) {
                    Ok(None)
                } else if principal.role.can(Permission::SalesReadOwn) {
                    Ok(Some(principal.user_id))
                } else {
                    Err(ServiceError::forbidden("Нет права смотреть продажи"))
                }
            }
            Some("receipt") | Some("writeoff") => {
                self.require(principal, Permission::LedgerRead)?;
                Ok(None)
            }
            Some("") | None => {
                if principal.role.can(Permission::LedgerRead)
                    && principal.role.can(Permission::SalesReadAll)
                {
                    Ok(None)
                } else {
                    Err(ServiceError::forbidden("Нет права смотреть все документы"))
                }
            }
            Some(_) => Err(ServiceError::field(
                "kind",
                "допустимо receipt, writeoff или sale",
            )),
        }
    }

    pub async fn get_document(
        &self,
        principal: &Principal,
        document_id: Uuid,
    ) -> Result<DocumentView, ServiceError> {
        let doc = self.load_document_optional(document_id).await?;
        let Some(doc) = doc else {
            return Err(ServiceError::not_found("Документ не найден"));
        };
        match doc.kind.as_str() {
            "sale" => {
                if principal.role.can(Permission::SalesReadAll)
                    || (principal.role.can(Permission::SalesReadOwn)
                        && doc.created_by_user_id == Some(principal.user_id))
                {
                    Ok(doc)
                } else {
                    Err(ServiceError::not_found("Документ не найден"))
                }
            }
            _ => {
                self.require(principal, Permission::LedgerRead)?;
                Ok(doc)
            }
        }
    }

    async fn load_document_optional(
        &self,
        document_id: Uuid,
    ) -> Result<Option<DocumentView>, ServiceError> {
        let mut conn = self.db.pool.acquire().await?;
        Ok(repo::load_document(&mut conn, document_id).await?)
    }
}

enum InsertOutcome {
    Inserted(Uuid),
    Replayed(Uuid),
}

fn prepare_qty_lines(lines: &[QtyLineInput]) -> Result<Vec<PreparedLine>, ServiceError> {
    if lines.is_empty() {
        return Err(ServiceError::field("lines", "нужна хотя бы одна строка"));
    }
    let mut prepared = Vec::with_capacity(lines.len());
    for (index, line) in lines.iter().enumerate() {
        let qty = validate_positive_qty(line.qty)
            .map_err(|_| ServiceError::field(format!("lines[{index}].qty"), "должно быть > 0"))?;
        prepared.push(PreparedLine {
            product_id: line.product_id,
            qty,
            unit_price: None,
            line_total: None,
        });
    }
    prepared.sort_by_key(|line| line.product_id);
    ensure_unique_products(&prepared)?;
    Ok(prepared)
}

fn ensure_unique_products(lines: &[PreparedLine]) -> Result<(), ServiceError> {
    let mut seen = HashSet::with_capacity(lines.len());
    for line in lines {
        if !seen.insert(line.product_id) {
            return Err(ServiceError::field(
                "lines",
                "товар не должен повторяться в одном документе",
            ));
        }
    }
    Ok(())
}

fn validate_price_value(value: Decimal) -> Result<Decimal, ServiceError> {
    validate_money(value).map_err(|_| ServiceError::validation("Некорректная цена"))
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

fn validate_text(field: &str, value: &str, max: usize) -> Result<String, ServiceError> {
    let value = value.trim();
    if value.is_empty() || value.chars().count() > max {
        return Err(ServiceError::field(
            field,
            format!("длина должна быть от 1 до {max} символов"),
        ));
    }
    Ok(value.to_owned())
}

fn request_hash(
    kind: &str,
    warehouse_id: Uuid,
    register_id: Option<Uuid>,
    lines: &[PreparedLine],
) -> Result<Vec<u8>, ServiceError> {
    let hash_lines: Vec<RequestHashLine> = lines
        .iter()
        .map(|line| RequestHashLine {
            product_id: line.product_id,
            qty: line.qty,
            unit_price: line.unit_price,
        })
        .collect();
    let envelope = RequestHashEnvelope {
        kind,
        warehouse_id,
        register_id,
        lines: &hash_lines,
    };
    let bytes = serde_json::to_vec(&envelope)
        .map_err(|_| ServiceError::internal("Не удалось вычислить хеш запроса"))?;
    Ok(sha256(&bytes))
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
