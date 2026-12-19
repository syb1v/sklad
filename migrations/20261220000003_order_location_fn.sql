CREATE OR REPLACE FUNCTION sklad_create_order_location(
    p_id uuid,
    p_warehouse_id uuid,
    p_order_id uuid
) RETURNS void
LANGUAGE sql
SECURITY DEFINER
SET search_path = pg_catalog, public
AS $$
    INSERT INTO public.stock_locations (id, warehouse_id, kind, order_id)
    VALUES (p_id, p_warehouse_id, 'order', p_order_id);
$$;
