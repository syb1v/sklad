use serde_json::json;
use sklad_application::inputs::{
    CategoryInput, CreateUserInput, LoginInput, Principal, ProductCreateInput, QtyLineInput,
    ReceiptInput, ReceiptLineInput, RegisterCreateInput, SaleInput, WarehouseCreateInput,
};
use sklad_application::{Service, models::ProductView, models::RegisterView};
use sklad_postgres::{Db, MIGRATOR};
use testcontainers::runners::AsyncRunner;
use testcontainers::{ContainerAsync, ImageExt};
use testcontainers_modules::postgres::Postgres;
use tokio::task::JoinSet;

struct Harness {
    _node: ContainerAsync<Postgres>,
    service: Service,
    app_pool: sqlx::PgPool,
    admin: Principal,
}

async fn setup() -> Harness {
    let node = Postgres::default()
        .with_tag("17-alpine")
        .start()
        .await
        .expect("postgres 17 container");
    let port = node.get_host_port_ipv4(5432).await.expect("postgres port");
    let owner_url = format!("postgres://postgres:postgres@127.0.0.1:{port}/postgres");
    let owner = Db::connect(&owner_url, 5).await.expect("owner connect");
    MIGRATOR.run(&owner.pool).await.expect("migrations");

    sqlx::query("CREATE ROLE sklad_app LOGIN PASSWORD 'sklad_app'")
        .execute(&owner.pool)
        .await
        .expect("create app role");
    sqlx::raw_sql(include_str!("../../../verification/grants.sql"))
        .execute(&owner.pool)
        .await
        .expect("grants");
    owner.pool.close().await;

    let app_url = format!("postgres://sklad_app:sklad_app@127.0.0.1:{port}/postgres");
    let app_db = Db::connect(&app_url, 10).await.expect("app connect");
    let service = Service::new(app_db.clone());

    assert!(
        service
            .bootstrap_admin("admin", "admin-pass-123")
            .await
            .expect("bootstrap"),
        "admin should be created"
    );
    let login = service
        .login(LoginInput {
            login: "admin".into(),
            password: "admin-pass-123".into(),
        })
        .await
        .expect("login");
    let admin = service
        .authenticate(&login.token)
        .await
        .expect("authenticate");
    let app_pool = app_db.pool;
    Harness {
        _node: node,
        service,
        app_pool,
        admin,
    }
}

async fn seed_product(
    service: &Service,
    admin: &Principal,
    article: &str,
    barcode: &str,
    initial_qty: i64,
) -> (ProductView, RegisterView) {
    let category = service
        .create_category(
            admin,
            CategoryInput {
                attribute_fields: None,
                name: format!("Категория {article}"),
                attribute_schema: Some(json!({
                    "type": "object",
                    "properties": {"color": {"type": "string"}},
                    "additionalProperties": false
                })),
            },
        )
        .await
        .expect("category");
    let warehouse = service
        .create_warehouse(
            admin,
            WarehouseCreateInput {
                code: format!("W-{article}"),
                name: "Основной склад".into(),
            },
        )
        .await
        .expect("warehouse");
    let register = service
        .create_register(
            admin,
            RegisterCreateInput {
                warehouse_id: warehouse.id,
                name: "Касса 1".into(),
            },
        )
        .await
        .expect("register");
    let product = service
        .create_product(
            admin,
            ProductCreateInput {
                article: article.into(),
                category_id: category.id,
                brand_id: None,
                name: Some("Model X".into()),
                model: "Model X".into(),
                attributes: Some(json!({"color": "black"})),
                purchase_price: "100.00".parse().unwrap(),
                retail_price: "150.00".parse().unwrap(),
                barcodes: Some(vec![barcode.into()]),
            },
        )
        .await
        .expect("product");
    if initial_qty > 0 {
        service
            .post_receipt(
                admin,
                &format!("receipt-{article}"),
                ReceiptInput {
                    warehouse_id: warehouse.id,
                    lines: vec![ReceiptLineInput {
                        product_id: product.id,
                        qty: initial_qty,
                        unit_price: "100.00".parse().unwrap(),
                    }],
                },
            )
            .await
            .expect("receipt");
    }
    (product, register)
}

#[tokio::test]
async fn last_unit_race_and_restricted_role() {
    let h = setup().await;
    let (product, register) =
        seed_product(&h.service, &h.admin, "RACE-1", "4600000000017", 5).await;

    let mut tasks = JoinSet::new();
    for index in 0..20 {
        let service = h.service.clone();
        let admin = h.admin.clone();
        tasks.spawn(async move {
            service
                .post_sale(
                    &admin,
                    &format!("race-sale-{index}"),
                    SaleInput {
                        register_id: None,
                        warehouse_id: Some(register.warehouse_id),
                        payment_method: Some("cash".into()),
                        payment_note: None,
                        lines: vec![QtyLineInput {
                            product_id: product.id,
                            qty: 1,
                        }],
                    },
                )
                .await
        });
    }

    let mut successes = 0;
    let mut insufficient = 0;
    while let Some(result) = tasks.join_next().await {
        match result.expect("task join") {
            Ok(_) => successes += 1,
            Err(error) if error.code == "insufficient_stock" => insufficient += 1,
            Err(error) => panic!("unexpected sale error: {error:?}"),
        }
    }
    assert_eq!(successes, 5, "expected exactly M successes");
    assert_eq!(insufficient, 15, "expected N-M insufficient errors");

    let available: i64 =
        sqlx::query_scalar("SELECT available_qty FROM stock_by_warehouse WHERE product_id = $1")
            .bind(product.id)
            .fetch_one(&h.app_pool)
            .await
            .expect("balance");
    assert_eq!(available, 0);
    let sale_docs: i64 =
        sqlx::query_scalar("SELECT count(*) FROM stock_documents WHERE kind = 'sale'")
            .fetch_one(&h.app_pool)
            .await
            .expect("sale count");
    assert_eq!(sale_docs, 5);
    let negative: i64 = sqlx::query_scalar("SELECT count(*) FROM stock_balances WHERE qty < 0")
        .fetch_one(&h.app_pool)
        .await
        .expect("negative count");
    assert_eq!(negative, 0);

    let direct = sqlx::query("UPDATE stock_balances SET qty = 999")
        .execute(&h.app_pool)
        .await;
    assert!(
        matches!(direct, Err(sqlx::Error::Database(ref db)) if db.code().as_deref() == Some("42501")),
        "runtime role must not update balances directly: {direct:?}"
    );
}

#[tokio::test]
async fn idempotency_permissions_and_money() {
    let h = setup().await;
    let (product, register) =
        seed_product(&h.service, &h.admin, "IDEM-1", "4600000000024", 10).await;

    let first = h
        .service
        .post_sale(
            &h.admin,
            "idem-sale-1",
            SaleInput {
                register_id: None,
                warehouse_id: Some(register.warehouse_id),
                payment_method: Some("cash".into()),
                payment_note: None,
                lines: vec![QtyLineInput {
                    product_id: product.id,
                    qty: 2,
                }],
            },
        )
        .await
        .expect("first sale");
    assert!(!first.replayed);
    assert_eq!(first.document.total.to_string(), "300.00");

    let replay = h
        .service
        .post_sale(
            &h.admin,
            "idem-sale-1",
            SaleInput {
                register_id: None,
                warehouse_id: Some(register.warehouse_id),
                payment_method: Some("cash".into()),
                payment_note: None,
                lines: vec![QtyLineInput {
                    product_id: product.id,
                    qty: 2,
                }],
            },
        )
        .await
        .expect("replay");
    assert!(replay.replayed);
    assert_eq!(replay.document.id, first.document.id);

    let reuse = h
        .service
        .post_sale(
            &h.admin,
            "idem-sale-1",
            SaleInput {
                register_id: None,
                warehouse_id: Some(register.warehouse_id),
                payment_method: Some("cash".into()),
                payment_note: None,
                lines: vec![QtyLineInput {
                    product_id: product.id,
                    qty: 1,
                }],
            },
        )
        .await
        .expect_err("same key with different body");
    assert_eq!(reuse.code, "idempotency_key_reused");

    let available: i64 =
        sqlx::query_scalar("SELECT available_qty FROM stock_by_warehouse WHERE product_id = $1")
            .bind(product.id)
            .fetch_one(&h.app_pool)
            .await
            .expect("balance");
    assert_eq!(available, 8, "replay must not decrement stock twice");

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
        .expect("create cashier");
    let cashier_login = h
        .service
        .login(LoginInput {
            login: "cashier".into(),
            password: "cashier-pass-123".into(),
        })
        .await
        .expect("cashier login");
    let cashier = h
        .service
        .authenticate(&cashier_login.token)
        .await
        .expect("cashier auth");

    let cashier_product = h
        .service
        .get_product(&cashier, product.id)
        .await
        .expect("cashier product");
    assert!(cashier_product.purchase_price.is_none());
    let forbidden = h
        .service
        .post_receipt(
            &cashier,
            "cashier-receipt",
            ReceiptInput {
                warehouse_id: register.warehouse_id,
                lines: vec![ReceiptLineInput {
                    product_id: product.id,
                    qty: 1,
                    unit_price: "100.00".parse().unwrap(),
                }],
            },
        )
        .await
        .expect_err("cashier must not create receipts");
    assert_eq!(forbidden.code, "forbidden");
}
