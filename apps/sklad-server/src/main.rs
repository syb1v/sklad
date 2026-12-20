use std::env;

use anyhow::Context;
use sklad_api::{AppState, build_router};
use sklad_application::Service;
use sklad_postgres::Db;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv().ok();

    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info,sqlx=warn")),
        )
        .init();

    let database_url = env::var("DATABASE_URL").context("DATABASE_URL не задан")?;
    let bind_addr = env::var("BIND_ADDR").unwrap_or_else(|_| "0.0.0.0:8090".to_owned());
    let cookie_secure = env::var("COOKIE_SECURE")
        .map(|value| matches!(value.as_str(), "1" | "true" | "TRUE" | "yes"))
        .unwrap_or(false);

    if let Ok(owner_url) = env::var("MIGRATION_DATABASE_URL")
        && !owner_url.trim().is_empty()
    {
        Db::migrate(&owner_url).await?;
        tracing::info!("миграции применены");
        if env::var("MIGRATE_ONLY").is_ok_and(|value| matches!(value.as_str(), "1" | "true")) {
            return Ok(());
        }
    }

    let db = Db::connect(&database_url, 10)
        .await
        .context("подключение к PostgreSQL ролью приложения")?;
    let media_root = env::var("MEDIA_ROOT").unwrap_or_else(|_| "./data/media".to_owned());
    let service = Service::with_media_root(db, media_root);

    if let (Ok(login), Ok(password)) = (
        env::var("BOOTSTRAP_ADMIN_LOGIN"),
        env::var("BOOTSTRAP_ADMIN_PASSWORD"),
    ) {
        let created = service
            .bootstrap_admin(&login, &password)
            .await
            .map_err(|error| anyhow::anyhow!("bootstrap admin: {error}"))?;
        if created {
            tracing::info!(%login, "создан первый администратор");
        }
    }

    let version = env!("CARGO_PKG_VERSION");
    let state = AppState {
        service,
        version,
        cookie_secure,
    };
    let router = build_router(state);
    let listener = tokio::net::TcpListener::bind(&bind_addr)
        .await
        .with_context(|| format!("не удалось занять {bind_addr}"))?;
    tracing::info!(%bind_addr, version, "SKLAD API запущен");
    axum::serve(listener, router).await?;
    Ok(())
}
