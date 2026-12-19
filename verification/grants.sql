-- Minimum grants used by the verification app role.
GRANT USAGE ON SCHEMA public TO sklad_app;
GRANT SELECT ON ALL TABLES IN SCHEMA public TO sklad_app;
GRANT INSERT, UPDATE, DELETE ON users, user_sessions, warehouses, cash_registers,
    categories, brands, products, product_barcodes TO sklad_app;
GRANT INSERT, UPDATE, DELETE ON api_tokens, orders, order_lines, product_images,
    client_devices, offline_sync_ops, stock_transfers TO sklad_app;
GRANT INSERT ON stock_documents, stock_document_lines, stock_movements TO sklad_app;
GRANT USAGE, SELECT ON SEQUENCE stock_movements_id_seq, offline_sync_ops_id_seq TO sklad_app;
GRANT EXECUTE ON FUNCTION sklad_create_available_location(), sklad_create_register_location(),
    sklad_check_line_price(), sklad_apply_movement(), sklad_forbid_change(),
    sklad_check_document_posted(), sklad_check_line_posted(), sklad_create_order_location(uuid, uuid, uuid)
    TO sklad_app;
