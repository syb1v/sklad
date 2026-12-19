use rust_decimal::Decimal;
use serde_json::{Value, json};
use sklad_domain::{Permission, validate_money};
use sklad_postgres::catalog as repo;
use sklad_postgres::models::{BrandView, CategoryView, Page, ProductView};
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
        let schema = validate_category_schema(input.attribute_schema)?;
        let mut conn = self.db.pool.acquire().await?;
        if repo::category_name_exists(&mut conn, &name, None).await? {
            return Err(ServiceError::conflict(
                "category_exists",
                "Категория с таким названием уже существует",
            ));
        }
        repo::insert_category(&mut conn, new_id(), &name, &schema)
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
        let schema = validate_category_schema(input.attribute_schema)?;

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
        let category = repo::update_category(&mut tx, category_id, &name, &schema)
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
