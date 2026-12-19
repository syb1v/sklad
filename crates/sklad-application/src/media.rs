use std::io::Cursor;

use image::ImageReader;
use sklad_domain::Permission;
use sklad_postgres::catalog as repo;
use sklad_postgres::models::{ProductImageRecord, ProductImageView};
use uuid::Uuid;

use crate::error::ServiceError;
use crate::inputs::{Principal, ReorderImagesInput};
use crate::{Service, new_id, sha256};

const MAX_IMAGE_BYTES: usize = 10 * 1024 * 1024;

pub struct ImageFile {
    pub bytes: Vec<u8>,
    pub mime: String,
    pub sha256: Vec<u8>,
}

impl Service {
    pub async fn list_product_images(
        &self,
        principal: &Principal,
        product_id: Uuid,
    ) -> Result<Vec<ProductImageView>, ServiceError> {
        self.require(principal, Permission::CatalogRead)?;
        let mut conn = self.db.pool.acquire().await?;
        if repo::get_product(&mut conn, product_id).await?.is_none() {
            return Err(ServiceError::not_found("Товар не найден"));
        }
        Ok(repo::list_product_images(&mut conn, product_id).await?)
    }

    pub async fn upload_product_image(
        &self,
        principal: &Principal,
        product_id: Uuid,
        bytes: Vec<u8>,
        position: Option<i16>,
    ) -> Result<ProductImageView, ServiceError> {
        self.require(principal, Permission::CatalogWrite)?;
        if bytes.is_empty() || bytes.len() > MAX_IMAGE_BYTES {
            return Err(ServiceError::field(
                "file",
                "файл должен быть непустым и не больше 10 МБ",
            ));
        }
        let reader = ImageReader::new(Cursor::new(&bytes))
            .with_guessed_format()
            .map_err(|_| ServiceError::field("file", "не удалось определить формат изображения"))?;
        let format = reader
            .format()
            .ok_or_else(|| ServiceError::field("file", "поддерживаются JPEG, PNG и WebP"))?;
        let mime = match format {
            image::ImageFormat::Jpeg => "image/jpeg",
            image::ImageFormat::Png => "image/png",
            image::ImageFormat::WebP => "image/webp",
            _ => {
                return Err(ServiceError::field(
                    "file",
                    "поддерживаются только JPEG, PNG и WebP",
                ));
            }
        };
        let (width, height) = reader
            .into_dimensions()
            .map_err(|_| ServiceError::field("file", "повреждённое изображение"))?;
        if width == 0 || height == 0 || width > 12_000 || height > 12_000 {
            return Err(ServiceError::field(
                "file",
                "недопустимые размеры изображения",
            ));
        }

        let mut tx = self.db.pool.begin().await?;
        if !repo::lock_product(&mut tx, product_id).await? {
            return Err(ServiceError::not_found("Товар не найден"));
        }
        let existing = repo::list_product_image_records(&mut tx, product_id).await?;
        if existing.len() >= 10 {
            return Err(ServiceError::conflict(
                "image_limit",
                "У товара уже 10 изображений",
            ));
        }
        let used: Vec<i16> = existing.iter().map(|image| image.position).collect();
        let position = match position {
            Some(position) if (1..=10).contains(&position) => {
                if used.contains(&position) {
                    return Err(ServiceError::conflict(
                        "image_position_busy",
                        "Позиция уже занята другим изображением",
                    ));
                }
                position
            }
            Some(_) => return Err(ServiceError::field("position", "позиция от 1 до 10")),
            None => (1..=10)
                .find(|candidate| !used.contains(candidate))
                .ok_or_else(|| {
                    ServiceError::conflict("image_limit", "У товара уже 10 изображений")
                })?,
        };
        let image_id = new_id();
        let extension = match mime {
            "image/png" => "png",
            "image/webp" => "webp",
            _ => "jpg",
        };
        let original_key = format!("product-images/{image_id}.{extension}");
        let path = self.media_root.join(&original_key);
        if let Some(parent) = path.parent() {
            tokio::fs::create_dir_all(parent)
                .await
                .map_err(|_| ServiceError::internal("Не удалось создать каталог медиа"))?;
        }
        tokio::fs::write(&path, &bytes)
            .await
            .map_err(|_| ServiceError::internal("Не удалось сохранить изображение"))?;

        let record = ProductImageRecord {
            id: image_id,
            product_id,
            position,
            original_key,
            card_key: None,
            thumb_key: None,
            mime: mime.to_owned(),
            bytes: bytes.len() as i64,
            width: i32::try_from(width).unwrap_or(i32::MAX),
            height: i32::try_from(height).unwrap_or(i32::MAX),
            sha256: sha256(&bytes),
            created_at: chrono::Utc::now(),
        };
        if let Err(error) = repo::insert_product_image(&mut tx, &record).await {
            let _ = tokio::fs::remove_file(&path).await;
            return Err(error.into());
        }
        if let Err(error) = tx.commit().await {
            let _ = tokio::fs::remove_file(&path).await;
            return Err(error.into());
        }
        Ok(view_from_record(&record))
    }

    pub async fn delete_product_image(
        &self,
        principal: &Principal,
        product_id: Uuid,
        image_id: Uuid,
    ) -> Result<(), ServiceError> {
        self.require(principal, Permission::CatalogWrite)?;
        let mut tx = self.db.pool.begin().await?;
        let Some(record) = repo::delete_product_image(&mut tx, image_id).await? else {
            return Err(ServiceError::not_found("Изображение не найдено"));
        };
        if record.product_id != product_id {
            return Err(ServiceError::not_found("Изображение не найдено"));
        }
        tx.commit().await?;
        let _ = tokio::fs::remove_file(self.media_root.join(&record.original_key)).await;
        Ok(())
    }

    pub async fn reorder_product_images(
        &self,
        principal: &Principal,
        product_id: Uuid,
        input: ReorderImagesInput,
    ) -> Result<Vec<ProductImageView>, ServiceError> {
        self.require(principal, Permission::CatalogWrite)?;
        let mut tx = self.db.pool.begin().await?;
        if !repo::lock_product(&mut tx, product_id).await? {
            return Err(ServiceError::not_found("Товар не найден"));
        }
        let mut existing = repo::list_product_image_records(&mut tx, product_id).await?;
        if input.image_ids.len() != existing.len() {
            return Err(ServiceError::validation(
                "Нужно передать все изображения товара в новом порядке",
            ));
        }
        for id in &input.image_ids {
            if !existing.iter().any(|image| image.id == *id) {
                return Err(ServiceError::validation(
                    "Изображение не принадлежит товару",
                ));
            }
        }
        repo::set_product_image_positions(&mut tx, product_id, &input.image_ids).await?;
        tx.commit().await?;
        existing.sort_by_key(|image| {
            input
                .image_ids
                .iter()
                .position(|id| *id == image.id)
                .unwrap_or(usize::MAX)
        });
        let mut conn = self.db.pool.acquire().await?;
        Ok(repo::list_product_images(&mut conn, product_id).await?)
    }

    pub async fn get_product_image_file(
        &self,
        principal: &Principal,
        image_id: Uuid,
    ) -> Result<ImageFile, ServiceError> {
        self.require(principal, Permission::CatalogRead)?;
        let mut conn = self.db.pool.acquire().await?;
        let record = repo::get_product_image_record(&mut conn, image_id)
            .await?
            .ok_or_else(|| ServiceError::not_found("Изображение не найдено"))?;
        let bytes = tokio::fs::read(self.media_root.join(&record.original_key))
            .await
            .map_err(|_| ServiceError::not_found("Файл изображения не найден"))?;
        Ok(ImageFile {
            bytes,
            mime: record.mime,
            sha256: record.sha256,
        })
    }
}

fn view_from_record(record: &ProductImageRecord) -> ProductImageView {
    ProductImageView {
        id: record.id,
        product_id: record.product_id,
        position: record.position,
        mime: record.mime.clone(),
        bytes: record.bytes,
        width: record.width,
        height: record.height,
        created_at: record.created_at,
    }
}
