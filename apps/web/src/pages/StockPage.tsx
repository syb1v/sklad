import { useCallback, useEffect, useMemo, useState } from "react";
import type { ColumnDef, StockFeatures } from "@tanstack/react-table";
import {
  api,
  errorText,
  formatMoney,
  type Me,
  type Page,
  type StockBalance,
  type Warehouse,
} from "../api";
import { DataTable, ErrorBanner, Icon, Qty } from "../components";

export function StockPage({ user }: { user: Me }) {
  const [warehouses, setWarehouses] = useState<Warehouse[]>([]);
  const [warehouseId, setWarehouseId] = useState("");
  const [items, setItems] = useState<StockBalance[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const params = new URLSearchParams({ limit: "200" });
      if (warehouseId) params.set("warehouse_id", warehouseId);
      const [warehouseList, balances] = await Promise.all([
        api<Warehouse[]>("/warehouses"),
        api<Page<StockBalance>>(`/stock/balances?${params}`),
      ]);
      setWarehouses(warehouseList);
      setItems(balances.items);
    } catch (err) {
      setError(errorText(err));
    } finally {
      setLoading(false);
    }
  }, [warehouseId]);

  useEffect(() => {
    void load();
  }, [load]);

  const summary = useMemo(() => {
    const products = new Set(items.map((item) => item.product_id));
    return {
      positions: products.size,
      onHand: items.reduce((sum, item) => sum + item.on_hand_qty, 0),
      available: items.reduce((sum, item) => sum + item.available_qty, 0),
      orders: items.reduce((sum, item) => sum + item.order_qty, 0),
    };
  }, [items]);

  const showPurchase = user.role !== "cashier";
  const columns = useMemo(() => {
    const base: ColumnDef<StockFeatures, StockBalance>[] = [
      {
        accessorKey: "article",
        header: "Артикул",
        cell: (info) => <span className="mono">{String(info.getValue() ?? "")}</span>,
      },
      {
        id: "product",
        header: "Товар",
        cell: ({ row }) => (
          <>
            <div className="cell-title">{row.original.model}</div>
            <div className="cell-sub">
              {row.original.brand_name ? `${row.original.brand_name} · ` : ""}
              {row.original.category_name}
            </div>
          </>
        ),
      },
      {
        accessorKey: "warehouse_name",
        header: "Склад",
      },
      {
        accessorKey: "on_hand_qty",
        header: "Наличие",
        cell: (info) => <Qty value={Number(info.getValue())} />,
      },
      {
        accessorKey: "available_qty",
        header: "Доступно",
        cell: (info) => <Qty value={Number(info.getValue())} />,
      },
      {
        accessorKey: "order_qty",
        header: "Резерв заказов",
        cell: (info) => <Qty value={Number(info.getValue())} />,
      },
      {
        accessorKey: "retail_price",
        header: "Розница",
        cell: (info) => <span className="mono">{formatMoney(info.getValue() as string | undefined)} ₽</span>,
      },
    ];
    if (showPurchase) {
      base.splice(6, 0, {
        accessorKey: "purchase_price",
        header: "Закупка",
        cell: (info) => (
          <span className="mono muted">{formatMoney(info.getValue() as string | undefined)} ₽</span>
        ),
      });
    }
    return base;
  }, [showPurchase]);

  return (
    <>
      <div className="page-head">
        <div>
          <h2>Остатки</h2>
          <p>
            Текущий баланс по складам. Наличие — всё, что лежит на складе; доступно — можно
            продать; резерв заказов — зарезервировано под конкретные заказы.
          </p>
        </div>
        <div className="page-actions">
          <button className="button button-secondary" type="button" onClick={() => void load()}>
            <Icon name="refresh" />
            Обновить
          </button>
        </div>
      </div>

      <ErrorBanner message={error} />
      {loading && <div className="loading-line" />}

      <div className="summary-strip">
        <div className="summary-item">
          <span className="label">Позиций с остатком</span>
          <strong className="value">{summary.positions}</strong>
          <span className="hint">уникальных товаров</span>
        </div>
        <div className="summary-item">
          <span className="label">Всего на складах</span>
          <strong className="value">{summary.onHand}</strong>
          <span className="hint">единиц</span>
        </div>
        <div className="summary-item">
          <span className="label">Доступно к продаже</span>
          <strong className="value">{summary.available}</strong>
          <span className="hint">единиц</span>
        </div>
        <div className="summary-item">
          <span className="label">Резерв заказов</span>
          <strong className="value">{summary.orders}</strong>
          <span className="hint">единиц</span>
        </div>
      </div>

      <div className="toolbar">
        <label className="field grow">
          <span>Склад</span>
          <select
            className="select"
            value={warehouseId}
            onChange={(event) => setWarehouseId(event.target.value)}
          >
            <option value="">Все склады</option>
            {warehouses.map((warehouse) => (
              <option key={warehouse.id} value={warehouse.id}>
                {warehouse.name} {warehouse.is_active ? "" : "(отключён)"}
              </option>
            ))}
          </select>
        </label>
      </div>

      <DataTable
        columns={columns}
        data={items}
        empty={loading ? "Загрузка…" : "Остатков пока нет. Создайте приход, чтобы товар появился на складе."}
      />
    </>
  );
}
