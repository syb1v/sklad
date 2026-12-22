use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde_json::json;
use sklad_application::inputs::{
    CategoryInput, CreateApiTokenInput, CreateOrderInput, CreateUserInput, FulfillOrderInput,
    LoginInput, Principal, ProductCreateInput, QtyLineInput, ReceiptInput, ReceiptLineInput,
    ReorderImagesInput, TransferInput, WarehouseCreateInput,
};
use sklad_application::{Service, models::ProductView};
use sklad_postgres::{Db, MIGRATOR};
use testcontainers::runners::AsyncRunner;
use testcontainers::{ContainerAsync, ImageExt};
use testcontainers_modules::postgres::Postgres;
use uuid::Uuid;

struct Harness {
    _node: ContainerAsync<Postgres>,
    service: Service,
    admin: Principal,
    product: ProductView,
    warehouse_id: Uuid,
    media_dir: std::path::PathBuf,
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
    let media_dir = std::env::temp_dir().join(format!("sklad-media-test-{}", Uuid::new_v4()));
    let service = Service::with_media_root(db, &media_dir);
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
    service
        .create_user(
            &admin,
            CreateUserInput {
                login: "cashier".into(),
                password: "cashier-pass-123".into(),
                role: "cashier".into(),
            },
        )
        .await
        .expect("cashier");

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
    let product = service
        .create_product(
            &admin,
            ProductCreateInput {
                article: "PHONE-1".into(),
                category_id: category.id,
                brand_id: None,
                name: Some("Смартфон Alpha".into()),
                model: "Alpha 128".into(),
                attributes: Some(json!({})),
                purchase_price: "500.00".parse().unwrap(),
                retail_price: "700.00".parse().unwrap(),
                barcodes: Some(vec!["4600000000099".into()]),
            },
        )
        .await
        .expect("product");
    service
        .post_receipt(
            &admin,
            "orders-test-receipt",
            ReceiptInput {
                warehouse_id: warehouse.id,
                lines: vec![ReceiptLineInput {
                    product_id: product.id,
                    qty: 5,
                    unit_price: "500.00".parse().unwrap(),
                }],
            },
        )
        .await
        .expect("receipt");
    Harness {
        _node: node,
        service,
        admin,
        product,
        warehouse_id: warehouse.id,
        media_dir,
    }
}

async fn balance(service: &Service, admin: &Principal, product_id: Uuid) -> (i64, i64, i64, i64) {
    let page = service
        .list_stock_balances(admin, None, None, Some(50))
        .await
        .expect("balances");
    let item = page
        .items
        .into_iter()
        .find(|item| item.product_id == product_id)
        .expect("balance row");
    (
        item.on_hand_qty,
        item.available_qty,
        item.order_qty,
        item.register_qty,
    )
}

#[tokio::test]
async fn orders_reserve_fulfill_cancel_and_scopes() {
    let h = setup().await;
    let token = h
        .service
        .create_api_token(
            &h.admin,
            CreateApiTokenInput {
                name: "Bot".into(),
                scopes: vec![
                    "catalog:read".into(),
                    "orders:read".into(),
                    "orders:write".into(),
                ],
            },
        )
        .await
        .expect("token");
    assert!(token.token.starts_with("sklad_"));
    let api = h
        .service
        .authenticate_api_token(&token.token)
        .await
        .expect("api principal");

    let found = h
        .service
        .search_products(&api, "Alpha", Some(h.warehouse_id), Some(5))
        .await
        .expect("search");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].product.id, h.product.id);
    assert_eq!(found[0].available_qty, Some(5));

    let order_input = || CreateOrderInput {
        warehouse_id: h.warehouse_id,
        external_ref: Some("TG-1".into()),
        comment: Some("meeting".into()),
        payment_method: None,
        payment_note: None,
        lines: vec![QtyLineInput {
            product_id: h.product.id,
            qty: 2,
        }],
    };
    let first = h
        .service
        .create_order(&api, "order-1", order_input())
        .await
        .expect("order");
    assert!(!first.replayed);
    assert_eq!(first.order.status, "reserved");
    assert_eq!(first.order.total.to_string(), "1400.00");
    assert_eq!(
        balance(&h.service, &h.admin, h.product.id).await,
        (5, 3, 2, 0)
    );

    let replay = h
        .service
        .create_order(&api, "order-1", order_input())
        .await
        .expect("replay");
    assert!(replay.replayed);
    assert_eq!(replay.order.id, first.order.id);

    let mut changed = order_input();
    changed.lines[0].qty = 1;
    let reused = h
        .service
        .create_order(&api, "order-1", changed)
        .await
        .expect_err("reuse key");
    assert_eq!(reused.code, "idempotency_key_reused");

    let too_many = h
        .service
        .create_order(
            &api,
            "order-too-many",
            CreateOrderInput {
                external_ref: None,
                lines: vec![QtyLineInput {
                    product_id: h.product.id,
                    qty: 4,
                }],
                ..order_input()
            },
        )
        .await
        .expect_err("insufficient reservation");
    assert_eq!(too_many.code, "insufficient_stock");
    assert_eq!(
        balance(&h.service, &h.admin, h.product.id).await,
        (5, 3, 2, 0)
    );

    let fulfilled = h
        .service
        .fulfill_order(
            &api,
            first.order.id,
            FulfillOrderInput {
                payment_method: "crypto".into(),
                payment_note: Some("USDT".into()),
            },
        )
        .await
        .expect("fulfill");
    assert_eq!(fulfilled.order.status, "fulfilled");
    assert_eq!(fulfilled.order.payment_method.as_deref(), Some("crypto"));
    assert_eq!(
        balance(&h.service, &h.admin, h.product.id).await,
        (3, 3, 0, 0)
    );

    let second = h
        .service
        .create_order(
            &api,
            "order-2",
            CreateOrderInput {
                external_ref: None,
                ..order_input()
            },
        )
        .await
        .expect("second order");
    assert_eq!(
        balance(&h.service, &h.admin, h.product.id).await,
        (3, 1, 2, 0)
    );
    let cancelled = h
        .service
        .cancel_order(&api, second.order.id)
        .await
        .expect("cancel");
    assert_eq!(cancelled.order.status, "cancelled");
    assert_eq!(
        balance(&h.service, &h.admin, h.product.id).await,
        (3, 3, 0, 0)
    );

    let catalog_only = h
        .service
        .create_api_token(
            &h.admin,
            CreateApiTokenInput {
                name: "Catalog only".into(),
                scopes: vec!["catalog:read".into()],
            },
        )
        .await
        .expect("catalog token");
    let read_api = h
        .service
        .authenticate_api_token(&catalog_only.token)
        .await
        .expect("read api");
    let denied = h
        .service
        .create_order(&read_api, "denied-order", order_input())
        .await
        .expect_err("scope must deny orders");
    assert_eq!(denied.code, "forbidden");
}

#[tokio::test]
async fn product_images_limit_reorder_fetch_and_delete() {
    let h = setup().await;
    let png = STANDARD
        .decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=")
        .expect("png bytes");

    let mut ids = Vec::new();
    for index in 0..10 {
        let image = h
            .service
            .upload_product_image(&h.admin, h.product.id, png.clone(), None)
            .await
            .unwrap_or_else(|error| panic!("upload {index}: {error:?}"));
        assert_eq!(image.position, index + 1);
        ids.push(image.id);
    }
    let limit = h
        .service
        .upload_product_image(&h.admin, h.product.id, png.clone(), None)
        .await
        .expect_err("11th image must fail");
    assert_eq!(limit.code, "image_limit");

    let listed = h
        .service
        .list_product_images(&h.admin, h.product.id)
        .await
        .expect("list images");
    assert_eq!(listed.len(), 10);
    let page = h
        .service
        .list_products(&h.admin, None, None, None, None, Some(10), true)
        .await
        .expect("products with images");
    assert_eq!(page.items[0].images.len(), 10);

    ids.reverse();
    let reordered = h
        .service
        .reorder_product_images(
            &h.admin,
            h.product.id,
            ReorderImagesInput {
                image_ids: ids.clone(),
            },
        )
        .await
        .expect("reorder");
    assert_eq!(reordered[0].id, ids[0]);
    assert_eq!(reordered[0].position, 1);

    let file = h
        .service
        .get_product_image_file(&h.admin, ids[0])
        .await
        .expect("fetch image");
    assert_eq!(file.bytes, png);
    assert_eq!(file.mime, "image/png");

    h.service
        .delete_product_image(&h.admin, h.product.id, ids[0])
        .await
        .expect("delete image");
    let listed = h
        .service
        .list_product_images(&h.admin, h.product.id)
        .await
        .expect("list after delete");
    assert_eq!(listed.len(), 9);
    assert!(!listed.iter().any(|image| image.id == ids[0]));
    let _ = std::fs::remove_dir_all(&h.media_dir);
}

#[tokio::test]
async fn offline_sync_idempotent_rejections_and_order_fulfill() {
    use chrono::Utc;
    use sklad_application::inputs::{OfflineSyncInput, OfflineSyncOpInput};
    let h = setup().await;
    let order = h
        .service
        .create_order(
            &h.admin,
            "offline-order-1",
            CreateOrderInput {
                warehouse_id: h.warehouse_id,
                external_ref: Some("MEET-1".into()),
                comment: None,
                payment_method: None,
                payment_note: None,
                lines: vec![QtyLineInput {
                    product_id: h.product.id,
                    qty: 1,
                }],
            },
        )
        .await
        .expect("order for offline fulfillment");
    assert_eq!(
        balance(&h.service, &h.admin, h.product.id).await,
        (5, 4, 1, 0)
    );

    let device_id = Uuid::new_v4();
    let ops = vec![
        OfflineSyncOpInput {
            client_op_id: Uuid::new_v4(),
            sequence: 1,
            kind: "sale".into(),
            occurred_at: Utc::now(),
            payload: json!({
                "warehouse_id": h.warehouse_id,
                "payment_method": "cash",
                "lines": [{"product_id": h.product.id, "qty": 1}]
            }),
        },
        OfflineSyncOpInput {
            client_op_id: Uuid::new_v4(),
            sequence: 2,
            kind: "order_fulfill".into(),
            occurred_at: Utc::now(),
            payload: json!({
                "order_id": order.order.id,
                "payment_method": "crypto",
                "payment_note": "USDT"
            }),
        },
        OfflineSyncOpInput {
            client_op_id: Uuid::new_v4(),
            sequence: 3,
            kind: "writeoff".into(),
            occurred_at: Utc::now(),
            payload: json!({
                "warehouse_id": h.warehouse_id,
                "lines": [{"product_id": h.product.id, "qty": 1}]
            }),
        },
        OfflineSyncOpInput {
            client_op_id: Uuid::new_v4(),
            sequence: 4,
            kind: "sale".into(),
            occurred_at: Utc::now(),
            payload: json!({
                "warehouse_id": h.warehouse_id,
                "lines": [{"product_id": h.product.id, "qty": 999}]
            }),
        },
    ];
    let input = OfflineSyncInput {
        device_id,
        device_kind: "pwa".into(),
        label: Some("test pwa".into()),
        ops: ops.clone(),
    };
    let first = h
        .service
        .sync_offline(&h.admin, input)
        .await
        .expect("offline sync");
    let statuses: Vec<&str> = first.results.iter().map(|r| r.status.as_str()).collect();
    assert_eq!(statuses, vec!["applied", "applied", "applied", "rejected"]);
    assert_eq!(
        first.results[3].error_code.as_deref(),
        Some("insufficient_stock")
    );
    assert_eq!(
        balance(&h.service, &h.admin, h.product.id).await,
        (2, 2, 0, 0)
    );

    let replay = h
        .service
        .sync_offline(
            &h.admin,
            OfflineSyncInput {
                device_id,
                device_kind: "pwa".into(),
                label: None,
                ops,
            },
        )
        .await
        .expect("replay offline sync");
    let statuses: Vec<&str> = replay.results.iter().map(|r| r.status.as_str()).collect();
    assert_eq!(
        statuses,
        vec!["duplicate", "duplicate", "duplicate", "rejected"]
    );
    assert_eq!(
        balance(&h.service, &h.admin, h.product.id).await,
        (2, 2, 0, 0)
    );
    let negative: i64 = sqlx::query_scalar("SELECT count(*) FROM stock_balances WHERE qty < 0")
        .fetch_one(h.service.db_pool())
        .await
        .expect("negative count");
    assert_eq!(negative, 0);
}

#[tokio::test]
async fn transfer_between_warehouses_atomic_idempotent_and_conserving() {
    let h = setup().await;
    let second = h
        .service
        .create_warehouse(
            &h.admin,
            WarehouseCreateInput {
                code: "SECOND".into(),
                name: "Второй склад".into(),
            },
        )
        .await
        .expect("second warehouse");
    let transfer = h
        .service
        .create_transfer(
            &h.admin,
            "transfer-1",
            TransferInput {
                from_warehouse_id: h.warehouse_id,
                to_warehouse_id: second.id,
                comment: Some("переезд".into()),
                lines: vec![QtyLineInput {
                    product_id: h.product.id,
                    qty: 2,
                }],
            },
        )
        .await
        .expect("transfer");
    assert!(!transfer.replayed);
    assert_eq!(transfer.transfer.total_qty, 2);
    assert_eq!(transfer.transfer.from_warehouse_id, h.warehouse_id);
    assert_eq!(transfer.transfer.to_warehouse_id, second.id);

    let balances = h
        .service
        .list_stock_balances(&h.admin, None, None, Some(50))
        .await
        .expect("balances")
        .items;
    let source = balances
        .iter()
        .find(|row| row.warehouse_id == h.warehouse_id)
        .expect("source balance");
    let target = balances
        .iter()
        .find(|row| row.warehouse_id == second.id)
        .expect("target balance");
    assert_eq!(source.on_hand_qty, 3);
    assert_eq!(source.available_qty, 3);
    assert_eq!(target.on_hand_qty, 2);
    assert_eq!(target.available_qty, 2);
    assert_eq!(source.on_hand_qty + target.on_hand_qty, 5);

    let replay = h
        .service
        .create_transfer(
            &h.admin,
            "transfer-1",
            TransferInput {
                from_warehouse_id: h.warehouse_id,
                to_warehouse_id: second.id,
                comment: Some("переезд".into()),
                lines: vec![QtyLineInput {
                    product_id: h.product.id,
                    qty: 2,
                }],
            },
        )
        .await
        .expect("replay transfer");
    assert!(replay.replayed);
    assert_eq!(replay.transfer.id, transfer.transfer.id);

    let too_much = h
        .service
        .create_transfer(
            &h.admin,
            "transfer-too-much",
            TransferInput {
                from_warehouse_id: h.warehouse_id,
                to_warehouse_id: second.id,
                comment: None,
                lines: vec![QtyLineInput {
                    product_id: h.product.id,
                    qty: 4,
                }],
            },
        )
        .await
        .expect_err("insufficient stock");
    assert_eq!(too_much.code, "insufficient_stock");

    let same = h
        .service
        .create_transfer(
            &h.admin,
            "transfer-same",
            TransferInput {
                from_warehouse_id: h.warehouse_id,
                to_warehouse_id: h.warehouse_id,
                comment: None,
                lines: vec![QtyLineInput {
                    product_id: h.product.id,
                    qty: 1,
                }],
            },
        )
        .await
        .expect_err("same warehouse");
    assert_eq!(same.code, "validation_failed");

    let balances = h
        .service
        .list_stock_balances(&h.admin, None, None, Some(50))
        .await
        .expect("balances after failures")
        .items;
    let source = balances
        .iter()
        .find(|row| row.warehouse_id == h.warehouse_id)
        .unwrap();
    let target = balances
        .iter()
        .find(|row| row.warehouse_id == second.id)
        .unwrap();
    assert_eq!((source.available_qty, target.available_qty), (3, 2));
    let negative: i64 = sqlx::query_scalar("SELECT count(*) FROM stock_balances WHERE qty < 0")
        .fetch_one(h.service.db_pool())
        .await
        .expect("negative count");
    assert_eq!(negative, 0);
}
