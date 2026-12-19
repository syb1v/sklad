\set ON_ERROR_STOP on
BEGIN;

INSERT INTO users (id, login, password_hash, role)
VALUES ('00000000-0000-7000-8000-000000000001', 'owner', 'argon2id$test', 'admin');

INSERT INTO warehouses (id, code, name)
VALUES ('00000000-0000-7000-8000-000000000101', 'MAIN', 'Основной склад');
SELECT id AS loc_available FROM stock_locations
 WHERE warehouse_id = '00000000-0000-7000-8000-000000000101' AND kind = 'available' \gset

INSERT INTO cash_registers (id, warehouse_id, name)
VALUES ('00000000-0000-7000-8000-000000000201', '00000000-0000-7000-8000-000000000101', 'Касса 1');
SELECT id AS loc_register FROM stock_locations
 WHERE register_id = '00000000-0000-7000-8000-000000000201' AND kind = 'register' \gset

INSERT INTO categories (id, name, attribute_schema)
VALUES ('00000000-0000-7000-8000-000000000301', 'Смартфоны',
        '{"type":"object","properties":{"storage_gb":{"type":"integer"}},"required":["storage_gb"],"additionalProperties":false}');
INSERT INTO brands (id, name) VALUES ('00000000-0000-7000-8000-000000000401', 'Example');
INSERT INTO products (id, article, category_id, brand_id, model, attributes, purchase_price, retail_price)
VALUES ('00000000-0000-7000-8000-000000000501', 'ART-1',
        '00000000-0000-7000-8000-000000000301', '00000000-0000-7000-8000-000000000401',
        'Model X', '{"storage_gb":128}', 100.00, 150.00);
INSERT INTO product_barcodes (barcode, product_id)
VALUES ('4600000000017', '00000000-0000-7000-8000-000000000501');

-- Receipt 10 pcs at 100.00.
INSERT INTO stock_documents (id, kind, warehouse_id, source, actor_scope, idempotency_key, request_hash, created_by_user_id, occurred_at)
VALUES ('00000000-0000-7000-8000-000000000601', 'receipt',
        '00000000-0000-7000-8000-000000000101', 'backoffice', 'user:00000000-0000-7000-8000-000000000001',
        'receipt-1', decode(repeat('11', 32), 'hex'), '00000000-0000-7000-8000-000000000001', now());
INSERT INTO stock_document_lines (id, document_id, line_no, product_id, qty, unit_price, line_total)
VALUES ('00000000-0000-7000-8000-000000000701', '00000000-0000-7000-8000-000000000601', 1,
        '00000000-0000-7000-8000-000000000501', 10, 100.00, 1000.00);
INSERT INTO stock_movements (line_id, document_id, product_id, warehouse_id, to_location_id, qty)
VALUES ('00000000-0000-7000-8000-000000000701', '00000000-0000-7000-8000-000000000601',
        '00000000-0000-7000-8000-000000000501', '00000000-0000-7000-8000-000000000101',
        :'loc_available', 10);

DO $$
BEGIN
    IF (SELECT qty FROM stock_balances WHERE product_id = '00000000-0000-7000-8000-000000000501' AND location_id = (SELECT id FROM stock_locations WHERE warehouse_id = '00000000-0000-7000-8000-000000000101' AND kind = 'available')) <> 10 THEN
        RAISE EXCEPTION 'receipt did not add 10';
    END IF;
END $$;

-- Online sale 3 pcs from available.
INSERT INTO stock_documents (id, kind, warehouse_id, register_id, source, offline, actor_scope, idempotency_key, request_hash, created_by_user_id, occurred_at)
VALUES ('00000000-0000-7000-8000-000000000602', 'sale',
        '00000000-0000-7000-8000-000000000101', '00000000-0000-7000-8000-000000000201',
        'pos', false, 'user:00000000-0000-7000-8000-000000000001', 'sale-1',
        decode(repeat('22', 32), 'hex'), '00000000-0000-7000-8000-000000000001', now());
INSERT INTO stock_document_lines (id, document_id, line_no, product_id, qty, unit_price, line_total)
VALUES ('00000000-0000-7000-8000-000000000702', '00000000-0000-7000-8000-000000000602', 1,
        '00000000-0000-7000-8000-000000000501', 3, 150.00, 450.00);
INSERT INTO stock_movements (line_id, document_id, product_id, warehouse_id, from_location_id, qty)
VALUES ('00000000-0000-7000-8000-000000000702', '00000000-0000-7000-8000-000000000602',
        '00000000-0000-7000-8000-000000000501', '00000000-0000-7000-8000-000000000101',
        :'loc_available', 3);

-- Allocate 4 pcs to the register for offline sales.
INSERT INTO stock_documents (id, kind, warehouse_id, register_id, source, actor_scope, idempotency_key, request_hash, created_by_user_id, occurred_at)
VALUES ('00000000-0000-7000-8000-000000000603', 'register_topup',
        '00000000-0000-7000-8000-000000000101', '00000000-0000-7000-8000-000000000201',
        'backoffice', 'user:00000000-0000-7000-8000-000000000001', 'topup-1',
        decode(repeat('33', 32), 'hex'), '00000000-0000-7000-8000-000000000001', now());
INSERT INTO stock_document_lines (id, document_id, line_no, product_id, qty)
VALUES ('00000000-0000-7000-8000-000000000703', '00000000-0000-7000-8000-000000000603', 1,
        '00000000-0000-7000-8000-000000000501', 4);
INSERT INTO stock_movements (line_id, document_id, product_id, warehouse_id, from_location_id, to_location_id, qty)
VALUES ('00000000-0000-7000-8000-000000000703', '00000000-0000-7000-8000-000000000603',
        '00000000-0000-7000-8000-000000000501', '00000000-0000-7000-8000-000000000101',
        :'loc_available', :'loc_register', 4);

-- Offline POS sale of 1 pc consumes only the register bucket.
INSERT INTO stock_documents (id, kind, warehouse_id, register_id, source, offline, actor_scope, idempotency_key, request_hash, created_by_user_id, occurred_at)
VALUES ('00000000-0000-7000-8000-000000000604', 'sale',
        '00000000-0000-7000-8000-000000000101', '00000000-0000-7000-8000-000000000201',
        'pos', true, 'register:00000000-0000-7000-8000-000000000201', 'offline-sale-1',
        decode(repeat('44', 32), 'hex'), '00000000-0000-7000-8000-000000000001', now() - interval '10 minutes');
INSERT INTO stock_document_lines (id, document_id, line_no, product_id, qty, unit_price, line_total)
VALUES ('00000000-0000-7000-8000-000000000704', '00000000-0000-7000-8000-000000000604', 1,
        '00000000-0000-7000-8000-000000000501', 1, 150.00, 150.00);
INSERT INTO stock_movements (line_id, document_id, product_id, warehouse_id, from_location_id, qty)
VALUES ('00000000-0000-7000-8000-000000000704', '00000000-0000-7000-8000-000000000604',
        '00000000-0000-7000-8000-000000000501', '00000000-0000-7000-8000-000000000101',
        :'loc_register', 1);

DO $$
DECLARE
    r record;
BEGIN
    SELECT on_hand_qty, available_qty, register_qty INTO r
      FROM stock_by_warehouse
     WHERE product_id = '00000000-0000-7000-8000-000000000501'
       AND warehouse_id = '00000000-0000-7000-8000-000000000101';
    IF (r.on_hand_qty, r.available_qty, r.register_qty) IS DISTINCT FROM (6::bigint, 3::bigint, 3::bigint) THEN
        RAISE EXCEPTION 'unexpected balances: %', r;
    END IF;
END $$;

COMMIT;

-- Balance-changing operations must fail atomically.
DO $$
BEGIN
    BEGIN
        INSERT INTO stock_documents (id, kind, warehouse_id, source, actor_scope, idempotency_key, request_hash, created_by_user_id, occurred_at)
        VALUES ('00000000-0000-7000-8000-000000000610', 'writeoff',
                '00000000-0000-7000-8000-000000000101', 'backoffice', 'user:00000000-0000-7000-8000-000000000001',
                'writeoff-too-much', decode(repeat('55', 32), 'hex'),
                '00000000-0000-7000-8000-000000000001', now());
        INSERT INTO stock_document_lines (id, document_id, line_no, product_id, qty)
        VALUES ('00000000-0000-7000-8000-000000000710', '00000000-0000-7000-8000-000000000610', 1,
                '00000000-0000-7000-8000-000000000501', 4);
        INSERT INTO stock_movements (line_id, document_id, product_id, warehouse_id, from_location_id, qty)
        VALUES ('00000000-0000-7000-8000-000000000710', '00000000-0000-7000-8000-000000000610',
                '00000000-0000-7000-8000-000000000501', '00000000-0000-7000-8000-000000000101',
                (SELECT id FROM stock_locations WHERE warehouse_id = '00000000-0000-7000-8000-000000000101' AND kind = 'available'), 4);
        RAISE EXCEPTION 'insufficient writeoff unexpectedly succeeded';
    EXCEPTION WHEN check_violation THEN
        IF SQLERRM NOT LIKE '%insufficient stock%' THEN RAISE; END IF;
    END;
END $$;

DO $$
BEGIN
    BEGIN
        UPDATE stock_movements SET qty = 1 WHERE id = (SELECT min(id) FROM stock_movements);
        RAISE EXCEPTION 'movement update unexpectedly succeeded';
    EXCEPTION WHEN object_not_in_prerequisite_state THEN
        NULL;
    END;
END $$;

SELECT on_hand_qty, available_qty, register_qty FROM stock_by_warehouse
 WHERE product_id = '00000000-0000-7000-8000-000000000501'
   AND warehouse_id = '00000000-0000-7000-8000-000000000101';
