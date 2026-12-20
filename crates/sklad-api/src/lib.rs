pub mod error;
pub mod extract;
pub mod handlers;
#[cfg(feature = "embed-ui")]
pub mod ui;

use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::routing::{delete, get, patch, post};
use sklad_application::Service;
use tower_http::cors::{Any, CorsLayer};
use tower_http::request_id::{MakeRequestUuid, PropagateRequestIdLayer, SetRequestIdLayer};
use tower_http::trace::TraceLayer;

#[derive(Clone)]
pub struct AppState {
    pub service: Service,
    pub version: &'static str,
    pub cookie_secure: bool,
}

pub fn build_router(state: AppState) -> Router {
    let router = Router::new()
        .route("/api/v1/health", get(handlers::health))
        .route("/api/v1/auth/login", post(handlers::login))
        .route("/api/v1/auth/logout", post(handlers::logout))
        .route("/api/v1/auth/me", get(handlers::me))
        .route(
            "/api/v1/users",
            get(handlers::list_users).post(handlers::create_user),
        )
        .route("/api/v1/users/{id}", patch(handlers::update_user))
        .route(
            "/api/v1/categories",
            get(handlers::list_categories).post(handlers::create_category),
        )
        .route(
            "/api/v1/categories/{id}",
            patch(handlers::update_category).delete(handlers::delete_category),
        )
        .route(
            "/api/v1/brands",
            get(handlers::list_brands).post(handlers::create_brand),
        )
        .route(
            "/api/v1/brands/{id}",
            patch(handlers::update_brand).delete(handlers::delete_brand),
        )
        .route(
            "/api/v1/products",
            get(handlers::list_products).post(handlers::create_product),
        )
        .route("/api/v1/products/search", get(handlers::search_products))
        .route(
            "/api/v1/products/{id}/images",
            get(handlers::list_product_images).post(handlers::upload_product_image),
        )
        .route(
            "/api/v1/products/{id}/images/order",
            patch(handlers::reorder_product_images),
        )
        .route(
            "/api/v1/products/{id}/images/{image_id}",
            delete(handlers::delete_product_image),
        )
        .route(
            "/api/v1/product-images/{image_id}",
            get(handlers::get_product_image),
        )
        .route(
            "/api/v1/products/{id}",
            get(handlers::get_product)
                .patch(handlers::update_product)
                .delete(handlers::delete_product),
        )
        .route(
            "/api/v1/products/{id}/barcodes",
            post(handlers::add_barcode),
        )
        .route(
            "/api/v1/products/{id}/barcodes/{barcode}",
            delete(handlers::delete_barcode),
        )
        .route("/api/v1/barcodes/{barcode}", get(handlers::lookup_barcode))
        .route(
            "/api/v1/warehouses",
            get(handlers::list_warehouses).post(handlers::create_warehouse),
        )
        .route("/api/v1/warehouses/{id}", patch(handlers::update_warehouse))
        .route(
            "/api/v1/registers",
            get(handlers::list_registers).post(handlers::create_register),
        )
        .route("/api/v1/stock/balances", get(handlers::list_stock_balances))
        .route("/api/v1/stock/movements", get(handlers::list_movements))
        .route(
            "/api/v1/receipts",
            get(handlers::list_receipts).post(handlers::post_receipt),
        )
        .route("/api/v1/receipts/{id}", get(handlers::get_receipt))
        .route(
            "/api/v1/writeoffs",
            get(handlers::list_writeoffs).post(handlers::post_writeoff),
        )
        .route("/api/v1/writeoffs/{id}", get(handlers::get_writeoff))
        .route(
            "/api/v1/transfers",
            get(handlers::list_transfers).post(handlers::create_transfer),
        )
        .route("/api/v1/transfers/{id}", get(handlers::get_transfer))
        .route(
            "/api/v1/sales",
            get(handlers::list_sales).post(handlers::post_sale),
        )
        .route("/api/v1/sales/{id}", get(handlers::get_sale))
        .route(
            "/api/v1/api-tokens",
            get(handlers::list_api_tokens).post(handlers::create_api_token),
        )
        .route(
            "/api/v1/api-tokens/{id}",
            delete(handlers::revoke_api_token),
        )
        .route(
            "/api/v1/orders",
            get(handlers::list_orders).post(handlers::create_order),
        )
        .route("/api/v1/orders/{id}", get(handlers::get_order))
        .route("/api/v1/orders/{id}/cancel", post(handlers::cancel_order))
        .route("/api/v1/orders/{id}/fulfill", post(handlers::fulfill_order))
        .route("/api/v1/offline/sync", post(handlers::offline_sync))
        .layer(
            CorsLayer::new()
                .allow_origin(Any)
                .allow_methods(Any)
                .allow_headers(Any),
        )
        .layer(DefaultBodyLimit::max(12 * 1024 * 1024))
        .layer(SetRequestIdLayer::x_request_id(MakeRequestUuid))
        .layer(PropagateRequestIdLayer::x_request_id())
        .layer(TraceLayer::new_for_http())
        .with_state(state);
    #[cfg(feature = "embed-ui")]
    {
        router.fallback(ui::serve)
    }
    #[cfg(not(feature = "embed-ui"))]
    {
        router
    }
}
