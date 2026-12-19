use axum::Json;
use axum::extract::{FromRequest, FromRequestParts, Query, Request};
use axum::http::Method;
use axum::http::header;
use axum::http::request::Parts;
use serde::de::DeserializeOwned;
use sklad_application::error::ServiceError;
use sklad_application::inputs::Principal;
use sklad_domain::Role;

use crate::AppState;
use crate::error::ApiError;

pub struct ApiJson<T>(pub T);

impl<S, T> FromRequest<S> for ApiJson<T>
where
    S: Send + Sync,
    T: DeserializeOwned,
{
    type Rejection = ApiError;

    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        match Json::<T>::from_request(req, state).await {
            Ok(Json(value)) => Ok(ApiJson(value)),
            Err(rejection) => Err(ApiError(ServiceError::validation(format!(
                "Некорректное тело запроса: {rejection}"
            )))),
        }
    }
}

pub struct ApiQuery<T>(pub T);

impl<S, T> FromRequestParts<S> for ApiQuery<T>
where
    S: Send + Sync,
    T: DeserializeOwned,
{
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        match Query::<T>::from_request_parts(parts, state).await {
            Ok(Query(value)) => Ok(ApiQuery(value)),
            Err(rejection) => Err(ApiError(ServiceError::validation(format!(
                "Некорректные параметры запроса: {rejection}"
            )))),
        }
    }
}

pub struct AuthUser(pub Principal);

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let bearer = parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.strip_prefix("Bearer "))
            .map(str::trim)
            .filter(|value| !value.is_empty());

        let cookie_token = cookie_value(&parts.headers, "sklad_session");
        if let Some(token) = bearer.filter(|token| token.starts_with("sklad_")) {
            let principal = state
                .service
                .authenticate_api_token(token)
                .await
                .map_err(ApiError)?;
            return Ok(AuthUser(principal));
        }
        let (token, via_cookie) = match (bearer, cookie_token) {
            (Some(token), _) => (token.to_owned(), false),
            (None, Some(token)) => (token, true),
            _ => {
                return Err(ApiError(ServiceError::unauthorized(
                    "Нужна активная сессия",
                )));
            }
        };

        let principal = state.service.authenticate(&token).await.map_err(ApiError)?;

        if via_cookie && mutating_method(&parts.method) {
            let csrf = parts
                .headers
                .get("x-csrf-token")
                .and_then(|value| value.to_str().ok())
                .unwrap_or_default();
            if csrf.is_empty() || !state.service.verify_csrf(&principal, csrf) {
                return Err(ApiError(ServiceError::new(
                    403,
                    "csrf_invalid",
                    "Неверный CSRF-токен",
                    "Обновите страницу и повторите действие",
                )));
            }
        }
        Ok(AuthUser(principal))
    }
}

pub fn parse_bearer(headers: &header::HeaderMap) -> Option<String> {
    headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

pub fn auth_role(principal: &Principal) -> Role {
    principal.role
}

fn mutating_method(method: &Method) -> bool {
    !matches!(*method, Method::GET | Method::HEAD | Method::OPTIONS)
}

fn cookie_value(headers: &header::HeaderMap, name: &str) -> Option<String> {
    for value in headers.get_all(header::COOKIE) {
        let Ok(text) = value.to_str() else {
            continue;
        };
        for part in text.split(';') {
            if let Some((key, value)) = part.trim().split_once('=')
                && key == name
                && !value.is_empty()
            {
                return Some(value.to_owned());
            }
        }
    }
    None
}
