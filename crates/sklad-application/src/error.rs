use std::fmt;

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct FieldError {
    pub field: String,
    pub message: String,
}

#[derive(Debug, Clone)]
pub struct ServiceError {
    pub status: u16,
    pub code: &'static str,
    pub title: &'static str,
    pub detail: String,
    pub errors: Vec<FieldError>,
}

impl ServiceError {
    pub fn new(
        status: u16,
        code: &'static str,
        title: &'static str,
        detail: impl Into<String>,
    ) -> Self {
        Self {
            status,
            code,
            title,
            detail: detail.into(),
            errors: Vec::new(),
        }
    }

    pub fn validation(detail: impl Into<String>) -> Self {
        Self::new(400, "validation_failed", "Ошибка проверки данных", detail)
    }

    pub fn field(field: impl Into<String>, message: impl Into<String>) -> Self {
        let field = field.into();
        let message = message.into();
        let mut error = Self::validation(format!("{field}: {message}"));
        error.errors.push(FieldError { field, message });
        error
    }

    pub fn unauthorized(detail: impl Into<String>) -> Self {
        Self::new(401, "unauthenticated", "Требуется вход", detail)
    }

    pub fn forbidden(detail: impl Into<String>) -> Self {
        Self::new(403, "forbidden", "Недостаточно прав", detail)
    }

    pub fn not_found(detail: impl Into<String>) -> Self {
        Self::new(404, "not_found", "Не найдено", detail)
    }

    pub fn conflict(code: &'static str, detail: impl Into<String>) -> Self {
        Self::new(409, code, "Конфликт", detail)
    }

    pub fn insufficient(detail: impl Into<String>) -> Self {
        Self::new(409, "insufficient_stock", "Недостаточно остатка", detail)
    }

    pub fn internal(detail: impl Into<String>) -> Self {
        Self::new(500, "internal_error", "Внутренняя ошибка", detail)
    }
}

impl fmt::Display for ServiceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.detail)
    }
}

impl std::error::Error for ServiceError {}

impl From<sqlx::Error> for ServiceError {
    fn from(error: sqlx::Error) -> Self {
        if let sqlx::Error::Database(db) = &error
            && let Some(constraint) = db.constraint()
        {
            match constraint {
                "stock_insufficient" => {
                    return ServiceError::insufficient("Недостаточно доступного остатка");
                }
                "stock_movement_invalid_locations" | "stock_movement_qty_mismatch" => {
                    return ServiceError::conflict(
                        "stock_conflict",
                        "Недопустимое движение остатка",
                    );
                }
                _ => {}
            }
        }
        tracing::error!(error = %error, "database error");
        ServiceError::internal("Ошибка базы данных")
    }
}
