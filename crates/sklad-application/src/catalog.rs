use rust_decimal::Decimal;
use serde_json::{Value, json};
use sklad_domain::{Permission, validate_money};
use sklad_postgres::catalog as repo;
use sklad_postgres::models::{AttributeField, BrandView, CategoryView, Page, ProductView};
use sklad_postgres::{constraint_name, is_unique_violation};
use uuid::Uuid;

use crate::error::ServiceError;
use crate::inputs::{
    BarcodeInput, BrandInput, CategoryInput, Principal, ProductCreateInput, ProductUpdateInput,
};
use crate::{ProductCursor, Service, decode_cursor, encode_cursor, new_id, normalize_limit};

impl Service {
    pub async fn list_categories(
        &self,
        principal: &Principal,
    ) -> Result<Vec<CategoryView>, ServiceError> {
        self.require(principal, Permission::CatalogRead)?;
        let mut conn = self.db.pool.acquire().await?;
        Ok(repo::list_categories(&mut conn).await?)
    }

    pub async fn create_category(
        &self,
        principal: &Principal,
        input: CategoryInput,
    ) -> Result<CategoryView, ServiceError> {
        self.require(principal, Permission::CatalogWrite)?;
        let name = validate_name("name", &input.name, 128)?;
        let (schema, fields) = resolve_category_attributes(&input)?;
        let mut conn = self.db.pool.acquire().await?;
        if repo::category_name_exists(&mut conn, &name, None).await? {
            return Err(ServiceError::conflict(
                "category_exists",
                "Категория с таким названием уже существует",
            ));
        }
        repo::insert_category(&mut conn, new_id(), &name, &schema, &fields)
            .await
            .map_err(map_category_insert_error)
    }

    pub async fn update_category(
        &self,
        principal: &Principal,
        category_id: Uuid,
        input: CategoryInput,
    ) -> Result<CategoryView, ServiceError> {
        self.require(principal, Permission::CatalogWrite)?;
        let name = validate_name("name", &input.name, 128)?;
        let (schema, fields) = resolve_category_attributes(&input)?;

        let mut tx = self.db.pool.begin().await?;
        if repo::get_category(&mut tx, category_id).await?.is_none() {
            return Err(ServiceError::not_found("Категория не найдена"));
        }
        if repo::category_name_exists(&mut tx, &name, Some(category_id)).await? {
            return Err(ServiceError::conflict(
                "category_exists",
                "Категория с таким названием уже существует",
            ));
        }
        for (product_id, attributes) in
            repo::product_attributes_for_category(&mut tx, category_id).await?
        {
            if jsonschema::validate(&schema, &attributes).is_err() {
                return Err(ServiceError::conflict(
                    "category_schema_incompatible",
                    format!("Атрибуты товара {product_id} не проходят новую схему категории"),
                ));
            }
        }
        let category = repo::update_category(&mut tx, category_id, &name, &schema, &fields)
            .await?
            .ok_or_else(|| ServiceError::not_found("Категория не найдена"))?;
        tx.commit().await?;
        Ok(category)
    }

    pub async fn delete_category(
        &self,
        principal: &Principal,
        category_id: Uuid,
    ) -> Result<(), ServiceError> {
        self.require(principal, Permission::CatalogWrite)?;
        let mut conn = self.db.pool.acquire().await?;
        match repo::delete_category(&mut conn, category_id).await {
            Ok(true) => Ok(()),
            Ok(false) => Err(ServiceError::not_found("Категория не найдена")),
            Err(error) if is_foreign_key_violation(&error) => Err(ServiceError::conflict(
                "category_in_use",
                "Категория используется товарами",
            )),
            Err(error) => Err(error.into()),
        }
    }

    pub async fn list_brands(&self, principal: &Principal) -> Result<Vec<BrandView>, ServiceError> {
        self.require(principal, Permission::CatalogRead)?;
        let mut conn = self.db.pool.acquire().await?;
        Ok(repo::list_brands(&mut conn).await?)
    }

    pub async fn create_brand(
        &self,
        principal: &Principal,
        input: BrandInput,
    ) -> Result<BrandView, ServiceError> {
        self.require(principal, Permission::CatalogWrite)?;
        let name = validate_name("name", &input.name, 128)?;
        let mut conn = self.db.pool.acquire().await?;
        if repo::brand_name_exists(&mut conn, &name, None).await? {
            return Err(ServiceError::conflict(
                "brand_exists",
                "Бренд с таким названием уже существует",
            ));
        }
        repo::insert_brand(&mut conn, new_id(), &name)
            .await
            .map_err(|error| {
                if is_unique_violation(&error) {
                    ServiceError::conflict("brand_exists", "Бренд с таким названием уже существует")
                } else {
                    error.into()
                }
            })
    }

    pub async fn update_brand(
        &self,
        principal: &Principal,
        brand_id: Uuid,
        input: BrandInput,
    ) -> Result<BrandView, ServiceError> {
        self.require(principal, Permission::CatalogWrite)?;
        let name = validate_name("name", &input.name, 128)?;
        let mut conn = self.db.pool.acquire().await?;
        if repo::brand_name_exists(&mut conn, &name, Some(brand_id)).await? {
            return Err(ServiceError::conflict(
                "brand_exists",
                "Бренд с таким названием уже существует",
            ));
        }
        repo::update_brand(&mut conn, brand_id, &name)
            .await?
            .ok_or_else(|| ServiceError::not_found("Бренд не найден"))
    }

    pub async fn delete_brand(
        &self,
        principal: &Principal,
        brand_id: Uuid,
    ) -> Result<(), ServiceError> {
        self.require(principal, Permission::CatalogWrite)?;
        let mut conn = self.db.pool.acquire().await?;
        match repo::delete_brand(&mut conn, brand_id).await {
            Ok(true) => Ok(()),
            Ok(false) => Err(ServiceError::not_found("Бренд не найден")),
            Err(error) if is_foreign_key_violation(&error) => Err(ServiceError::conflict(
                "brand_in_use",
                "Бренд используется товарами",
            )),
            Err(error) => Err(error.into()),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn list_products(
        &self,
        principal: &Principal,
        search: Option<&str>,
        category_id: Option<Uuid>,
        brand_id: Option<Uuid>,
        cursor: Option<&str>,
        limit: Option<i64>,
        include_images: bool,
    ) -> Result<Page<ProductView>, ServiceError> {
        self.require(principal, Permission::CatalogRead)?;
        let limit = normalize_limit(limit)?;
        let cursor = match cursor {
            Some(value) => {
                let decoded: ProductCursor = decode_cursor(value)?;
                Some((decoded.article, decoded.id))
            }
            None => None,
        };
        let search = search.map(str::trim).filter(|value| !value.is_empty());
        let mut conn = self.db.pool.acquire().await?;
        let mut items = repo::list_products(
            &mut conn,
            search,
            category_id,
            brand_id,
            cursor.as_ref().map(|(article, id)| (article.as_str(), *id)),
            limit + 1,
        )
        .await?;
        let has_more = items.len() as i64 > limit;
        if has_more {
            items.pop();
        }
        let next_cursor = if has_more {
            items
                .last()
                .map(|item| {
                    encode_cursor(&ProductCursor {
                        article: item.article.to_lowercase(),
                        id: item.id,
                    })
                })
                .transpose()?
        } else {
            None
        };
        for item in &mut items {
            self.redact_product(principal, item);
            if include_images {
                item.images = repo::list_product_images(&mut conn, item.id).await?;
            }
        }
        Ok(Page { items, next_cursor })
    }

    pub async fn search_products(
        &self,
        principal: &Principal,
        query: &str,
        warehouse_id: Option<Uuid>,
        limit: Option<i64>,
    ) -> Result<Vec<crate::SearchProductResult>, ServiceError> {
        self.require(principal, Permission::CatalogRead)?;
        let query = query.trim();
        if query.is_empty() {
            return Err(ServiceError::field(
                "q",
                "строка поиска не должна быть пустой",
            ));
        }
        let limit = normalize_limit(limit)?.min(50);
        let mut conn = self.db.pool.acquire().await?;
        let ids = repo::search_product_ids(&mut conn, query, limit).await?;
        let mut results = Vec::with_capacity(ids.len());
        for id in ids {
            let Some(mut product) = repo::get_product(&mut conn, id).await? else {
                continue;
            };
            let available_qty = match warehouse_id {
                Some(warehouse_id) => {
                    repo::available_qty_at_warehouse(&mut conn, id, warehouse_id).await?
                }
                None => None,
            };
            self.redact_product(principal, &mut product);
            results.push(crate::SearchProductResult {
                product,
                available_qty,
            });
        }
        Ok(results)
    }

    pub async fn get_product(
        &self,
        principal: &Principal,
        product_id: Uuid,
    ) -> Result<ProductView, ServiceError> {
        self.require(principal, Permission::CatalogRead)?;
        let mut conn = self.db.pool.acquire().await?;
        let mut product = repo::get_product(&mut conn, product_id)
            .await?
            .ok_or_else(|| ServiceError::not_found("Товар не найден"))?;
        self.redact_product(principal, &mut product);
        Ok(product)
    }

    pub async fn find_product_by_barcode(
        &self,
        principal: &Principal,
        barcode: &str,
    ) -> Result<ProductView, ServiceError> {
        self.require(principal, Permission::CatalogRead)?;
        let barcode = validate_barcode(barcode)?;
        let mut conn = self.db.pool.acquire().await?;
        let mut product = repo::get_product_by_barcode(&mut conn, &barcode)
            .await?
            .ok_or_else(|| ServiceError::not_found("Товар со штрихкодом не найден"))?;
        self.redact_product(principal, &mut product);
        Ok(product)
    }

    pub async fn product_availability(
        &self,
        principal: &Principal,
        product_id: Uuid,
        warehouse_id: Uuid,
    ) -> Result<Option<i64>, ServiceError> {
        self.require(principal, Permission::CatalogRead)?;
        let mut conn = self.db.pool.acquire().await?;
        Ok(repo::available_qty_at_warehouse(&mut conn, product_id, warehouse_id).await?)
    }

    pub async fn create_product(
        &self,
        principal: &Principal,
        input: ProductCreateInput,
    ) -> Result<ProductView, ServiceError> {
        self.require(principal, Permission::CatalogWrite)?;
        let article = validate_name("article", &input.article, 64)?;
        let name = validate_name(
            "name",
            input.name.as_deref().unwrap_or(input.model.as_str()),
            256,
        )?;
        let model = validate_name("model", &input.model, 256)?;
        let purchase_price = validate_price("purchase_price", input.purchase_price)?;
        let retail_price = validate_price("retail_price", input.retail_price)?;
        let attributes = validate_attributes_object(input.attributes)?;
        let mut barcodes = Vec::new();
        for barcode in input.barcodes.unwrap_or_default() {
            let normalized = validate_barcode(&barcode)?;
            if !barcodes.contains(&normalized) {
                barcodes.push(normalized);
            }
        }
        barcodes.sort();

        let mut tx = self.db.pool.begin().await?;
        let category = repo::get_category(&mut tx, input.category_id)
            .await?
            .ok_or_else(|| ServiceError::field("category_id", "категория не найдена"))?;
        validate_attributes_against(&category.attribute_schema, &attributes)?;
        if let Some(brand_id) = input.brand_id
            && repo::get_brand(&mut tx, brand_id).await?.is_none()
        {
            return Err(ServiceError::field("brand_id", "бренд не найден"));
        }
        let product_id = new_id();
        let write = repo::ProductWrite {
            id: product_id,
            article,
            category_id: input.category_id,
            brand_id: input.brand_id,
            name,
            model,
            attributes,
            purchase_price,
            retail_price,
            barcodes,
        };
        let mut product = repo::insert_product(&mut tx, &write)
            .await
            .map_err(map_product_write_error)?;
        tx.commit().await?;
        self.redact_product(principal, &mut product);
        Ok(product)
    }

    pub async fn update_product(
        &self,
        principal: &Principal,
        product_id: Uuid,
        input: ProductUpdateInput,
    ) -> Result<ProductView, ServiceError> {
        self.require(principal, Permission::CatalogWrite)?;
        let article = validate_name("article", &input.article, 64)?;
        let model = validate_name("model", &input.model, 256)?;
        let purchase_price = validate_price("purchase_price", input.purchase_price)?;
        let retail_price = validate_price("retail_price", input.retail_price)?;
        let attributes = validate_attributes_object(input.attributes)?;

        let mut tx = self.db.pool.begin().await?;
        let current = repo::get_product(&mut tx, product_id)
            .await?
            .ok_or_else(|| ServiceError::not_found("Товар не найден"))?;
        let name = validate_name(
            "name",
            input.name.as_deref().unwrap_or(current.name.as_str()),
            256,
        )?;
        let category = repo::get_category(&mut tx, input.category_id)
            .await?
            .ok_or_else(|| ServiceError::field("category_id", "категория не найдена"))?;
        validate_attributes_against(&category.attribute_schema, &attributes)?;
        if let Some(brand_id) = input.brand_id
            && repo::get_brand(&mut tx, brand_id).await?.is_none()
        {
            return Err(ServiceError::field("brand_id", "бренд не найден"));
        }
        let write = repo::ProductWrite {
            id: product_id,
            article,
            category_id: input.category_id,
            brand_id: input.brand_id,
            name,
            model,
            attributes,
            purchase_price,
            retail_price,
            barcodes: Vec::new(),
        };
        let Some(mut product) = repo::update_product(&mut tx, &write, input.row_version).await?
        else {
            return Err(ServiceError::new(
                412,
                "version_conflict",
                "Товар уже изменён",
                "Обновите карточку и повторите изменение",
            ));
        };
        tx.commit().await?;
        self.redact_product(principal, &mut product);
        Ok(product)
    }

    pub async fn delete_product(
        &self,
        principal: &Principal,
        product_id: Uuid,
    ) -> Result<(), ServiceError> {
        self.require(principal, Permission::CatalogWrite)?;
        let mut conn = self.db.pool.acquire().await?;
        match repo::delete_product(&mut conn, product_id).await {
            Ok(true) => Ok(()),
            Ok(false) => Err(ServiceError::not_found("Товар не найден")),
            Err(error) if is_foreign_key_violation(&error) => Err(ServiceError::conflict(
                "product_in_use",
                "Товар используется в документах или остатках",
            )),
            Err(error) => Err(error.into()),
        }
    }

    pub async fn add_barcode(
        &self,
        principal: &Principal,
        product_id: Uuid,
        input: BarcodeInput,
    ) -> Result<ProductView, ServiceError> {
        self.require(principal, Permission::CatalogWrite)?;
        let barcode = validate_barcode(&input.barcode)?;
        let mut tx = self.db.pool.begin().await?;
        if repo::get_product(&mut tx, product_id).await?.is_none() {
            return Err(ServiceError::not_found("Товар не найден"));
        }
        repo::add_barcode(&mut tx, product_id, &barcode)
            .await
            .map_err(|error| {
                if is_unique_violation(&error) {
                    ServiceError::conflict(
                        "barcode_conflict",
                        "Штрихкод уже привязан к другому товару",
                    )
                } else {
                    error.into()
                }
            })?;
        let mut product = repo::get_product(&mut tx, product_id)
            .await?
            .ok_or_else(|| ServiceError::not_found("Товар не найден"))?;
        tx.commit().await?;
        self.redact_product(principal, &mut product);
        Ok(product)
    }

    pub async fn delete_barcode(
        &self,
        principal: &Principal,
        product_id: Uuid,
        barcode: &str,
    ) -> Result<ProductView, ServiceError> {
        self.require(principal, Permission::CatalogWrite)?;
        let barcode = validate_barcode(barcode)?;
        let mut tx = self.db.pool.begin().await?;
        if !repo::delete_barcode(&mut tx, product_id, &barcode).await? {
            return Err(ServiceError::not_found("Штрихкод не найден у товара"));
        }
        let mut product = repo::get_product(&mut tx, product_id)
            .await?
            .ok_or_else(|| ServiceError::not_found("Товар не найден"))?;
        tx.commit().await?;
        self.redact_product(principal, &mut product);
        Ok(product)
    }

    pub(crate) fn redact_product(&self, principal: &Principal, product: &mut ProductView) {
        if principal.is_api() || !principal.role.can(Permission::PurchasePriceRead) {
            product.purchase_price = None;
        }
    }
}

pub(crate) fn validate_name(field: &str, value: &str, max: usize) -> Result<String, ServiceError> {
    let value = value.trim();
    if value.is_empty() || value.chars().count() > max {
        return Err(ServiceError::field(
            field,
            format!("длина должна быть от 1 до {max} символов"),
        ));
    }
    Ok(value.to_owned())
}

pub(crate) fn validate_price(field: &str, value: Decimal) -> Result<Decimal, ServiceError> {
    validate_money(value)
        .map_err(|_| ServiceError::field(field, "цена должна быть неотрицательной, до 2 знаков"))
}

fn validate_barcode(value: &str) -> Result<String, ServiceError> {
    let value = value.trim();
    if value.is_empty() || value.chars().count() > 64 {
        return Err(ServiceError::field(
            "barcode",
            "штрихкод должен содержать от 1 до 64 символов",
        ));
    }
    Ok(value.to_owned())
}

fn resolve_category_attributes(
    input: &CategoryInput,
) -> Result<(Value, Vec<AttributeField>), ServiceError> {
    if let Some(fields) = &input.attribute_fields {
        let fields = normalize_attribute_fields(fields)?;
        let schema = compile_attribute_schema(&fields);
        return Ok((schema, fields));
    }
    let schema = validate_category_schema(input.attribute_schema.clone())?;
    let fields = fields_from_schema(&schema);
    Ok((schema, fields))
}

fn normalize_attribute_fields(
    fields: &[AttributeField],
) -> Result<Vec<AttributeField>, ServiceError> {
    let mut result = Vec::with_capacity(fields.len());
    let mut seen = std::collections::HashSet::new();
    for (index, field) in fields.iter().enumerate() {
        let key = field.key.trim().to_owned();
        if key.is_empty()
            || key.chars().count() > 64
            || !key.chars().next().is_some_and(|ch| ch.is_ascii_lowercase())
            || !key
                .chars()
                .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_')
        {
            return Err(ServiceError::field(
                format!("attribute_fields[{index}].key"),
                "код поля: латиница в нижнем регистре, цифры, _, начинается с буквы",
            ));
        }
        if !seen.insert(key.clone()) {
            return Err(ServiceError::field(
                format!("attribute_fields[{index}].key"),
                "код поля должен быть уникальным",
            ));
        }
        let label = field.label.trim().to_owned();
        if label.is_empty() || label.chars().count() > 128 {
            return Err(ServiceError::field(
                format!("attribute_fields[{index}].label"),
                "название поля от 1 до 128 символов",
            ));
        }
        let kind = field.kind.trim().to_ascii_lowercase();
        if !matches!(
            kind.as_str(),
            "text" | "textarea" | "integer" | "number" | "boolean" | "choice"
        ) {
            return Err(ServiceError::field(
                format!("attribute_fields[{index}].type"),
                "неизвестный тип поля",
            ));
        }
        let mut options = Vec::new();
        if kind == "choice" {
            for option in &field.options {
                let option = option.trim();
                if !option.is_empty() && !options.iter().any(|item: &String| item == option) {
                    options.push(option.to_owned());
                }
            }
            if options.is_empty() {
                return Err(ServiceError::field(
                    format!("attribute_fields[{index}].options"),
                    "для выбора нужен хотя бы один вариант",
                ));
            }
        }
        result.push(AttributeField {
            key,
            label,
            kind,
            required: field.required,
            options,
        });
    }
    Ok(result)
}

fn compile_attribute_schema(fields: &[AttributeField]) -> Value {
    let mut properties = serde_json::Map::new();
    let mut required = Vec::new();
    for field in fields {
        let mut property = serde_json::Map::new();
        let json_type = match field.kind.as_str() {
            "integer" => "integer",
            "number" => "number",
            "boolean" => "boolean",
            _ => "string",
        };
        property.insert("type".into(), Value::String(json_type.into()));
        property.insert("title".into(), Value::String(field.label.clone()));
        if field.kind == "choice" {
            property.insert(
                "enum".into(),
                Value::Array(field.options.iter().cloned().map(Value::String).collect()),
            );
        }
        properties.insert(field.key.clone(), Value::Object(property));
        if field.required {
            required.push(Value::String(field.key.clone()));
        }
    }
    json!({
        "type": "object",
        "properties": Value::Object(properties),
        "required": Value::Array(required),
        "additionalProperties": true,
    })
}

fn fields_from_schema(schema: &Value) -> Vec<AttributeField> {
    let Some(properties) = schema.get("properties").and_then(Value::as_object) else {
        return Vec::new();
    };
    let required: Vec<&str> = schema
        .get("required")
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let mut keys: Vec<&String> = properties.keys().collect();
    keys.sort();
    keys.into_iter()
        .map(|key| {
            let value = &properties[key];
            let options: Vec<String> = value
                .get("enum")
                .and_then(Value::as_array)
                .map(|items| {
                    items
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default();
            let kind = if !options.is_empty() {
                "choice"
            } else {
                match value.get("type").and_then(Value::as_str) {
                    Some("integer") => "integer",
                    Some("number") => "number",
                    Some("boolean") => "boolean",
                    _ => "text",
                }
            };
            AttributeField {
                key: key.clone(),
                label: value
                    .get("title")
                    .and_then(Value::as_str)
                    .filter(|title| !title.trim().is_empty())
                    .unwrap_or(key)
                    .to_owned(),
                kind: kind.to_owned(),
                required: required.contains(&key.as_str()),
                options,
            }
        })
        .collect()
}

fn validate_category_schema(schema: Option<Value>) -> Result<Value, ServiceError> {
    let schema = schema.unwrap_or_else(|| json!({}));
    if !schema.is_object() {
        return Err(ServiceError::field(
            "attribute_schema",
            "схема атрибутов должна быть JSON-объектом",
        ));
    }
    Ok(schema)
}

fn validate_attributes_object(attributes: Option<Value>) -> Result<Value, ServiceError> {
    let attributes = attributes.unwrap_or_else(|| json!({}));
    if !attributes.is_object() {
        return Err(ServiceError::field(
            "attributes",
            "атрибуты должны быть JSON-объектом",
        ));
    }
    Ok(attributes)
}

fn validate_attributes_against(schema: &Value, attributes: &Value) -> Result<(), ServiceError> {
    jsonschema::validate(schema, attributes).map_err(|error| {
        ServiceError::field(
            "attributes",
            format!("не соответствуют схеме категории: {error}"),
        )
    })?;
    Ok(())
}

fn is_foreign_key_violation(error: &sqlx::Error) -> bool {
    matches!(error, sqlx::Error::Database(db) if db.is_foreign_key_violation())
}

fn map_category_insert_error(error: sqlx::Error) -> ServiceError {
    if is_unique_violation(&error) {
        ServiceError::conflict(
            "category_exists",
            "Категория с таким названием уже существует",
        )
    } else {
        error.into()
    }
}

fn map_product_write_error(error: sqlx::Error) -> ServiceError {
    match constraint_name(&error) {
        Some("products_article_lower_uq") => {
            ServiceError::conflict("article_conflict", "Товар с таким артикулом уже существует")
        }
        Some("product_barcodes_pkey") => {
            ServiceError::conflict("barcode_conflict", "Штрихкод уже привязан к другому товару")
        }
        Some("products_category_id_fkey") => {
            ServiceError::field("category_id", "категория не найдена")
        }
        Some("products_brand_id_fkey") => ServiceError::field("brand_id", "бренд не найден"),
        _ => error.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(
        key: &str,
        label: &str,
        kind: &str,
        required: bool,
        options: &[&str],
    ) -> AttributeField {
        AttributeField {
            key: key.into(),
            label: label.into(),
            kind: kind.into(),
            required,
            options: options.iter().map(|value| (*value).to_owned()).collect(),
        }
    }

    #[test]
    fn attribute_fields_compile_to_json_schema_and_roundtrip() {
        let input = vec![
            field("color", "Цвет", "text", true, &[]),
            field("storage_gb", "Память, ГБ", "integer", true, &[]),
            field("condition", "Состояние", "choice", false, &["Новый", "Б/У"]),
            field("warranty", "Гарантия", "boolean", false, &[]),
        ];
        let fields = normalize_attribute_fields(&input).expect("fields");
        let schema = compile_attribute_schema(&fields);
        assert_eq!(schema["properties"]["color"]["type"], "string");
        assert_eq!(schema["properties"]["storage_gb"]["type"], "integer");
        assert_eq!(schema["properties"]["condition"]["enum"][0], "Новый");
        assert_eq!(schema["required"], json!(["color", "storage_gb"]));
        assert!(
            jsonschema::validate(
                &schema,
                &json!({"color": "black", "storage_gb": 128, "condition": "Новый"})
            )
            .is_ok()
        );
        assert!(jsonschema::validate(&schema, &json!({"color": "black"})).is_err());

        let mut parsed = fields_from_schema(&schema);
        let mut expected = fields.clone();
        parsed.sort_by(|left, right| left.key.cmp(&right.key));
        expected.sort_by(|left, right| left.key.cmp(&right.key));
        assert_eq!(parsed, expected);
    }

    #[test]
    fn attribute_fields_validation_rejects_duplicates_and_empty_choice() {
        let duplicate = vec![
            field("color", "Цвет", "text", false, &[]),
            field("color", "Другой цвет", "text", false, &[]),
        ];
        assert!(normalize_attribute_fields(&duplicate).is_err());
        let no_options = vec![field("condition", "Состояние", "choice", false, &[])];
        assert!(normalize_attribute_fields(&no_options).is_err());
        let bad_key = vec![field("Цвет", "Цвет", "text", false, &[])];
        assert!(normalize_attribute_fields(&bad_key).is_err());
    }

    #[test]
    fn legacy_schema_is_converted_to_human_fields() {
        let schema = json!({
            "type": "object",
            "properties": {
                "color": {"type": "string", "title": "Цвет"}
            },
            "required": ["color"]
        });
        let fields = fields_from_schema(&schema);
        assert_eq!(fields.len(), 1);
        assert_eq!(fields[0].key, "color");
        assert_eq!(fields[0].label, "Цвет");
        assert_eq!(fields[0].kind, "text");
        assert!(fields[0].required);
    }
}
