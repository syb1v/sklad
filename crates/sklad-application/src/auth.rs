use chrono::Duration;
use sklad_domain::Permission;
use sklad_postgres::auth as repo;
use sklad_postgres::is_unique_violation;
use sklad_postgres::models::UserView;
use uuid::Uuid;

use crate::error::ServiceError;
use crate::inputs::{CreateUserInput, LoginInput, LoginResult, Principal, UpdateUserInput};
use crate::{
    Service, hash_password, new_id, now, parse_role, random_secret, sha256, verify_password,
};

impl Service {
    /// Creates the first administrator only when the users table is empty.
    pub async fn bootstrap_admin(&self, login: &str, password: &str) -> Result<bool, ServiceError> {
        let login = login.trim();
        validate_login(login)?;
        validate_password(password)?;
        let mut conn = self.db.pool.acquire().await?;
        if repo::count_users(&mut conn).await? > 0 {
            return Ok(false);
        }
        let password_hash = hash_password(password)?;
        repo::insert_user(&mut conn, new_id(), login, &password_hash, "admin").await?;
        Ok(true)
    }

    pub async fn login(&self, input: LoginInput) -> Result<LoginResult, ServiceError> {
        let login = input.login.trim();
        if login.is_empty() || input.password.is_empty() {
            return Err(ServiceError::unauthorized("Неверный логин или пароль"));
        }

        let mut conn = self.db.pool.acquire().await?;
        let Some(user) = repo::find_user_by_login(&mut conn, login).await? else {
            return Err(ServiceError::unauthorized("Неверный логин или пароль"));
        };
        if !user.is_active || !verify_password(&user.password_hash, &input.password) {
            return Err(ServiceError::unauthorized("Неверный логин или пароль"));
        }

        let token = random_secret();
        let csrf_token = random_secret();
        let expires_at = now() + Duration::days(7);
        repo::insert_session(
            &mut conn,
            new_id(),
            user.id,
            &sha256(token.as_bytes()),
            &sha256(csrf_token.as_bytes()),
            expires_at,
        )
        .await?;

        Ok(LoginResult {
            user: user.view(),
            token,
            csrf_token,
            expires_at,
        })
    }

    pub async fn authenticate(&self, token: &str) -> Result<Principal, ServiceError> {
        if token.is_empty() {
            return Err(ServiceError::unauthorized("Сессия отсутствует"));
        }
        let mut conn = self.db.pool.acquire().await?;
        let Some(session) =
            repo::find_session_by_token_hash(&mut conn, &sha256(token.as_bytes())).await?
        else {
            return Err(ServiceError::unauthorized("Сессия недействительна"));
        };
        if !session.is_active || session.revoked_at.is_some() || session.expires_at <= now() {
            return Err(ServiceError::unauthorized("Сессия истекла или отозвана"));
        }
        repo::touch_session(&mut conn, session.session_id).await?;
        Ok(Principal {
            user_id: session.user_id,
            login: session.login,
            role: parse_role(&session.role)?,
            session_id: session.session_id,
            csrf_hash: session.csrf_hash,
            api_token_id: None,
            api_scopes: Vec::new(),
            offline_device_id: None,
        })
    }

    pub async fn authenticate_api_token(&self, token: &str) -> Result<Principal, ServiceError> {
        if token.is_empty() {
            return Err(ServiceError::unauthorized("API-токен отсутствует"));
        }
        let mut conn = self.db.pool.acquire().await?;
        let Some(auth) =
            sklad_postgres::orders::find_api_token_by_hash(&mut conn, &sha256(token.as_bytes()))
                .await?
        else {
            return Err(ServiceError::unauthorized(
                "API-токен недействителен или отозван",
            ));
        };
        if !auth.is_active {
            return Err(ServiceError::unauthorized("Владелец API-токена отключён"));
        }
        sklad_postgres::orders::touch_api_token(&mut conn, auth.token_id).await?;
        Ok(Principal {
            user_id: auth.created_by_user_id,
            login: auth.login,
            role: parse_role(&auth.role)?,
            session_id: Uuid::nil(),
            csrf_hash: Vec::new(),
            api_token_id: Some(auth.token_id),
            api_scopes: auth.scopes,
            offline_device_id: None,
        })
    }

    pub async fn logout(&self, principal: &Principal) -> Result<(), ServiceError> {
        let mut conn = self.db.pool.acquire().await?;
        repo::revoke_session(&mut conn, principal.session_id).await?;
        Ok(())
    }

    pub async fn list_users(&self, principal: &Principal) -> Result<Vec<UserView>, ServiceError> {
        self.require(principal, Permission::UsersManage)?;
        let mut conn = self.db.pool.acquire().await?;
        Ok(repo::list_users(&mut conn).await?)
    }

    pub async fn create_user(
        &self,
        principal: &Principal,
        input: CreateUserInput,
    ) -> Result<UserView, ServiceError> {
        self.require(principal, Permission::UsersManage)?;
        let login = input.login.trim();
        validate_login(login)?;
        validate_password(&input.password)?;
        let role = parse_role(&input.role)?;
        let password_hash = hash_password(&input.password)?;

        let mut conn = self.db.pool.acquire().await?;
        match repo::insert_user(&mut conn, new_id(), login, &password_hash, role.as_str()).await {
            Ok(user) => Ok(user.view()),
            Err(error) if is_unique_violation(&error) => Err(ServiceError::conflict(
                "login_exists",
                "Пользователь с таким логином уже существует",
            )),
            Err(error) => Err(error.into()),
        }
    }

    pub async fn update_user(
        &self,
        principal: &Principal,
        user_id: Uuid,
        input: UpdateUserInput,
    ) -> Result<UserView, ServiceError> {
        self.require(principal, Permission::UsersManage)?;
        if input.role.is_none() && input.is_active.is_none() {
            return Err(ServiceError::validation(
                "Нужно изменить роль или активность",
            ));
        }
        let new_role = match input.role.as_deref() {
            Some(value) => Some(parse_role(value)?),
            None => None,
        };

        let mut tx = self.db.pool.begin().await?;
        let Some(target) = repo::find_user_by_id(&mut tx, user_id).await? else {
            return Err(ServiceError::not_found("Пользователь не найден"));
        };
        let loses_admin = target.role == "admin"
            && target.is_active
            && (input.is_active == Some(false)
                || new_role.is_some_and(|role| role.as_str() != "admin"));
        if loses_admin && repo::count_active_admins(&mut tx).await? <= 1 {
            return Err(ServiceError::conflict(
                "last_admin",
                "Нельзя отключить или понизить последнего активного администратора",
            ));
        }

        let updated = repo::update_user(
            &mut tx,
            user_id,
            new_role.map(|role| role.as_str()),
            input.is_active,
        )
        .await?
        .ok_or_else(|| ServiceError::not_found("Пользователь не найден"))?;

        if input.is_active == Some(false) {
            repo::revoke_user_sessions(&mut tx, user_id).await?;
        }
        tx.commit().await?;
        Ok(updated.view())
    }
}

fn validate_login(login: &str) -> Result<(), ServiceError> {
    if !(2..=64).contains(&login.chars().count()) {
        return Err(ServiceError::field(
            "login",
            "логин должен содержать от 2 до 64 символов",
        ));
    }
    if login.chars().any(char::is_whitespace) {
        return Err(ServiceError::field(
            "login",
            "логин не должен содержать пробелы",
        ));
    }
    Ok(())
}

fn validate_password(password: &str) -> Result<(), ServiceError> {
    if !(8..=128).contains(&password.chars().count()) {
        return Err(ServiceError::field(
            "password",
            "пароль должен содержать от 8 до 128 символов",
        ));
    }
    Ok(())
}
