use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::models::{
    DocumentLineView, DocumentView, MovementView, RegisterView, StockBalanceView, WarehouseView,
};

#[derive(Debug, Clone)]
pub struct NewDocument {
    pub id: Uuid,
    pub kind: &'static str,
    pub warehouse_id: Uuid,
    pub register_id: Option<Uuid>,
    pub source: &'static str,
    pub offline: bool,
    pub actor_scope: String,
    pub idempotency_key: String,
    pub request_hash: Vec<u8>,
    pub created_by_user_id: Option<Uuid>,
    pub telegram_user_id: Option<i64>,
    pub api_token_id: Option<Uuid>,
    pub order_id: Option<Uuid>,
    pub transfer_id: Option<Uuid>,
    pub payment_method: Option<&'static str>,
    pub payment_note: Option<String>,
    pub client_device_id: Option<Uuid>,
    pub occurred_at: DateTime<Utc>,
}

#[derive(Debug, Clone, sqlx::FromRow)]
struct DocumentHeadRow {
    id: Uuid,
    kind: String,
    warehouse_id: Uuid,
    register_id: Option<Uuid>,
    source: String,
    offline: bool,
    created_by_user_id: Option<Uuid>,
    order_id: Option<Uuid>,
    payment_method: Option<String>,
    payment_note: Option<String>,
    occurred_at: DateTime<Utc>,
    created_at: DateTime<Utc>,
}

pub async fn list_warehouses(conn: &mut PgConnection) -> Result<Vec<WarehouseView>, sqlx::Error> {
    sqlx::query_as::<_, WarehouseView>(
        "SELECT id, code, name, is_active, created_at, updated_at, row_version
         FROM warehouses ORDER BY lower(code)",
    )
    .fetch_all(conn)
    .await
}

pub async fn insert_warehouse(
    conn: &mut PgConnection,
    id: Uuid,
    code: &str,
    name: &str,
) -> Result<WarehouseView, sqlx::Error> {
    sqlx::query_as::<_, WarehouseView>(
        "INSERT INTO warehouses (id, code, name) VALUES ($1, $2, $3)
         RETURNING id, code, name, is_active, created_at, updated_at, row_version",
    )
    .bind(id)
    .bind(code)
    .bind(name)
    .fetch_one(conn)
    .await
}

pub async fn update_warehouse(
    conn: &mut PgConnection,
    id: Uuid,
    name: &str,
    is_active: bool,
) -> Result<Option<WarehouseView>, sqlx::Error> {
    sqlx::query_as::<_, WarehouseView>(
        "UPDATE warehouses
         SET name = $2, is_active = $3, updated_at = now(), row_version = row_version + 1
         WHERE id = $1
         RETURNING id, code, name, is_active, created_at, updated_at, row_version",
    )
    .bind(id)
    .bind(name)
    .bind(is_active)
    .fetch_optional(conn)
    .await
}

pub async fn list_registers(conn: &mut PgConnection) -> Result<Vec<RegisterView>, sqlx::Error> {
    sqlx::query_as::<_, RegisterView>(
        "SELECT r.id, r.warehouse_id, r.name, r.is_active,
                l.id AS location_id, r.created_at, r.updated_at, r.row_version
         FROM cash_registers r
         JOIN stock_locations l ON l.register_id = r.id AND l.kind = 'register'
         ORDER BY r.name, r.id",
    )
    .fetch_all(conn)
    .await
}

pub async fn get_register(
    conn: &mut PgConnection,
    id: Uuid,
) -> Result<Option<RegisterView>, sqlx::Error> {
    sqlx::query_as::<_, RegisterView>(
        "SELECT r.id, r.warehouse_id, r.name, r.is_active,
                l.id AS location_id, r.created_at, r.updated_at, r.row_version
         FROM cash_registers r
         JOIN stock_locations l ON l.register_id = r.id AND l.kind = 'register'
         WHERE r.id = $1",
    )
    .bind(id)
    .fetch_optional(conn)
    .await
}

pub async fn insert_register(
    conn: &mut PgConnection,
    id: Uuid,
    warehouse_id: Uuid,
    name: &str,
) -> Result<RegisterView, sqlx::Error> {
    sqlx::query("INSERT INTO cash_registers (id, warehouse_id, name) VALUES ($1, $2, $3)")
        .bind(id)
        .bind(warehouse_id)
        .bind(name)
        .execute(&mut *conn)
        .await?;
    get_register(conn, id)
        .await?
        .ok_or(sqlx::Error::RowNotFound)
}

pub async fn available_location(
    conn: &mut PgConnection,
    warehouse_id: Uuid,
) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT id FROM stock_locations WHERE warehouse_id = $1 AND kind = 'available'",
    )
    .bind(warehouse_id)
    .fetch_optional(conn)
    .await
}

pub async fn product_retail_price(
    conn: &mut PgConnection,
    product_id: Uuid,
) -> Result<Option<Decimal>, sqlx::Error> {
    sqlx::query_scalar("SELECT retail_price FROM products WHERE id = $1")
        .bind(product_id)
        .fetch_optional(conn)
        .await
}

pub async fn insert_document_head(
    conn: &mut PgConnection,
    doc: &NewDocument,
) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar(
        "INSERT INTO stock_documents
            (id, kind, warehouse_id, register_id, source, offline, actor_scope,
             idempotency_key, request_hash, created_by_user_id, telegram_user_id,
             api_token_id, order_id, transfer_id, payment_method, payment_note, client_device_id, occurred_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18)
         ON CONFLICT (actor_scope, idempotency_key) DO NOTHING
         RETURNING id",
    )
    .bind(doc.id)
    .bind(doc.kind)
    .bind(doc.warehouse_id)
    .bind(doc.register_id)
    .bind(doc.source)
    .bind(doc.offline)
    .bind(&doc.actor_scope)
    .bind(&doc.idempotency_key)
    .bind(&doc.request_hash)
    .bind(doc.created_by_user_id)
    .bind(doc.telegram_user_id)
    .bind(doc.api_token_id)
    .bind(doc.order_id)
    .bind(doc.transfer_id)
    .bind(doc.payment_method)
    .bind(&doc.payment_note)
    .bind(doc.client_device_id)
    .bind(doc.occurred_at)
    .fetch_optional(conn)
    .await
}

pub async fn find_document_by_idempotency(
    conn: &mut PgConnection,
    actor_scope: &str,
    idempotency_key: &str,
) -> Result<Option<(Uuid, Vec<u8>)>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, request_hash FROM stock_documents
         WHERE actor_scope = $1 AND idempotency_key = $2",
    )
    .bind(actor_scope)
    .bind(idempotency_key)
    .fetch_optional(conn)
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_document_line(
    conn: &mut PgConnection,
    id: Uuid,
    document_id: Uuid,
    line_no: i32,
    product_id: Uuid,
    qty: i64,
    unit_price: Option<Decimal>,
    line_total: Option<Decimal>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO stock_document_lines
            (id, document_id, line_no, product_id, qty, unit_price, line_total)
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(id)
    .bind(document_id)
    .bind(line_no)
    .bind(product_id)
    .bind(qty)
    .bind(unit_price)
    .bind(line_total)
    .execute(conn)
    .await?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_movement(
    conn: &mut PgConnection,
    line_id: Uuid,
    document_id: Uuid,
    product_id: Uuid,
    warehouse_id: Uuid,
    from_location_id: Option<Uuid>,
    to_location_id: Option<Uuid>,
    qty: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO stock_movements
            (line_id, document_id, product_id, warehouse_id, from_location_id, to_location_id, qty)
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(line_id)
    .bind(document_id)
    .bind(product_id)
    .bind(warehouse_id)
    .bind(from_location_id)
    .bind(to_location_id)
    .bind(qty)
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn load_document(
    conn: &mut PgConnection,
    id: Uuid,
) -> Result<Option<DocumentView>, sqlx::Error> {
    let Some(head) = sqlx::query_as::<_, DocumentHeadRow>(
        "SELECT id, kind, warehouse_id, register_id, source, offline, created_by_user_id,
                order_id, payment_method, payment_note, occurred_at, created_at
         FROM stock_documents WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(&mut *conn)
    .await?
    else {
        return Ok(None);
    };

    let lines = sqlx::query_as::<_, DocumentLineView>(
        "SELECT l.line_no, l.product_id, p.article, p.model, l.qty, l.unit_price, l.line_total
         FROM stock_document_lines l
         JOIN products p ON p.id = l.product_id
         WHERE l.document_id = $1
         ORDER BY l.line_no",
    )
    .bind(id)
    .fetch_all(conn)
    .await?;

    let total = lines
        .iter()
        .filter_map(|line| line.line_total)
        .fold(Decimal::new(0, 2), |acc, value| acc + value)
        .round_dp(2);

    Ok(Some(DocumentView {
        id: head.id,
        kind: head.kind,
        warehouse_id: head.warehouse_id,
        register_id: head.register_id,
        source: head.source,
        offline: head.offline,
        order_id: head.order_id,
        payment_method: head.payment_method,
        payment_note: head.payment_note,
        created_by_user_id: head.created_by_user_id,
        occurred_at: head.occurred_at,
        created_at: head.created_at,
        lines,
        total,
    }))
}

pub async fn list_documents(
    conn: &mut PgConnection,
    kind: Option<&str>,
    cursor: Option<Uuid>,
    limit: i64,
    created_by: Option<Uuid>,
) -> Result<Vec<DocumentView>, sqlx::Error> {
    let ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM stock_documents
         WHERE ($1::text IS NULL OR kind = $1)
           AND ($2::uuid IS NULL OR id < $2)
           AND ($4::uuid IS NULL OR created_by_user_id = $4)
         ORDER BY id DESC
         LIMIT $3",
    )
    .bind(kind)
    .bind(cursor)
    .bind(limit)
    .bind(created_by)
    .fetch_all(&mut *conn)
    .await?;

    let mut docs = Vec::with_capacity(ids.len());
    for id in ids {
        if let Some(doc) = load_document(conn, id).await? {
            docs.push(doc);
        }
    }
    Ok(docs)
}

pub async fn stock_balances(
    conn: &mut PgConnection,
    warehouse_id: Option<Uuid>,
    cursor: Option<(Uuid, Uuid)>,
    limit: i64,
) -> Result<Vec<StockBalanceView>, sqlx::Error> {
    let (cursor_product, cursor_warehouse) = match cursor {
        Some((product, warehouse)) => (Some(product), Some(warehouse)),
        None => (None, None),
    };
    sqlx::query_as::<_, StockBalanceView>(
        "SELECT sw.product_id, p.article, p.model, c.name AS category_name,
                b.name AS brand_name, sw.warehouse_id, w.name AS warehouse_name,
                sw.on_hand_qty, sw.available_qty, sw.register_qty, sw.order_qty,
                p.purchase_price, p.retail_price
         FROM stock_by_warehouse sw
         JOIN products p ON p.id = sw.product_id
         JOIN categories c ON c.id = p.category_id
         LEFT JOIN brands b ON b.id = p.brand_id
         JOIN warehouses w ON w.id = sw.warehouse_id
         WHERE ($1::uuid IS NULL OR sw.warehouse_id = $1)
           AND ($2::uuid IS NULL OR (sw.product_id, sw.warehouse_id) > ($2, $3::uuid))
         ORDER BY sw.product_id, sw.warehouse_id
         LIMIT $4",
    )
    .bind(warehouse_id)
    .bind(cursor_product)
    .bind(cursor_warehouse)
    .bind(limit)
    .fetch_all(conn)
    .await
}

pub async fn list_movements(
    conn: &mut PgConnection,
    cursor: Option<i64>,
    limit: i64,
) -> Result<Vec<MovementView>, sqlx::Error> {
    sqlx::query_as::<_, MovementView>(
        "SELECT m.id, m.document_id, d.kind AS document_kind, d.source, m.warehouse_id,
                m.product_id, p.article, p.model,
                CASE WHEN m.from_location_id IS NOT NULL THEN -m.qty ELSE m.qty END AS qty_delta,
                fl.kind AS from_kind, tl.kind AS to_kind, m.created_at
         FROM stock_movements m
         JOIN stock_documents d ON d.id = m.document_id
         JOIN products p ON p.id = m.product_id
         LEFT JOIN stock_locations fl ON fl.id = m.from_location_id
         LEFT JOIN stock_locations tl ON tl.id = m.to_location_id
         WHERE ($1::bigint IS NULL OR m.id < $1)
         ORDER BY m.id DESC
         LIMIT $2",
    )
    .bind(cursor)
    .bind(limit)
    .fetch_all(conn)
    .await
}

pub async fn order_location(
    conn: &mut PgConnection,
    order_id: Uuid,
) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar("SELECT id FROM stock_locations WHERE order_id = $1 AND kind = 'order'")
        .bind(order_id)
        .fetch_optional(conn)
        .await
}

pub async fn insert_order_location(
    conn: &mut PgConnection,
    id: Uuid,
    warehouse_id: Uuid,
    order_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query("SELECT sklad_create_order_location($1, $2, $3)")
        .bind(id)
        .bind(warehouse_id)
        .bind(order_id)
        .execute(conn)
        .await?;
    Ok(())
}

pub async fn warehouse_active(
    conn: &mut PgConnection,
    warehouse_id: Uuid,
) -> Result<Option<bool>, sqlx::Error> {
    sqlx::query_scalar("SELECT is_active FROM warehouses WHERE id = $1")
        .bind(warehouse_id)
        .fetch_optional(conn)
        .await
}
