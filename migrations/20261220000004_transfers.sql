CREATE TABLE stock_transfers (
    id uuid PRIMARY KEY,
    from_warehouse_id uuid NOT NULL REFERENCES warehouses (id) ON DELETE RESTRICT,
    to_warehouse_id uuid NOT NULL REFERENCES warehouses (id) ON DELETE RESTRICT,
    comment text,
    actor_scope text NOT NULL CHECK (char_length(actor_scope) BETWEEN 1 AND 128),
    idempotency_key text NOT NULL CHECK (char_length(idempotency_key) BETWEEN 1 AND 128),
    request_hash bytea NOT NULL CHECK (octet_length(request_hash) = 32),
    created_by_user_id uuid REFERENCES users (id) ON DELETE RESTRICT,
    api_token_id uuid REFERENCES api_tokens (id) ON DELETE RESTRICT,
    created_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT stock_transfers_different_warehouses_ck CHECK (from_warehouse_id <> to_warehouse_id),
    CONSTRAINT stock_transfers_actor_key_uq UNIQUE (actor_scope, idempotency_key),
    CONSTRAINT stock_transfers_id_warehouses_uq UNIQUE (id, from_warehouse_id, to_warehouse_id)
);
CREATE INDEX stock_transfers_created_idx ON stock_transfers (created_at DESC, id DESC);

ALTER TABLE stock_documents ADD COLUMN transfer_id uuid;
ALTER TABLE stock_documents ADD CONSTRAINT stock_documents_transfer_fk
    FOREIGN KEY (transfer_id) REFERENCES stock_transfers (id) ON DELETE RESTRICT;
ALTER TABLE stock_documents DROP CONSTRAINT stock_documents_kind_check;
ALTER TABLE stock_documents ADD CONSTRAINT stock_documents_kind_check
    CHECK (kind IN ('receipt', 'sale', 'writeoff', 'register_topup', 'register_return',
                    'order_reserve', 'order_release', 'transfer_out', 'transfer_in'));
ALTER TABLE stock_documents DROP CONSTRAINT stock_documents_order_ck;
ALTER TABLE stock_documents ADD CONSTRAINT stock_documents_order_ck CHECK (
    (kind IN ('order_reserve', 'order_release') AND order_id IS NOT NULL AND register_id IS NULL AND transfer_id IS NULL)
    OR (kind IN ('receipt', 'writeoff', 'register_topup', 'register_return') AND order_id IS NULL AND transfer_id IS NULL)
    OR (kind = 'sale' AND transfer_id IS NULL)
    OR (kind IN ('transfer_out', 'transfer_in') AND transfer_id IS NOT NULL AND order_id IS NULL AND register_id IS NULL)
);
CREATE UNIQUE INDEX stock_documents_transfer_kind_uq
    ON stock_documents (transfer_id, kind) WHERE transfer_id IS NOT NULL;

CREATE OR REPLACE FUNCTION sklad_apply_movement() RETURNS trigger
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = pg_catalog, public
AS $$
DECLARE
    v_kind text;
    v_source text;
    v_offline boolean;
    v_doc_register_id uuid;
    v_doc_order_id uuid;
    v_line_qty bigint;
    v_from_kind text;
    v_from_register_id uuid;
    v_from_order_id uuid;
    v_to_kind text;
    v_to_register_id uuid;
    v_to_order_id uuid;
BEGIN
    SELECT d.kind, d.source, d.offline, d.register_id, d.order_id, l.qty
      INTO v_kind, v_source, v_offline, v_doc_register_id, v_doc_order_id, v_line_qty
      FROM public.stock_documents d
      JOIN public.stock_document_lines l ON l.document_id = d.id
     WHERE d.id = NEW.document_id AND l.id = NEW.line_id;

    IF v_line_qty IS NULL OR v_line_qty <> NEW.qty THEN
        RAISE EXCEPTION 'movement qty must equal its document line qty'
            USING ERRCODE = '23514', CONSTRAINT = 'stock_movement_qty_mismatch';
    END IF;

    IF NEW.from_location_id IS NOT NULL THEN
        SELECT kind, register_id, order_id INTO v_from_kind, v_from_register_id, v_from_order_id
          FROM public.stock_locations WHERE id = NEW.from_location_id;
    END IF;
    IF NEW.to_location_id IS NOT NULL THEN
        SELECT kind, register_id, order_id INTO v_to_kind, v_to_register_id, v_to_order_id
          FROM public.stock_locations WHERE id = NEW.to_location_id;
    END IF;

    IF v_kind = 'receipt' THEN
        IF NOT (NEW.from_location_id IS NULL AND v_to_kind = 'available') THEN
            RAISE EXCEPTION 'receipt must move stock into the available location'
                USING ERRCODE = '23514', CONSTRAINT = 'stock_movement_invalid_locations';
        END IF;
    ELSIF v_kind = 'writeoff' THEN
        IF NOT (NEW.to_location_id IS NULL AND v_from_kind = 'available') THEN
            RAISE EXCEPTION 'writeoff must move stock out of the available location'
                USING ERRCODE = '23514', CONSTRAINT = 'stock_movement_invalid_locations';
        END IF;
    ELSIF v_kind = 'register_topup' THEN
        IF NOT (v_from_kind = 'available' AND v_to_kind = 'register'
                AND v_to_register_id = v_doc_register_id) THEN
            RAISE EXCEPTION 'register_topup must move available stock to the target register'
                USING ERRCODE = '23514', CONSTRAINT = 'stock_movement_invalid_locations';
        END IF;
    ELSIF v_kind = 'register_return' THEN
        IF NOT (v_from_kind = 'register' AND v_from_register_id = v_doc_register_id
                AND v_to_kind = 'available') THEN
            RAISE EXCEPTION 'register_return must move target register stock to available'
                USING ERRCODE = '23514', CONSTRAINT = 'stock_movement_invalid_locations';
        END IF;
    ELSIF v_kind = 'transfer_out' THEN
        IF NOT (NEW.to_location_id IS NULL AND v_from_kind = 'available') THEN
            RAISE EXCEPTION 'transfer_out must move stock out of the available location'
                USING ERRCODE = '23514', CONSTRAINT = 'stock_movement_invalid_locations';
        END IF;
    ELSIF v_kind = 'transfer_in' THEN
        IF NOT (NEW.from_location_id IS NULL AND v_to_kind = 'available') THEN
            RAISE EXCEPTION 'transfer_in must move stock into the available location'
                USING ERRCODE = '23514', CONSTRAINT = 'stock_movement_invalid_locations';
        END IF;
    ELSIF v_kind = 'order_reserve' THEN
        IF NOT (v_from_kind = 'available' AND v_to_kind = 'order'
                AND v_to_order_id = v_doc_order_id) THEN
            RAISE EXCEPTION 'order_reserve must move available stock to the order location'
                USING ERRCODE = '23514', CONSTRAINT = 'stock_movement_invalid_locations';
        END IF;
    ELSIF v_kind = 'order_release' THEN
        IF NOT (v_from_kind = 'order' AND v_from_order_id = v_doc_order_id
                AND v_to_kind = 'available') THEN
            RAISE EXCEPTION 'order_release must move order stock back to available'
                USING ERRCODE = '23514', CONSTRAINT = 'stock_movement_invalid_locations';
        END IF;
    ELSIF v_kind = 'sale' THEN
        IF NEW.to_location_id IS NOT NULL THEN
            RAISE EXCEPTION 'sale must move stock out of a location'
                USING ERRCODE = '23514', CONSTRAINT = 'stock_movement_invalid_locations';
        END IF;
        IF v_doc_order_id IS NOT NULL THEN
            IF NOT (v_from_kind = 'order' AND v_from_order_id = v_doc_order_id) THEN
                RAISE EXCEPTION 'order sale must consume the order location'
                    USING ERRCODE = '23514', CONSTRAINT = 'stock_movement_invalid_locations';
            END IF;
        ELSIF v_source = 'pos' AND v_offline AND v_doc_register_id IS NOT NULL THEN
            IF NOT (v_from_kind = 'register' AND v_from_register_id = v_doc_register_id) THEN
                RAISE EXCEPTION 'legacy offline sale must consume the target register location'
                    USING ERRCODE = '23514', CONSTRAINT = 'stock_movement_invalid_locations';
            END IF;
        ELSE
            IF v_from_kind <> 'available' THEN
                RAISE EXCEPTION 'sale must consume the available location'
                    USING ERRCODE = '23514', CONSTRAINT = 'stock_movement_invalid_locations';
            END IF;
        END IF;
    ELSE
        RAISE EXCEPTION 'unknown document kind %', v_kind
            USING ERRCODE = '23514', CONSTRAINT = 'stock_movement_invalid_locations';
    END IF;

    PERFORM pg_advisory_xact_lock(hashtextextended(NEW.product_id::text, 0));

    IF NEW.from_location_id IS NOT NULL THEN
        INSERT INTO public.stock_balances (product_id, location_id, qty)
        VALUES (NEW.product_id, NEW.from_location_id, 0)
        ON CONFLICT (product_id, location_id) DO NOTHING;
    END IF;
    IF NEW.to_location_id IS NOT NULL THEN
        INSERT INTO public.stock_balances (product_id, location_id, qty)
        VALUES (NEW.product_id, NEW.to_location_id, 0)
        ON CONFLICT (product_id, location_id) DO NOTHING;
    END IF;

    IF NEW.from_location_id IS NOT NULL THEN
        UPDATE public.stock_balances
           SET qty = qty - NEW.qty, updated_at = clock_timestamp()
         WHERE product_id = NEW.product_id
           AND location_id = NEW.from_location_id
           AND qty >= NEW.qty;

        IF NOT FOUND THEN
            RAISE EXCEPTION 'insufficient stock for product % at location %', NEW.product_id, NEW.from_location_id
                USING ERRCODE = '23514', CONSTRAINT = 'stock_insufficient';
        END IF;
    END IF;

    IF NEW.to_location_id IS NOT NULL THEN
        UPDATE public.stock_balances
           SET qty = qty + NEW.qty, updated_at = clock_timestamp()
         WHERE product_id = NEW.product_id
           AND location_id = NEW.to_location_id;
    END IF;

    RETURN NEW;
END;
$$;
