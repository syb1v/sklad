pub mod auth;
pub mod catalog;
pub mod models;
pub mod orders;
pub mod stock;
pub mod transfers;

use anyhow::Context;
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;

pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("../../migrations");

#[derive(Clone)]
pub struct Db {
    pub pool: PgPool,
}

impl Db {
    pub async fn connect(database_url: &str, max_connections: u32) -> Result<Self, sqlx::Error> {
        let pool = PgPoolOptions::new()
            .max_connections(max_connections)
            .connect(database_url)
            .await?;
        Ok(Self { pool })
    }

    pub async fn migrate(owner_url: &str) -> anyhow::Result<()> {
        let pool = PgPoolOptions::new()
            .max_connections(2)
            .connect(owner_url)
            .await
            .context("подключение ролью-владельцем для миграций")?;
        MIGRATOR
            .run(&pool)
            .await
            .context("применение sqlx-миграций")?;
        pool.close().await;
        Ok(())
    }
}

pub fn constraint_name(error: &sqlx::Error) -> Option<&str> {
    match error {
        sqlx::Error::Database(db) => db.constraint(),
        _ => None,
    }
}

pub fn is_unique_violation(error: &sqlx::Error) -> bool {
    matches!(error, sqlx::Error::Database(db) if db.is_unique_violation())
}
