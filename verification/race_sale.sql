\set ON_ERROR_STOP on
BEGIN;
INSERT INTO stock_documents (id, kind, warehouse_id, register_id, source, offline, actor_scope, idempotency_key, request_hash, created_by_user_id, occurred_at)
VALUES (('10000000-0000-7000-8000-' || lpad(:'n', 12, '0'))::uuid, 'sale',
        '00000000-0000-7000-8000-000000000101', '00000000-0000-7000-8000-000000000201',
        'pos', false, 'user:00000000-0000-7000-8000-000000000001', 'race-' || :'n',
        decode(repeat('aa', 32), 'hex'), '00000000-0000-7000-8000-000000000001', now());
INSERT INTO stock_document_lines (id, document_id, line_no, product_id, qty, unit_price, line_total)
VALUES (('20000000-0000-7000-8000-' || lpad(:'n', 12, '0'))::uuid,
        ('10000000-0000-7000-8000-' || lpad(:'n', 12, '0'))::uuid, 1,
        '00000000-0000-7000-8000-000000000501', 1, 150.00, 150.00);
INSERT INTO stock_movements (line_id, document_id, product_id, warehouse_id, from_location_id, qty)
VALUES (('20000000-0000-7000-8000-' || lpad(:'n', 12, '0'))::uuid,
        ('10000000-0000-7000-8000-' || lpad(:'n', 12, '0'))::uuid,
        '00000000-0000-7000-8000-000000000501', '00000000-0000-7000-8000-000000000101',
        (SELECT id FROM stock_locations WHERE warehouse_id = '00000000-0000-7000-8000-000000000101' AND kind = 'available'), 1);
COMMIT;
