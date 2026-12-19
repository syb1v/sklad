use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde_json::Value;
use sqlx::PgConnection;
use sqlx::types::Json;
use uuid::Uuid;

use crate::models::{ApiTokenAuth, ApiTokenView, OrderLineView, OrderView};

#[derive(Debug, Clone)]
pub struct NewOrder {
    pub id: Uuid,
    pub external_ref: Option<String>,
    pub warehouse_id: Uuid,
    pub comment: Option<String>,
    pub payment_method: Option<&'static str>,
    pub payment_note: Option<String>,
    pub actor_scope: String,
    pub idempotency_key: String,
    pub request_hash: Vec<u8>,
    pub created_by_user_id: Option<Uuid>,
    pub api_token_id: Option<Uuid>,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct OrderHeadRow {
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
}

pub async fn insert_api_token(
    conn: &mut PgConnection,
    id: Uuid,
    name: &str,
    prefix: &str,
    token_hash: &[u8],
    scopes: &[String],
    created_by_user_id: Uuid,
) -> Result<ApiTokenView, sqlx::Error> {
    sqlx::query_as::<_, ApiTokenView>(
        "INSERT INTO api_tokens (id, name, prefix, token_hash, scopes, created_by_user_id)
         VALUES ($1, $2, $3, $4, $5, $6)
         RETURNING id, name, prefix, scopes, created_at, expires_at, revoked_at, last_used_at",
    )
    .bind(id)
    .bind(name)
    .bind(prefix)
    .bind(token_hash)
    .bind(scopes)
    .bind(created_by_user_id)
    .fetch_one(conn)
    .await
}

pub async fn list_api_tokens(conn: &mut PgConnection) -> Result<Vec<ApiTokenView>, sqlx::Error> {
    sqlx::query_as::<_, ApiTokenView>(
        "SELECT id, name, prefix, scopes, created_at, expires_at, revoked_at, last_used_at
         FROM api_tokens ORDER BY created_at DESC",
    )
    .fetch_all(conn)
    .await
}

pub async fn revoke_api_token(
    conn: &mut PgConnection,
    id: Uuid,
) -> Result<Option<ApiTokenView>, sqlx::Error> {
    sqlx::query_as::<_, ApiTokenView>(
        "UPDATE api_tokens SET revoked_at = now() WHERE id = $1 AND revoked_at IS NULL
         RETURNING id, name, prefix, scopes, created_at, expires_at, revoked_at, last_used_at",
    )
    .bind(id)
    .fetch_optional(conn)
    .await
}

pub async fn find_api_token_by_hash(
    conn: &mut PgConnection,
    token_hash: &[u8],
) -> Result<Option<ApiTokenAuth>, sqlx::Error> {
    let row = sqlx::query_as::<_, (Uuid, Vec<String>, Uuid, String, String, bool)>(
        "SELECT t.id, t.scopes, u.id, u.login, u.role, u.is_active
         FROM api_tokens t
         JOIN users u ON u.id = t.created_by_user_id
         WHERE t.token_hash = $1 AND t.revoked_at IS NULL
           AND (t.expires_at IS NULL OR t.expires_at > now())",
    )
    .bind(token_hash)
    .fetch_optional(conn)
    .await?;
    Ok(row.map(
        |(token_id, scopes, created_by_user_id, login, role, is_active)| ApiTokenAuth {
            token_id,
            scopes,
            created_by_user_id,
            login: format!("api:{login}"),
            role,
            is_active,
        },
    ))
}

pub async fn touch_api_token(conn: &mut PgConnection, id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE api_tokens SET last_used_at = now() WHERE id = $1")
        .bind(id)
        .execute(conn)
        .await?;
    Ok(())
}

pub async fn insert_order(
    conn: &mut PgConnection,
    order: &NewOrder,
) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar(
        "INSERT INTO orders
            (id, external_ref, warehouse_id, comment, payment_method, payment_note,
             actor_scope, idempotency_key, request_hash, created_by_user_id, api_token_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
         ON CONFLICT (actor_scope, idempotency_key) DO NOTHING
         RETURNING id",
    )
    .bind(order.id)
    .bind(&order.external_ref)
    .bind(order.warehouse_id)
    .bind(&order.comment)
    .bind(order.payment_method)
    .bind(&order.payment_note)
    .bind(&order.actor_scope)
    .bind(&order.idempotency_key)
    .bind(&order.request_hash)
    .bind(order.created_by_user_id)
    .bind(order.api_token_id)
    .fetch_optional(conn)
    .await
}

pub async fn find_order_by_idempotency(
    conn: &mut PgConnection,
    actor_scope: &str,
    idempotency_key: &str,
) -> Result<Option<(Uuid, Vec<u8>)>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, request_hash FROM orders
         WHERE actor_scope = $1 AND idempotency_key = $2",
    )
    .bind(actor_scope)
    .bind(idempotency_key)
    .fetch_optional(conn)
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_order_line(
    conn: &mut PgConnection,
    id: Uuid,
    order_id: Uuid,
    line_no: i32,
    product_id: Uuid,
    qty: i64,
    unit_price: Decimal,
    line_total: Decimal,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO order_lines
            (id, order_id, line_no, product_id, qty, unit_price, line_total)
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(id)
    .bind(order_id)
    .bind(line_no)
    .bind(product_id)
    .bind(qty)
    .bind(unit_price)
    .bind(line_total)
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn lock_order(
    conn: &mut PgConnection,
    order_id: Uuid,
) -> Result<Option<(String, Uuid)>, sqlx::Error> {
    let row = sqlx::query_as::<_, (String, Uuid)>(
        "SELECT status, warehouse_id FROM orders WHERE id = $1 FOR UPDATE",
    )
    .bind(order_id)
    .fetch_optional(conn)
    .await?;
    Ok(row)
}

pub async fn update_order_status(
    conn: &mut PgConnection,
    order_id: Uuid,
    status: &str,
    payment_method: Option<&str>,
    payment_note: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE orders
         SET status = $2,
             payment_method = COALESCE($3, payment_method),
             payment_note = COALESCE($4, payment_note),
             updated_at = now(),
             row_version = row_version + 1
         WHERE id = $1",
    )
    .bind(order_id)
    .bind(status)
    .bind(payment_method)
    .bind(payment_note)
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn load_order(
    conn: &mut PgConnection,
    order_id: Uuid,
) -> Result<Option<OrderView>, sqlx::Error> {
    let Some(head) = sqlx::query_as::<_, OrderHeadRow>(
        "SELECT id, external_ref, warehouse_id, status, comment, payment_method, payment_note,
                created_at, updated_at, row_version
         FROM orders WHERE id = $1",
    )
    .bind(order_id)
    .fetch_optional(&mut *conn)
    .await?
    else {
        return Ok(None);
    };

    let lines = sqlx::query_as::<_, OrderLineView>(
        "SELECT l.line_no, l.product_id, p.article, p.name, p.model, l.qty,
                l.unit_price, l.line_total
         FROM order_lines l
         JOIN products p ON p.id = l.product_id
         WHERE l.order_id = $1 ORDER BY l.line_no",
    )
    .bind(order_id)
    .fetch_all(conn)
    .await?;
    let total = lines
        .iter()
        .fold(Decimal::new(0, 2), |acc, line| acc + line.line_total)
        .round_dp(2);

    Ok(Some(OrderView {
        id: head.id,
        external_ref: head.external_ref,
        warehouse_id: head.warehouse_id,
        status: head.status,
        comment: head.comment,
        payment_method: head.payment_method,
        payment_note: head.payment_note,
        created_at: head.created_at,
        updated_at: head.updated_at,
        row_version: head.row_version,
        lines,
        total,
    }))
}

pub async fn list_orders(
    conn: &mut PgConnection,
    status: Option<&str>,
    cursor: Option<Uuid>,
    limit: i64,
) -> Result<Vec<OrderView>, sqlx::Error> {
    let ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM orders
         WHERE ($1::text IS NULL OR status = $1)
           AND ($2::uuid IS NULL OR id < $2)
         ORDER BY id DESC LIMIT $3",
    )
    .bind(status)
    .bind(cursor)
    .bind(limit)
    .fetch_all(&mut *conn)
    .await?;
    let mut orders = Vec::with_capacity(ids.len());
    for id in ids {
        if let Some(order) = load_order(conn, id).await? {
            orders.push(order);
        }
    }
    Ok(orders)
}

pub async fn insert_client_device(
    conn: &mut PgConnection,
    id: Uuid,
    kind: &str,
    label: Option<&str>,
    user_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO client_devices (id, kind, label, created_by_user_id)
         VALUES ($1, $2, $3, $4)
         ON CONFLICT (id) DO UPDATE
         SET kind = EXCLUDED.kind, label = COALESCE(EXCLUDED.label, client_devices.label),
             last_seen_at = now()",
    )
    .bind(id)
    .bind(kind)
    .bind(label)
    .bind(user_id)
    .execute(conn)
    .await?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_sync_op(
    conn: &mut PgConnection,
    device_id: Uuid,
    sequence: i64,
    client_op_id: Uuid,
    operator_user_id: Uuid,
    kind: &str,
    payload: &Value,
    status: &str,
    document_id: Option<Uuid>,
    error_code: Option<&str>,
    error_detail: Option<&str>,
    occurred_at: DateTime<Utc>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO offline_sync_ops
            (device_id, sequence, client_op_id, operator_user_id, kind, payload, status,
             document_id, error_code, error_detail, occurred_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
    )
    .bind(device_id)
    .bind(sequence)
    .bind(client_op_id)
    .bind(operator_user_id)
    .bind(kind)
    .bind(Json(payload))
    .bind(status)
    .bind(document_id)
    .bind(error_code)
    .bind(error_detail)
    .bind(occurred_at)
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn find_sync_op(
    conn: &mut PgConnection,
    device_id: Uuid,
    client_op_id: Uuid,
) -> Result<Option<(String, Option<Uuid>, Option<String>, Option<String>)>, sqlx::Error> {
    sqlx::query_as(
        "SELECT status, document_id, error_code, error_detail FROM offline_sync_ops
         WHERE device_id = $1 AND client_op_id = $2",
    )
    .bind(device_id)
    .bind(client_op_id)
    .fetch_optional(conn)
    .await
}

pub async fn sync_sequence_exists(
    conn: &mut PgConnection,
    device_id: Uuid,
    sequence: i64,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM offline_sync_ops WHERE device_id = $1 AND sequence = $2)",
    )
    .bind(device_id)
    .bind(sequence)
    .fetch_one(conn)
    .await
}
