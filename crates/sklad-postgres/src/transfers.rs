use chrono::{DateTime, Utc};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::models::{TransferLineView, TransferView};

#[derive(Debug, Clone)]
pub struct NewTransfer {
    pub id: Uuid,
    pub from_warehouse_id: Uuid,
    pub to_warehouse_id: Uuid,
    pub comment: Option<String>,
    pub actor_scope: String,
    pub idempotency_key: String,
    pub request_hash: Vec<u8>,
    pub created_by_user_id: Option<Uuid>,
    pub api_token_id: Option<Uuid>,
}

#[derive(Debug, Clone, sqlx::FromRow)]
struct TransferHeadRow {
    id: Uuid,
    from_warehouse_id: Uuid,
    from_warehouse_name: String,
    to_warehouse_id: Uuid,
    to_warehouse_name: String,
    comment: Option<String>,
    created_at: DateTime<Utc>,
}

pub async fn insert_transfer(
    conn: &mut PgConnection,
    transfer: &NewTransfer,
) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar(
        "INSERT INTO stock_transfers
            (id, from_warehouse_id, to_warehouse_id, comment, actor_scope,
             idempotency_key, request_hash, created_by_user_id, api_token_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
         ON CONFLICT (actor_scope, idempotency_key) DO NOTHING
         RETURNING id",
    )
    .bind(transfer.id)
    .bind(transfer.from_warehouse_id)
    .bind(transfer.to_warehouse_id)
    .bind(&transfer.comment)
    .bind(&transfer.actor_scope)
    .bind(&transfer.idempotency_key)
    .bind(&transfer.request_hash)
    .bind(transfer.created_by_user_id)
    .bind(transfer.api_token_id)
    .fetch_optional(conn)
    .await
}

pub async fn find_transfer_by_idempotency(
    conn: &mut PgConnection,
    actor_scope: &str,
    idempotency_key: &str,
) -> Result<Option<(Uuid, Vec<u8>)>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, request_hash FROM stock_transfers
         WHERE actor_scope = $1 AND idempotency_key = $2",
    )
    .bind(actor_scope)
    .bind(idempotency_key)
    .fetch_optional(conn)
    .await
}

pub async fn load_transfer(
    conn: &mut PgConnection,
    transfer_id: Uuid,
) -> Result<Option<TransferView>, sqlx::Error> {
    let Some(head) = sqlx::query_as::<_, TransferHeadRow>(
        "SELECT t.id, t.from_warehouse_id, fw.name AS from_warehouse_name,
                t.to_warehouse_id, tw.name AS to_warehouse_name, t.comment, t.created_at
         FROM stock_transfers t
         JOIN warehouses fw ON fw.id = t.from_warehouse_id
         JOIN warehouses tw ON tw.id = t.to_warehouse_id
         WHERE t.id = $1",
    )
    .bind(transfer_id)
    .fetch_optional(&mut *conn)
    .await?
    else {
        return Ok(None);
    };

    let lines = sqlx::query_as::<_, TransferLineView>(
        "SELECT l.line_no, l.product_id, p.article, p.name, p.model, l.qty
         FROM stock_documents d
         JOIN stock_document_lines l ON l.document_id = d.id
         JOIN products p ON p.id = l.product_id
         WHERE d.transfer_id = $1 AND d.kind = 'transfer_out'
         ORDER BY l.line_no",
    )
    .bind(transfer_id)
    .fetch_all(&mut *conn)
    .await?;
    let total_qty = lines.iter().map(|line| line.qty).sum();

    Ok(Some(TransferView {
        id: head.id,
        from_warehouse_id: head.from_warehouse_id,
        from_warehouse_name: head.from_warehouse_name,
        to_warehouse_id: head.to_warehouse_id,
        to_warehouse_name: head.to_warehouse_name,
        comment: head.comment,
        created_at: head.created_at,
        lines,
        total_qty,
    }))
}

pub async fn list_transfers(
    conn: &mut PgConnection,
    cursor: Option<Uuid>,
    limit: i64,
) -> Result<Vec<TransferView>, sqlx::Error> {
    let ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM stock_transfers
         WHERE ($1::uuid IS NULL OR id < $1)
         ORDER BY id DESC LIMIT $2",
    )
    .bind(cursor)
    .bind(limit)
    .fetch_all(&mut *conn)
    .await?;
    let mut transfers = Vec::with_capacity(ids.len());
    for id in ids {
        if let Some(transfer) = load_transfer(conn, id).await? {
            transfers.push(transfer);
        }
    }
    Ok(transfers)
}
