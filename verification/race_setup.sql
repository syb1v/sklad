\set ON_ERROR_STOP on
BEGIN;
INSERT INTO stock_documents (id, kind, warehouse_id, source, actor_scope, idempotency_key, request_hash, created_by_user_id, occurred_at)
VALUES ('00000000-0000-7000-8000-000000000605', 'receipt',
        '00000000-0000-7000-8000-000000000101', 'backoffice', 'user:00000000-0000-7000-8000-000000000001',
        'receipt-race-topup', decode(repeat('66', 32), 'hex'),
        '00000000-0000-7000-8000-000000000001', now());
INSERT INTO stock_document_lines (id, document_id, line_no, product_id, qty, unit_price, line_total)
VALUES ('00000000-0000-7000-8000-000000000705', '00000000-0000-7000-8000-000000000605', 1,
        '00000000-0000-7000-8000-000000000501', 2, 100.00, 200.00);
INSERT INTO stock_movements (line_id, document_id, product_id, warehouse_id, to_location_id, qty)
VALUES ('00000000-0000-7000-8000-000000000705', '00000000-0000-7000-8000-000000000605',
        '00000000-0000-7000-8000-000000000501', '00000000-0000-7000-8000-000000000101',
        (SELECT id FROM stock_locations WHERE warehouse_id = '00000000-0000-7000-8000-000000000101' AND kind = 'available'), 2);
COMMIT;
