\set ON_ERROR_STOP on
BEGIN;
-- Runtime role can post a receipt; the SECURITY DEFINER trigger updates balances.
INSERT INTO stock_documents (id, kind, warehouse_id, source, actor_scope, idempotency_key, request_hash, created_by_user_id, occurred_at)
VALUES ('00000000-0000-7000-8000-000000000606', 'receipt',
        '00000000-0000-7000-8000-000000000101', 'backoffice', 'user:00000000-0000-7000-8000-000000000001',
        'role-receipt-1', decode(repeat('77', 32), 'hex'),
        '00000000-0000-7000-8000-000000000001', now());
INSERT INTO stock_document_lines (id, document_id, line_no, product_id, qty, unit_price, line_total)
VALUES ('00000000-0000-7000-8000-000000000706', '00000000-0000-7000-8000-000000000606', 1,
        '00000000-0000-7000-8000-000000000501', 2, 100.00, 200.00);
INSERT INTO stock_movements (line_id, document_id, product_id, warehouse_id, to_location_id, qty)
VALUES ('00000000-0000-7000-8000-000000000706', '00000000-0000-7000-8000-000000000606',
        '00000000-0000-7000-8000-000000000501', '00000000-0000-7000-8000-000000000101',
        (SELECT id FROM stock_locations WHERE warehouse_id = '00000000-0000-7000-8000-000000000101' AND kind = 'available'), 2);
COMMIT;

DO $$
BEGIN
    BEGIN
        UPDATE stock_balances SET qty = qty + 1
         WHERE location_id = (SELECT id FROM stock_locations WHERE warehouse_id = '00000000-0000-7000-8000-000000000101' AND kind = 'available');
        RAISE EXCEPTION 'direct balance update unexpectedly succeeded';
    EXCEPTION WHEN insufficient_privilege THEN
        NULL;
    END;

    BEGIN
        DELETE FROM stock_movements;
        RAISE EXCEPTION 'direct movement delete unexpectedly succeeded';
    EXCEPTION WHEN insufficient_privilege THEN
        NULL;
    END;
END $$;

SELECT on_hand_qty, available_qty, register_qty FROM stock_by_warehouse
 WHERE product_id = '00000000-0000-7000-8000-000000000501'
   AND warehouse_id = '00000000-0000-7000-8000-000000000101';
