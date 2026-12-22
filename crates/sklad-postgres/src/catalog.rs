use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde_json::Value;
use sqlx::PgConnection;
use sqlx::types::Json as SqlxJson;
use uuid::Uuid;

use crate::models::{
    AttributeField, BrandView, CategoryView, ProductImageRecord, ProductImageView, ProductView,
};

#[derive(Debug, Clone, sqlx::FromRow)]
struct ProductRow {
    id: Uuid,
    article: String,
    category_id: Uuid,
    category_name: String,
    brand_id: Option<Uuid>,
    brand_name: Option<String>,
    name: String,
    model: String,
    attributes: SqlxJson<Value>,
    purchase_price: Decimal,
    retail_price: Decimal,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
    row_version: i64,
}

#[derive(Debug, Clone, sqlx::FromRow)]
struct CategoryRow {
    id: Uuid,
    name: String,
    attribute_schema: SqlxJson<Value>,
    attribute_fields: SqlxJson<Vec<AttributeField>>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
    row_version: i64,
}

fn into_category_view(row: CategoryRow) -> CategoryView {
    CategoryView {
        id: row.id,
        name: row.name,
        attribute_schema: row.attribute_schema.0,
        attribute_fields: row.attribute_fields.0,
        created_at: row.created_at,
        updated_at: row.updated_at,
        row_version: row.row_version,
    }
}

#[derive(Debug, Clone)]
pub struct ProductWrite {
    pub id: Uuid,
    pub article: String,
    pub category_id: Uuid,
    pub brand_id: Option<Uuid>,
    pub name: String,
    pub model: String,
    pub attributes: Value,
    pub purchase_price: Decimal,
    pub retail_price: Decimal,
    pub barcodes: Vec<String>,
}

async fn barcodes_for(
    conn: &mut PgConnection,
    product_ids: &[Uuid],
) -> Result<Vec<(Uuid, String)>, sqlx::Error> {
    if product_ids.is_empty() {
        return Ok(Vec::new());
    }
    sqlx::query_as::<_, (Uuid, String)>(
        "SELECT product_id, barcode FROM product_barcodes
         WHERE product_id = ANY($1) ORDER BY barcode",
    )
    .bind(product_ids)
    .fetch_all(conn)
    .await
}

fn into_view(row: ProductRow, barcodes: Vec<String>) -> ProductView {
    ProductView {
        id: row.id,
        article: row.article,
        category_id: row.category_id,
        category_name: row.category_name,
        brand_id: row.brand_id,
        brand_name: row.brand_name,
        name: row.name,
        model: row.model,
        attributes: row.attributes.0,
        purchase_price: Some(row.purchase_price),
        retail_price: row.retail_price,
        barcodes,
        images: Vec::new(),
        created_at: row.created_at,
        updated_at: row.updated_at,
        row_version: row.row_version,
    }
}

pub async fn list_categories(conn: &mut PgConnection) -> Result<Vec<CategoryView>, sqlx::Error> {
    let rows = sqlx::query_as::<_, CategoryRow>(
        "SELECT id, name, attribute_schema, attribute_fields, created_at, updated_at, row_version
         FROM categories ORDER BY lower(name)",
    )
    .fetch_all(conn)
    .await?;
    Ok(rows.into_iter().map(into_category_view).collect())
}

pub async fn get_category(
    conn: &mut PgConnection,
    id: Uuid,
) -> Result<Option<CategoryView>, sqlx::Error> {
    let row = sqlx::query_as::<_, CategoryRow>(
        "SELECT id, name, attribute_schema, attribute_fields, created_at, updated_at, row_version
         FROM categories WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(conn)
    .await?;
    Ok(row.map(into_category_view))
}

pub async fn insert_category(
    conn: &mut PgConnection,
    id: Uuid,
    name: &str,
    schema: &Value,
    fields: &[AttributeField],
) -> Result<CategoryView, sqlx::Error> {
    let row = sqlx::query_as::<_, CategoryRow>(
        "INSERT INTO categories (id, name, attribute_schema, attribute_fields)
         VALUES ($1, $2, $3, $4)
         RETURNING id, name, attribute_schema, attribute_fields, created_at, updated_at, row_version",
    )
    .bind(id)
    .bind(name)
    .bind(SqlxJson(schema.clone()))
    .bind(SqlxJson(fields.to_vec()))
    .fetch_one(conn)
    .await?;
    Ok(into_category_view(row))
}

pub async fn update_category(
    conn: &mut PgConnection,
    id: Uuid,
    name: &str,
    schema: &Value,
    fields: &[AttributeField],
) -> Result<Option<CategoryView>, sqlx::Error> {
    let row = sqlx::query_as::<_, CategoryRow>(
        "UPDATE categories
         SET name = $2, attribute_schema = $3, attribute_fields = $4,
             updated_at = now(), row_version = row_version + 1
         WHERE id = $1
         RETURNING id, name, attribute_schema, attribute_fields, created_at, updated_at, row_version",
    )
    .bind(id)
    .bind(name)
    .bind(SqlxJson(schema.clone()))
    .bind(SqlxJson(fields.to_vec()))
    .fetch_optional(conn)
    .await?;
    Ok(row.map(into_category_view))
}

pub async fn delete_category(conn: &mut PgConnection, id: Uuid) -> Result<bool, sqlx::Error> {
    let result = sqlx::query("DELETE FROM categories WHERE id = $1")
        .bind(id)
        .execute(conn)
        .await?;
    Ok(result.rows_affected() > 0)
}

pub async fn product_attributes_for_category(
    conn: &mut PgConnection,
    category_id: Uuid,
) -> Result<Vec<(Uuid, Value)>, sqlx::Error> {
    let rows = sqlx::query_as::<_, (Uuid, SqlxJson<Value>)>(
        "SELECT id, attributes FROM products WHERE category_id = $1",
    )
    .bind(category_id)
    .fetch_all(conn)
    .await?;
    Ok(rows.into_iter().map(|(id, json)| (id, json.0)).collect())
}

pub async fn list_brands(conn: &mut PgConnection) -> Result<Vec<BrandView>, sqlx::Error> {
    sqlx::query_as::<_, BrandView>(
        "SELECT id, name, created_at, updated_at, row_version
         FROM brands ORDER BY lower(name)",
    )
    .fetch_all(conn)
    .await
}

pub async fn get_brand(
    conn: &mut PgConnection,
    id: Uuid,
) -> Result<Option<BrandView>, sqlx::Error> {
    sqlx::query_as::<_, BrandView>(
        "SELECT id, name, created_at, updated_at, row_version FROM brands WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(conn)
    .await
}

pub async fn insert_brand(
    conn: &mut PgConnection,
    id: Uuid,
    name: &str,
) -> Result<BrandView, sqlx::Error> {
    sqlx::query_as::<_, BrandView>(
        "INSERT INTO brands (id, name) VALUES ($1, $2)
         RETURNING id, name, created_at, updated_at, row_version",
    )
    .bind(id)
    .bind(name)
    .fetch_one(conn)
    .await
}

pub async fn update_brand(
    conn: &mut PgConnection,
    id: Uuid,
    name: &str,
) -> Result<Option<BrandView>, sqlx::Error> {
    sqlx::query_as::<_, BrandView>(
        "UPDATE brands SET name = $2, updated_at = now(), row_version = row_version + 1
         WHERE id = $1
         RETURNING id, name, created_at, updated_at, row_version",
    )
    .bind(id)
    .bind(name)
    .fetch_optional(conn)
    .await
}

pub async fn delete_brand(conn: &mut PgConnection, id: Uuid) -> Result<bool, sqlx::Error> {
    let result = sqlx::query("DELETE FROM brands WHERE id = $1")
        .bind(id)
        .execute(conn)
        .await?;
    Ok(result.rows_affected() > 0)
}

pub async fn list_products(
    conn: &mut PgConnection,
    search: Option<&str>,
    category_id: Option<Uuid>,
    brand_id: Option<Uuid>,
    cursor: Option<(&str, Uuid)>,
    limit: i64,
) -> Result<Vec<ProductView>, sqlx::Error> {
    let (cursor_article, cursor_id) = match cursor {
        Some((article, id)) => (Some(article), Some(id)),
        None => (None, None),
    };
    let rows = sqlx::query_as::<_, ProductRow>(
        "SELECT p.id, p.article, p.category_id, c.name AS category_name,
                p.brand_id, b.name AS brand_name, p.name, p.model, p.attributes,
                p.purchase_price, p.retail_price, p.created_at, p.updated_at, p.row_version
         FROM products p
         JOIN categories c ON c.id = p.category_id
         LEFT JOIN brands b ON b.id = p.brand_id
         WHERE ($1::text IS NULL OR lower(p.article) LIKE '%' || lower($1) || '%'
                OR lower(p.name) LIKE '%' || lower($1) || '%'
                OR lower(p.model) LIKE '%' || lower($1) || '%')
           AND ($2::uuid IS NULL OR p.category_id = $2)
           AND ($3::uuid IS NULL OR p.brand_id = $3)
           AND ($4::text IS NULL OR (lower(p.article), p.id) > ($4, $5::uuid))
         ORDER BY lower(p.article), p.id
         LIMIT $6",
    )
    .bind(search)
    .bind(category_id)
    .bind(brand_id)
    .bind(cursor_article)
    .bind(cursor_id)
    .bind(limit)
    .fetch_all(&mut *conn)
    .await?;

    let ids: Vec<Uuid> = rows.iter().map(|r| r.id).collect();
    let barcodes = barcodes_for(conn, &ids).await?;

    let mut views = Vec::with_capacity(rows.len());
    for row in rows {
        let id = row.id;
        let product_barcodes: Vec<String> = barcodes
            .iter()
            .filter(|(pid, _)| *pid == id)
            .map(|(_, barcode)| barcode.clone())
            .collect();
        views.push(into_view(row, product_barcodes));
    }
    Ok(views)
}

pub async fn get_product(
    conn: &mut PgConnection,
    id: Uuid,
) -> Result<Option<ProductView>, sqlx::Error> {
    let row = sqlx::query_as::<_, ProductRow>(
        "SELECT p.id, p.article, p.category_id, c.name AS category_name,
                p.brand_id, b.name AS brand_name, p.name, p.model, p.attributes,
                p.purchase_price, p.retail_price, p.created_at, p.updated_at, p.row_version
         FROM products p
         JOIN categories c ON c.id = p.category_id
         LEFT JOIN brands b ON b.id = p.brand_id
         WHERE p.id = $1",
    )
    .bind(id)
    .fetch_optional(&mut *conn)
    .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let barcodes = barcodes_for(conn, &[row.id]).await?;
    Ok(Some(into_view(
        row,
        barcodes.into_iter().map(|(_, b)| b).collect(),
    )))
}

pub async fn get_product_by_barcode(
    conn: &mut PgConnection,
    barcode: &str,
) -> Result<Option<ProductView>, sqlx::Error> {
    let id: Option<Uuid> =
        sqlx::query_scalar("SELECT product_id FROM product_barcodes WHERE barcode = $1")
            .bind(barcode)
            .fetch_optional(&mut *conn)
            .await?;
    match id {
        Some(id) => get_product(conn, id).await,
        None => Ok(None),
    }
}

pub async fn insert_product(
    conn: &mut PgConnection,
    product: &ProductWrite,
) -> Result<ProductView, sqlx::Error> {
    sqlx::query(
        "INSERT INTO products
            (id, article, category_id, brand_id, name, model, attributes, purchase_price, retail_price)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(product.id)
    .bind(&product.article)
    .bind(product.category_id)
    .bind(product.brand_id)
    .bind(&product.name)
    .bind(&product.model)
    .bind(SqlxJson(product.attributes.clone()))
    .bind(product.purchase_price)
    .bind(product.retail_price)
    .execute(&mut *conn)
    .await?;

    for barcode in &product.barcodes {
        sqlx::query("INSERT INTO product_barcodes (barcode, product_id) VALUES ($1, $2)")
            .bind(barcode)
            .bind(product.id)
            .execute(&mut *conn)
            .await?;
    }

    get_product(conn, product.id)
        .await?
        .ok_or(sqlx::Error::RowNotFound)
}

pub async fn update_product(
    conn: &mut PgConnection,
    product: &ProductWrite,
    expected_version: i64,
) -> Result<Option<ProductView>, sqlx::Error> {
    let updated = sqlx::query(
        "UPDATE products
         SET article = $2, category_id = $3, brand_id = $4, name = $5, model = $6, attributes = $7,
             purchase_price = $8, retail_price = $9, updated_at = now(), row_version = row_version + 1
         WHERE id = $1 AND row_version = $10",
    )
    .bind(product.id)
    .bind(&product.article)
    .bind(product.category_id)
    .bind(product.brand_id)
    .bind(&product.name)
    .bind(&product.model)
    .bind(SqlxJson(product.attributes.clone()))
    .bind(product.purchase_price)
    .bind(product.retail_price)
    .bind(expected_version)
    .execute(&mut *conn)
    .await?;
    if updated.rows_affected() == 0 {
        return Ok(None);
    }
    get_product(conn, product.id).await
}

pub async fn add_barcode(
    conn: &mut PgConnection,
    product_id: Uuid,
    barcode: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query("INSERT INTO product_barcodes (barcode, product_id) VALUES ($1, $2)")
        .bind(barcode)
        .bind(product_id)
        .execute(conn)
        .await?;
    Ok(())
}

pub async fn delete_barcode(
    conn: &mut PgConnection,
    product_id: Uuid,
    barcode: &str,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query("DELETE FROM product_barcodes WHERE product_id = $1 AND barcode = $2")
        .bind(product_id)
        .bind(barcode)
        .execute(conn)
        .await?;
    Ok(result.rows_affected() > 0)
}

pub async fn delete_product(conn: &mut PgConnection, id: Uuid) -> Result<bool, sqlx::Error> {
    let result = sqlx::query("DELETE FROM products WHERE id = $1")
        .bind(id)
        .execute(conn)
        .await?;
    Ok(result.rows_affected() > 0)
}

pub async fn category_name_exists(
    conn: &mut PgConnection,
    name: &str,
    except_id: Option<Uuid>,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM categories WHERE lower(name) = lower($1)
                       AND ($2::uuid IS NULL OR id <> $2))",
    )
    .bind(name)
    .bind(except_id)
    .fetch_one(conn)
    .await
}

pub async fn brand_name_exists(
    conn: &mut PgConnection,
    name: &str,
    except_id: Option<Uuid>,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM brands WHERE lower(name) = lower($1)
                       AND ($2::uuid IS NULL OR id <> $2))",
    )
    .bind(name)
    .bind(except_id)
    .fetch_one(conn)
    .await
}

pub async fn lock_product(conn: &mut PgConnection, product_id: Uuid) -> Result<bool, sqlx::Error> {
    let id: Option<Uuid> = sqlx::query_scalar("SELECT id FROM products WHERE id = $1 FOR UPDATE")
        .bind(product_id)
        .fetch_optional(conn)
        .await?;
    Ok(id.is_some())
}

pub async fn list_product_images(
    conn: &mut PgConnection,
    product_id: Uuid,
) -> Result<Vec<ProductImageView>, sqlx::Error> {
    sqlx::query_as::<_, ProductImageView>(
        "SELECT id, product_id, position, mime, bytes, width, height, created_at
         FROM product_images WHERE product_id = $1 ORDER BY position",
    )
    .bind(product_id)
    .fetch_all(conn)
    .await
}

pub async fn list_product_image_records(
    conn: &mut PgConnection,
    product_id: Uuid,
) -> Result<Vec<ProductImageRecord>, sqlx::Error> {
    sqlx::query_as::<_, ProductImageRecord>(
        "SELECT id, product_id, position, original_key, card_key, thumb_key, mime, bytes,
                width, height, sha256, created_at
         FROM product_images WHERE product_id = $1 ORDER BY position",
    )
    .bind(product_id)
    .fetch_all(conn)
    .await
}

pub async fn get_product_image_record(
    conn: &mut PgConnection,
    image_id: Uuid,
) -> Result<Option<ProductImageRecord>, sqlx::Error> {
    sqlx::query_as::<_, ProductImageRecord>(
        "SELECT id, product_id, position, original_key, card_key, thumb_key, mime, bytes,
                width, height, sha256, created_at
         FROM product_images WHERE id = $1",
    )
    .bind(image_id)
    .fetch_optional(conn)
    .await
}

pub async fn insert_product_image(
    conn: &mut PgConnection,
    record: &ProductImageRecord,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO product_images
            (id, product_id, position, original_key, card_key, thumb_key, mime, bytes,
             width, height, sha256)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
    )
    .bind(record.id)
    .bind(record.product_id)
    .bind(record.position)
    .bind(&record.original_key)
    .bind(&record.card_key)
    .bind(&record.thumb_key)
    .bind(&record.mime)
    .bind(record.bytes)
    .bind(record.width)
    .bind(record.height)
    .bind(&record.sha256)
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn delete_product_image(
    conn: &mut PgConnection,
    image_id: Uuid,
) -> Result<Option<ProductImageRecord>, sqlx::Error> {
    sqlx::query_as::<_, ProductImageRecord>(
        "DELETE FROM product_images WHERE id = $1 RETURNING
            id, product_id, position, original_key, card_key, thumb_key, mime, bytes,
            width, height, sha256, created_at",
    )
    .bind(image_id)
    .fetch_optional(conn)
    .await
}

pub async fn set_product_image_positions(
    conn: &mut PgConnection,
    product_id: Uuid,
    ordered_ids: &[Uuid],
) -> Result<(), sqlx::Error> {
    for (index, image_id) in ordered_ids.iter().enumerate() {
        let position = i16::try_from(index + 1).unwrap_or(i16::MAX);
        sqlx::query("UPDATE product_images SET position = $3 WHERE product_id = $1 AND id = $2")
            .bind(product_id)
            .bind(image_id)
            .bind(position)
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}

pub async fn search_product_ids(
    conn: &mut PgConnection,
    query: &str,
    limit: i64,
) -> Result<Vec<Uuid>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT p.id
         FROM products p
         WHERE lower(p.article) = lower($1)
            OR EXISTS (
                SELECT 1 FROM product_barcodes b
                WHERE b.product_id = p.id AND b.barcode = $1
            )
            OR lower(p.name) LIKE '%' || lower($1) || '%'
            OR lower(p.model) LIKE '%' || lower($1) || '%'
            OR similarity(lower(p.name), lower($1)) >= 0.15
            OR similarity(lower(p.model), lower($1)) >= 0.15
         ORDER BY
            CASE
                WHEN lower(p.article) = lower($1) THEN 0
                WHEN EXISTS (
                    SELECT 1 FROM product_barcodes b
                    WHERE b.product_id = p.id AND b.barcode = $1
                ) THEN 1
                WHEN lower(p.name) = lower($1) THEN 2
                WHEN lower(p.article) LIKE lower($1) || '%' THEN 3
                WHEN lower(p.name) LIKE lower($1) || '%' THEN 4
                ELSE 5
            END,
            greatest(similarity(lower(p.name), lower($1)), similarity(lower(p.model), lower($1))) DESC,
            lower(p.name), p.id
         LIMIT $2",
    )
    .bind(query)
    .bind(limit)
    .fetch_all(conn)
    .await
}

pub async fn available_qty_at_warehouse(
    conn: &mut PgConnection,
    product_id: Uuid,
    warehouse_id: Uuid,
) -> Result<Option<i64>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT available_qty FROM stock_by_warehouse
         WHERE product_id = $1 AND warehouse_id = $2",
    )
    .bind(product_id)
    .bind(warehouse_id)
    .fetch_optional(conn)
    .await
}
