use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::error::ServiceError;

pub fn encode<T: Serialize>(value: &T) -> Result<String, ServiceError> {
    let json =
        serde_json::to_vec(value).map_err(|_| ServiceError::internal("Курсор не сериализован"))?;
    Ok(URL_SAFE_NO_PAD.encode(json))
}

pub fn decode<T: DeserializeOwned>(cursor: &str) -> Result<T, ServiceError> {
    let bytes = URL_SAFE_NO_PAD.decode(cursor).map_err(|_| {
        ServiceError::new(400, "invalid_cursor", "Неверный курсор", "Курсор повреждён")
    })?;
    serde_json::from_slice(&bytes).map_err(|_| {
        ServiceError::new(400, "invalid_cursor", "Неверный курсор", "Курсор повреждён")
    })
}
