use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use serde_json::{Value, json};
use sklad_api::{AppState, build_router};
use sklad_application::inputs::{
    CategoryInput, CreateUserInput, LoginInput, Principal, ProductCreateInput, ReceiptInput,
    ReceiptLineInput, RegisterCreateInput, WarehouseCreateInput,
};
use sklad_application::{Service, models::RegisterView};
use sklad_postgres::{Db, MIGRATOR};
use testcontainers::runners::AsyncRunner;
use testcontainers::{ContainerAsync, ImageExt};
use testcontainers_modules::postgres::Postgres;
use tower::ServiceExt;

struct Harness {
    _node: ContainerAsync<Postgres>,
    app: Router,
    service: Service,
    admin: Principal,
    register: RegisterView,
    product_id: uuid::Uuid,
}

async fn setup() -> Harness {
    let node = Postgres::default()
        .with_tag("17-alpine")
        .start()
        .await
        .expect("postgres");
    let port = node.get_host_port_ipv4(5432).await.expect("port");
    let owner_url = format!("postgres://postgres:postgres@127.0.0.1:{port}/postgres");
    let owner = Db::connect(&owner_url, 5).await.expect("owner");
    MIGRATOR.run(&owner.pool).await.expect("migrations");
    sqlx::query("CREATE ROLE sklad_app LOGIN PASSWORD 'sklad_app'")
        .execute(&owner.pool)
        .await
        .expect("role");
    sqlx::raw_sql(include_str!("../../../verification/grants.sql"))
        .execute(&owner.pool)
        .await
        .expect("grants");
    owner.pool.close().await;

    let app_url = format!("postgres://sklad_app:sklad_app@127.0.0.1:{port}/postgres");
    let db = Db::connect(&app_url, 10).await.expect("app db");
    let service = Service::new(db);
    service
        .bootstrap_admin("admin", "admin-pass-123")
        .await
        .expect("bootstrap");
    let login = service
        .login(LoginInput {
            login: "admin".into(),
            password: "admin-pass-123".into(),
        })
        .await
        .expect("login");
    let admin = service.authenticate(&login.token).await.expect("principal");

    let category = service
        .create_category(
            &admin,
            CategoryInput {
                attribute_fields: None,
                name: "Электроника".into(),
                attribute_schema: Some(json!({})),
            },
        )
        .await
        .expect("category");
    let warehouse = service
        .create_warehouse(
            &admin,
            WarehouseCreateInput {
                code: "MAIN".into(),
                name: "Основной склад".into(),
            },
        )
        .await
        .expect("warehouse");
    let register = service
        .create_register(
            &admin,
            RegisterCreateInput {
                warehouse_id: warehouse.id,
                name: "Касса 1".into(),
            },
        )
        .await
        .expect("register");

    let mut first_id = uuid::Uuid::nil();
    for (index, article) in ["API-001", "API-002", "API-003"].iter().enumerate() {
        let product = service
            .create_product(
                &admin,
                ProductCreateInput {
                    article: (*article).into(),
                    category_id: category.id,
                    brand_id: None,
                    name: Some(format!("Model {index}")),
                    model: format!("Model {index}"),
                    attributes: Some(json!({})),
                    purchase_price: "100.00".parse().unwrap(),
                    retail_price: "150.00".parse().unwrap(),
                    barcodes: Some(vec![format!("46000000000{index}7")]),
                },
            )
            .await
            .expect("product");
        if index == 0 {
            first_id = product.id;
        }
    }
    service
        .post_receipt(
            &admin,
            "api-receipt-1",
            ReceiptInput {
                warehouse_id: warehouse.id,
                lines: vec![ReceiptLineInput {
                    product_id: first_id,
                    qty: 5,
                    unit_price: "100.00".parse().unwrap(),
                }],
            },
        )
        .await
        .expect("receipt");

    let app = build_router(AppState {
        service: service.clone(),
        version: "0.1.0",
        cookie_secure: false,
    });
    Harness {
        _node: node,
        app,
        service,
        admin,
        register,
        product_id: first_id,
    }
}

async fn send(
    app: &Router,
    method: Method,
    uri: &str,
    cookie: Option<&str>,
    csrf: Option<&str>,
    idempotency: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, HeaderMap, Value) {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(cookie) = cookie {
        builder = builder.header(header::COOKIE, cookie);
    }
    if let Some(csrf) = csrf {
        builder = builder.header("x-csrf-token", csrf);
    }
    if let Some(key) = idempotency {
        builder = builder.header("idempotency-key", key);
    }
    let body = match body {
        Some(value) => {
            builder = builder.header(header::CONTENT_TYPE, "application/json");
            Body::from(value.to_string())
        }
        None => Body::empty(),
    };
    let response = app
        .clone()
        .oneshot(builder.body(body).expect("request"))
        .await
        .expect("response");
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = to_bytes(response.into_body(), 10 * 1024 * 1024)
        .await
        .expect("body");
    let value = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).expect("json body")
    };
    (status, headers, value)
}

fn cookie_from(headers: &HeaderMap) -> String {
    let set_cookie = headers
        .get(header::SET_COOKIE)
        .expect("set-cookie")
        .to_str()
        .expect("cookie text");
    assert!(set_cookie.contains("HttpOnly"));
    set_cookie
        .split(';')
        .next()
        .expect("cookie pair")
        .to_owned()
}

async fn login_http(app: &Router, login: &str, password: &str) -> (String, String, Value) {
    let (status, headers, body) = send(
        app,
        Method::POST,
        "/api/v1/auth/login",
        None,
        None,
        None,
        Some(json!({"login": login, "password": password})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "login failed: {body}");
    let cookie = cookie_from(&headers);
    let csrf = body["csrf_token"].as_str().expect("csrf").to_owned();
    (cookie, csrf, body)
}

#[tokio::test]
async fn api_auth_idempotency_pagination_and_roles() {
    let h = setup().await;
    let app = h.app.clone();

    let (status, _, _) = send(
        &app,
        Method::GET,
        "/api/v1/stock/balances",
        None,
        None,
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let (admin_cookie, admin_csrf, login_body) = login_http(&app, "admin", "admin-pass-123").await;
    assert!(
        login_body.get("token").is_none(),
        "web login must not expose bearer token"
    );
    let (status, _, me) = send(
        &app,
        Method::GET,
        "/api/v1/auth/me",
        Some(&admin_cookie),
        None,
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(me["login"], "admin");

    let barcode = format!("46000000000{}7", 0);
    let (status, _, lookup_plain) = send(
        &app,
        Method::GET,
        &format!("/api/v1/barcodes/{barcode}"),
        Some(&admin_cookie),
        None,
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "barcode lookup: {lookup_plain}");
    assert_eq!(lookup_plain["article"], "API-001");
    assert!(lookup_plain.get("available_qty").is_none());

    let (status, _, lookup_stock) = send(
        &app,
        Method::GET,
        &format!(
            "/api/v1/barcodes/{barcode}?warehouse_id={}",
            h.register.warehouse_id
        ),
        Some(&admin_cookie),
        None,
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "barcode stock: {lookup_stock}");
    assert_eq!(lookup_stock["available_qty"], 5);

    let (status, _, product_stock) = send(
        &app,
        Method::GET,
        &format!(
            "/api/v1/products/{}?warehouse_id={}",
            h.product_id, h.register.warehouse_id
        ),
        Some(&admin_cookie),
        None,
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "product stock: {product_stock}");
    assert_eq!(product_stock["available_qty"], 5);

    let unauth_me = send(
        &app,
        Method::POST,
        "/api/v1/warehouses",
        Some(&admin_cookie),
        None,
        None,
        Some(json!({"code": "NO-CSRF", "name": "Без CSRF"})),
    )
    .await;
    assert_eq!(unauth_me.0, StatusCode::FORBIDDEN);
    assert_eq!(unauth_me.2["code"], "csrf_invalid");

    let (status, _, page1) = send(
        &app,
        Method::GET,
        "/api/v1/products?limit=1",
        Some(&admin_cookie),
        None,
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(page1["items"].as_array().expect("items").len(), 1);
    let next_cursor = page1["next_cursor"].as_str().expect("next cursor");
    let (status, _, page2) = send(
        &app,
        Method::GET,
        &format!("/api/v1/products?limit=1&cursor={next_cursor}"),
        Some(&admin_cookie),
        None,
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let first_id = page1["items"][0]["id"].as_str().unwrap();
    let second_id = page2["items"][0]["id"].as_str().unwrap();
    assert_ne!(
        first_id, second_id,
        "keyset page must not repeat the first row"
    );

    let sale_body = json!({
        "register_id": h.register.id,
        "lines": [{"product_id": h.product_id, "qty": 2}]
    });
    let (status, _, sale1) = send(
        &app,
        Method::POST,
        "/api/v1/sales",
        Some(&admin_cookie),
        Some(&admin_csrf),
        Some("api-sale-1"),
        Some(sale_body.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "sale: {sale1}");
    assert_eq!(sale1["total"], "300.00");
    let sale_id = sale1["id"].clone();

    let (status, headers, sale2) = send(
        &app,
        Method::POST,
        "/api/v1/sales",
        Some(&admin_cookie),
        Some(&admin_csrf),
        Some("api-sale-1"),
        Some(sale_body),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(sale2["id"], sale_id);
    assert_eq!(
        headers
            .get("idempotency-replayed")
            .and_then(|value| value.to_str().ok()),
        Some("true")
    );

    h.service
        .create_user(
            &h.admin,
            CreateUserInput {
                login: "cashier".into(),
                password: "cashier-pass-123".into(),
                role: "cashier".into(),
            },
        )
        .await
        .expect("cashier");
    let (cashier_cookie, cashier_csrf, _) = login_http(&app, "cashier", "cashier-pass-123").await;
    let (status, _, products) = send(
        &app,
        Method::GET,
        "/api/v1/products?limit=10",
        Some(&cashier_cookie),
        None,
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    for product in products["items"].as_array().unwrap() {
        assert!(
            product.get("purchase_price").is_none(),
            "cashier must not receive purchase_price"
        );
    }
    let (status, _, err) = send(
        &app,
        Method::POST,
        "/api/v1/receipts",
        Some(&cashier_cookie),
        Some(&cashier_csrf),
        Some("cashier-receipt-1"),
        Some(json!({
            "warehouse_id": h.register.warehouse_id,
            "lines": [{"product_id": h.product_id, "qty": 1, "unit_price": "100.00"}]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(err["code"], "forbidden");

    // API token, search, orders and payment method over HTTP.
    let (status, _, token_body) = send(
        &app,
        Method::POST,
        "/api/v1/api-tokens",
        Some(&admin_cookie),
        Some(&admin_csrf),
        None,
        Some(json!({
            "name": "Test bot",
            "scopes": ["catalog:read", "orders:read", "orders:write"]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "token: {token_body}");
    let token = token_body["token"].as_str().expect("token").to_owned();

    let (status, _, found) = send_bearer(
        &app,
        Method::GET,
        "/api/v1/products/search?q=API-001",
        &token,
        None,
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "search: {found}");
    assert_eq!(found.as_array().unwrap().len(), 1);
    assert_eq!(found[0]["name"], "Model 0");
    assert!(found[0].get("purchase_price").is_none());

    let order_body = json!({
        "warehouse_id": h.register.warehouse_id,
        "external_ref": "TG-API-1",
        "comment": "test order",
        "lines": [{"product_id": h.product_id, "qty": 1}]
    });
    let (status, _, order) = send_bearer(
        &app,
        Method::POST,
        "/api/v1/orders",
        &token,
        None,
        Some("http-order-1"),
        Some(order_body.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "order: {order}");
    assert_eq!(order["status"], "reserved");
    let order_id = order["id"].as_str().unwrap().to_owned();
    let (status, headers, replay) = send_bearer(
        &app,
        Method::POST,
        "/api/v1/orders",
        &token,
        None,
        Some("http-order-1"),
        Some(order_body),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(replay["id"], order_id);
    assert_eq!(
        headers
            .get("idempotency-replayed")
            .and_then(|value| value.to_str().ok()),
        Some("true")
    );

    let (status, _, fulfilled) = send_bearer(
        &app,
        Method::POST,
        &format!("/api/v1/orders/{order_id}/fulfill"),
        &token,
        None,
        None,
        Some(json!({"payment_method": "crypto", "payment_note": "USDT"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "fulfill: {fulfilled}");
    assert_eq!(fulfilled["status"], "fulfilled");
    assert_eq!(fulfilled["payment_method"], "crypto");

    let (status, _, orders) = send_bearer(
        &app,
        Method::GET,
        "/api/v1/orders?limit=10",
        &token,
        None,
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(orders["items"].as_array().unwrap().len(), 1);
    assert_eq!(orders["items"][0]["status"], "fulfilled");
}

async fn send_bearer(
    app: &Router,
    method: Method,
    uri: &str,
    token: &str,
    csrf: Option<&str>,
    idempotency: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, HeaderMap, Value) {
    let mut builder = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::AUTHORIZATION, format!("Bearer {token}"));
    if let Some(csrf) = csrf {
        builder = builder.header("x-csrf-token", csrf);
    }
    if let Some(key) = idempotency {
        builder = builder.header("idempotency-key", key);
    }
    let body = match body {
        Some(value) => {
            builder = builder.header(header::CONTENT_TYPE, "application/json");
            Body::from(value.to_string())
        }
        None => Body::empty(),
    };
    let response = app
        .clone()
        .oneshot(builder.body(body).expect("request"))
        .await
        .expect("response");
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = to_bytes(response.into_body(), 10 * 1024 * 1024)
        .await
        .expect("body");
    let value = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).expect("json body")
    };
    (status, headers, value)
}
