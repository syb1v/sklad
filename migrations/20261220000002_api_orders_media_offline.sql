-- M2/M3: product names, search, images, API tokens, orders/reservations,
-- offline sync journal.

CREATE EXTENSION IF NOT EXISTS pg_trgm;

ALTER TABLE products ADD COLUMN name text;
UPDATE products SET name = model WHERE name IS NULL;
ALTER TABLE products ALTER COLUMN name SET NOT NULL;
ALTER TABLE products ADD CONSTRAINT products_name_ck
    CHECK (name = btrim(name) AND char_length(name) BETWEEN 1 AND 256);
CREATE INDEX products_name_prefix_idx ON products (lower(name) text_pattern_ops);
CREATE INDEX products_name_trgm_idx ON products USING gin (lower(name) gin_trgm_ops);
CREATE INDEX products_model_trgm_idx ON products USING gin (lower(model) gin_trgm_ops);

CREATE TABLE api_tokens (
    id uuid PRIMARY KEY,
    name text NOT NULL CHECK (name = btrim(name) AND char_length(name) BETWEEN 1 AND 128),
    prefix text NOT NULL UNIQUE CHECK (char_length(prefix) BETWEEN 6 AND 32),
    token_hash bytea NOT NULL UNIQUE CHECK (octet_length(token_hash) = 32),
    scopes text[] NOT NULL DEFAULT '{}',
    created_by_user_id uuid NOT NULL REFERENCES users (id) ON DELETE RESTRICT,
    created_at timestamptz NOT NULL DEFAULT now(),
    expires_at timestamptz,
    revoked_at timestamptz,
    last_used_at timestamptz,
    CONSTRAINT api_tokens_scopes_ck CHECK (cardinality(scopes) > 0)
);

CREATE TABLE orders (
    id uuid PRIMARY KEY,
    external_ref text,
    warehouse_id uuid NOT NULL REFERENCES warehouses (id) ON DELETE RESTRICT,
    status text NOT NULL DEFAULT 'reserved'
        CHECK (status IN ('reserved', 'fulfilled', 'cancelled')),
    comment text,
    payment_method text CHECK (payment_method IN ('cash', 'crypto', 'other')),
    payment_note text,
    actor_scope text NOT NULL CHECK (char_length(actor_scope) BETWEEN 1 AND 128),
    idempotency_key text NOT NULL CHECK (char_length(idempotency_key) BETWEEN 1 AND 128),
    request_hash bytea NOT NULL CHECK (octet_length(request_hash) = 32),
    created_by_user_id uuid REFERENCES users (id) ON DELETE RESTRICT,
    api_token_id uuid REFERENCES api_tokens (id) ON DELETE RESTRICT,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    row_version bigint NOT NULL DEFAULT 1,
    CONSTRAINT orders_actor_key_uq UNIQUE (actor_scope, idempotency_key),
    CONSTRAINT orders_id_warehouse_uq UNIQUE (id, warehouse_id)
);
CREATE UNIQUE INDEX orders_external_ref_uq
    ON orders (api_token_id, external_ref)
    WHERE api_token_id IS NOT NULL AND external_ref IS NOT NULL;
CREATE INDEX orders_status_created_idx ON orders (status, created_at DESC);

CREATE TABLE order_lines (
    id uuid PRIMARY KEY,
    order_id uuid NOT NULL REFERENCES orders (id) ON DELETE RESTRICT,
    line_no integer NOT NULL CHECK (line_no > 0),
    product_id uuid NOT NULL REFERENCES products (id) ON DELETE RESTRICT,
    qty bigint NOT NULL CHECK (qty > 0),
    unit_price numeric(14, 2) NOT NULL CHECK (unit_price >= 0),
    line_total numeric(14, 2) NOT NULL CHECK (line_total >= 0),
    CONSTRAINT order_lines_total_ck CHECK (line_total = unit_price * qty),
    CONSTRAINT order_lines_order_line_uq UNIQUE (order_id, line_no),
    CONSTRAINT order_lines_order_product_uq UNIQUE (order_id, product_id)
);

ALTER TABLE stock_locations ADD COLUMN order_id uuid;
ALTER TABLE stock_locations DROP CONSTRAINT stock_locations_kind_check;
ALTER TABLE stock_locations DROP CONSTRAINT stock_locations_kind_register_ck;
ALTER TABLE stock_locations ADD CONSTRAINT stock_locations_kind_check
    CHECK (kind IN ('available', 'register', 'order'));
ALTER TABLE stock_locations ADD CONSTRAINT stock_locations_kind_owner_ck CHECK (
    (kind = 'available' AND register_id IS NULL AND order_id IS NULL)
    OR (kind = 'register' AND register_id IS NOT NULL AND order_id IS NULL)
    OR (kind = 'order' AND register_id IS NULL AND order_id IS NOT NULL)
);
ALTER TABLE stock_locations ADD CONSTRAINT stock_locations_order_warehouse_fk
    FOREIGN KEY (order_id, warehouse_id) REFERENCES orders (id, warehouse_id) ON DELETE RESTRICT;
CREATE UNIQUE INDEX stock_locations_one_per_order_uq
    ON stock_locations (order_id) WHERE kind = 'order';

ALTER TABLE stock_documents ADD COLUMN order_id uuid REFERENCES orders (id) ON DELETE RESTRICT;
ALTER TABLE stock_documents ADD COLUMN api_token_id uuid REFERENCES api_tokens (id) ON DELETE RESTRICT;
ALTER TABLE stock_documents ADD COLUMN payment_method text;
ALTER TABLE stock_documents ADD COLUMN payment_note text;
ALTER TABLE stock_documents ADD COLUMN client_device_id uuid;
ALTER TABLE stock_documents DROP CONSTRAINT stock_documents_shape_ck;
ALTER TABLE stock_documents DROP CONSTRAINT stock_documents_kind_check;
ALTER TABLE stock_documents DROP CONSTRAINT stock_documents_source_check;
ALTER TABLE stock_documents ADD CONSTRAINT stock_documents_kind_check
    CHECK (kind IN ('receipt', 'sale', 'writeoff', 'register_topup', 'register_return', 'order_reserve', 'order_release'));
ALTER TABLE stock_documents ADD CONSTRAINT stock_documents_source_check
    CHECK (source IN ('backoffice', 'pos', 'telegram', 'api', 'web', 'offline'));
ALTER TABLE stock_documents ADD CONSTRAINT stock_documents_payment_method_check
    CHECK (payment_method IS NULL OR payment_method IN ('cash', 'crypto', 'other'));
ALTER TABLE stock_documents ADD CONSTRAINT stock_documents_order_ck CHECK (
    (kind IN ('order_reserve', 'order_release') AND order_id IS NOT NULL AND register_id IS NULL)
    OR (kind IN ('receipt', 'writeoff', 'register_topup', 'register_return') AND order_id IS NULL)
    OR kind = 'sale'
);

CREATE TABLE product_images (
    id uuid PRIMARY KEY,
    product_id uuid NOT NULL REFERENCES products (id) ON DELETE CASCADE,
    position smallint NOT NULL CHECK (position BETWEEN 1 AND 10),
    original_key text NOT NULL UNIQUE,
    card_key text,
    thumb_key text,
    mime text NOT NULL CHECK (mime IN ('image/jpeg', 'image/png', 'image/webp')),
    bytes bigint NOT NULL CHECK (bytes > 0),
    width integer NOT NULL CHECK (width > 0),
    height integer NOT NULL CHECK (height > 0),
    sha256 bytea NOT NULL CHECK (octet_length(sha256) = 32),
    created_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT product_images_position_uq UNIQUE (product_id, position) DEFERRABLE INITIALLY DEFERRED
);
CREATE INDEX product_images_product_idx ON product_images (product_id, position);

CREATE TABLE client_devices (
    id uuid PRIMARY KEY,
    kind text NOT NULL CHECK (kind IN ('tauri', 'pwa')),
    label text,
    created_by_user_id uuid REFERENCES users (id) ON DELETE RESTRICT,
    created_at timestamptz NOT NULL DEFAULT now(),
    last_seen_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE offline_sync_ops (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    device_id uuid NOT NULL REFERENCES client_devices (id) ON DELETE RESTRICT,
    sequence bigint NOT NULL CHECK (sequence > 0),
    client_op_id uuid NOT NULL,
    operator_user_id uuid NOT NULL REFERENCES users (id) ON DELETE RESTRICT,
    kind text NOT NULL CHECK (kind IN ('sale', 'order_fulfill', 'writeoff')),
    payload jsonb NOT NULL CHECK (jsonb_typeof(payload) = 'object'),
    status text NOT NULL CHECK (status IN ('applied', 'rejected')),
    document_id uuid REFERENCES stock_documents (id) ON DELETE RESTRICT,
    error_code text,
    error_detail text,
    occurred_at timestamptz NOT NULL,
    received_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT offline_sync_ops_device_seq_uq UNIQUE (device_id, sequence),
    CONSTRAINT offline_sync_ops_device_op_uq UNIQUE (device_id, client_op_id)
);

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

DROP VIEW stock_by_warehouse;
CREATE VIEW stock_by_warehouse AS
SELECT b.product_id,
       l.warehouse_id,
       sum(b.qty)::bigint AS on_hand_qty,
       coalesce(sum(b.qty) FILTER (WHERE l.kind = 'available'), 0)::bigint AS available_qty,
       coalesce(sum(b.qty) FILTER (WHERE l.kind = 'register'), 0)::bigint AS register_qty,
       coalesce(sum(b.qty) FILTER (WHERE l.kind = 'order'), 0)::bigint AS order_qty
FROM stock_balances b
JOIN stock_locations l ON l.id = b.location_id
GROUP BY b.product_id, l.warehouse_id;
