use chrono::{DateTime, Utc};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::models::{SessionUser, UserView};

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct UserRecord {
    pub id: Uuid,
    pub login: String,
    pub password_hash: String,
    pub role: String,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub row_version: i64,
}

impl UserRecord {
    pub fn view(&self) -> UserView {
        UserView {
            id: self.id,
            login: self.login.clone(),
            role: self.role.clone(),
            is_active: self.is_active,
            created_at: self.created_at,
            row_version: self.row_version,
        }
    }
}

pub async fn count_users(conn: &mut PgConnection) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("SELECT count(*) FROM users")
        .fetch_one(conn)
        .await
}

pub async fn count_active_admins(conn: &mut PgConnection) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("SELECT count(*) FROM users WHERE role = 'admin' AND is_active")
        .fetch_one(conn)
        .await
}

pub async fn find_user_by_login(
    conn: &mut PgConnection,
    login: &str,
) -> Result<Option<UserRecord>, sqlx::Error> {
    sqlx::query_as::<_, UserRecord>(
        "SELECT id, login, password_hash, role, is_active, created_at, row_version
         FROM users WHERE lower(login) = lower($1)",
    )
    .bind(login)
    .fetch_optional(conn)
    .await
}

pub async fn find_user_by_id(
    conn: &mut PgConnection,
    id: Uuid,
) -> Result<Option<UserRecord>, sqlx::Error> {
    sqlx::query_as::<_, UserRecord>(
        "SELECT id, login, password_hash, role, is_active, created_at, row_version
         FROM users WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(conn)
    .await
}

pub async fn list_users(conn: &mut PgConnection) -> Result<Vec<UserView>, sqlx::Error> {
    let rows = sqlx::query_as::<_, UserRecord>(
        "SELECT id, login, password_hash, role, is_active, created_at, row_version
         FROM users ORDER BY login",
    )
    .fetch_all(conn)
    .await?;
    Ok(rows.iter().map(UserRecord::view).collect())
}

pub async fn insert_user(
    conn: &mut PgConnection,
    id: Uuid,
    login: &str,
    password_hash: &str,
    role: &str,
) -> Result<UserRecord, sqlx::Error> {
    sqlx::query_as::<_, UserRecord>(
        "INSERT INTO users (id, login, password_hash, role)
         VALUES ($1, $2, $3, $4)
         RETURNING id, login, password_hash, role, is_active, created_at, row_version",
    )
    .bind(id)
    .bind(login)
    .bind(password_hash)
    .bind(role)
    .fetch_one(conn)
    .await
}

pub async fn update_user(
    conn: &mut PgConnection,
    id: Uuid,
    role: Option<&str>,
    is_active: Option<bool>,
) -> Result<Option<UserRecord>, sqlx::Error> {
    sqlx::query_as::<_, UserRecord>(
        "UPDATE users
         SET role = COALESCE($2, role),
             is_active = COALESCE($3, is_active),
             row_version = row_version + 1,
             updated_at = now()
         WHERE id = $1
         RETURNING id, login, password_hash, role, is_active, created_at, row_version",
    )
    .bind(id)
    .bind(role)
    .bind(is_active)
    .fetch_optional(conn)
    .await
}

pub async fn insert_session(
    conn: &mut PgConnection,
    id: Uuid,
    user_id: Uuid,
    token_hash: &[u8],
    csrf_hash: &[u8],
    expires_at: DateTime<Utc>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO user_sessions (id, user_id, token_hash, csrf_hash, expires_at)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(id)
    .bind(user_id)
    .bind(token_hash)
    .bind(csrf_hash)
    .bind(expires_at)
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn find_session_by_token_hash(
    conn: &mut PgConnection,
    token_hash: &[u8],
) -> Result<Option<SessionUser>, sqlx::Error> {
    let row = sqlx::query_as::<
        _,
        (
            Uuid,
            Uuid,
            String,
            String,
            bool,
            Vec<u8>,
            DateTime<Utc>,
            Option<DateTime<Utc>>,
        ),
    >(
        "SELECT s.id, u.id, u.login, u.role, u.is_active, s.csrf_hash, s.expires_at, s.revoked_at
         FROM user_sessions s
         JOIN users u ON u.id = s.user_id
         WHERE s.token_hash = $1",
    )
    .bind(token_hash)
    .fetch_optional(conn)
    .await?;

    Ok(row.map(|r| SessionUser {
        session_id: r.0,
        user_id: r.1,
        login: r.2,
        role: r.3,
        is_active: r.4,
        csrf_hash: r.5,
        expires_at: r.6,
        revoked_at: r.7,
    }))
}

pub async fn revoke_session(conn: &mut PgConnection, session_id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE user_sessions SET revoked_at = now() WHERE id = $1 AND revoked_at IS NULL")
        .bind(session_id)
        .execute(conn)
        .await?;
    Ok(())
}

pub async fn revoke_user_sessions(
    conn: &mut PgConnection,
    user_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE user_sessions SET revoked_at = now()
         WHERE user_id = $1 AND revoked_at IS NULL",
    )
    .bind(user_id)
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn touch_session(conn: &mut PgConnection, session_id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE user_sessions SET last_seen_at = now() WHERE id = $1")
        .bind(session_id)
        .execute(conn)
        .await?;
    Ok(())
}
