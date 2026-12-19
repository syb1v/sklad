import { useCallback, useEffect, useMemo, useState, type FormEvent } from "react";
import type { ColumnDef, StockFeatures } from "@tanstack/react-table";
import {
  api,
  errorText,
  formatDateTime,
  formatMoney,
  newIdempotencyKey,
  type Me,
  type Order,
  type Page,
  type Product,
  type Warehouse,
} from "../api";
import { DataTable, ErrorBanner, Icon, Modal, Notice } from "../components";
import { enqueueOffline, getCachedCatalog, isNetworkError } from "../offline";

const PAYMENTS: Array<[string, string]> = [
  ["cash", "Наличные"],
  ["crypto", "Крипта"],
  ["other", "Другое"],
];

export function OrdersPage({ user }: { user: Me }) {
  const canWrite = user.role === "admin" || user.role === "manager";
  const canFulfill = user.role === "admin" || user.role === "manager" || user.role === "cashier";
  const [orders, setOrders] = useState<Order[]>([]);
  const [warehouses, setWarehouses] = useState<Warehouse[]>([]);
  const [products, setProducts] = useState<Product[]>([]);
  const [status, setStatus] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [creating, setCreating] = useState(false);
  const [fulfilling, setFulfilling] = useState<Order | null>(null);
  const [busyId, setBusyId] = useState<string | null>(null);

  const load = useCallback(async () => {
    setError(null);
    try {
      const params = new URLSearchParams({ limit: "100" });
      if (status) params.set("status", status);
      const [ordersPage, warehouseList, productPage] = await Promise.all([
        api<Page<Order>>(`/orders?${params}`),
        api<Warehouse[]>("/warehouses"),
        api<Page<Product>>("/products?limit=200"),
      ]);
      setOrders(ordersPage.items);
      setWarehouses(warehouseList);
      setProducts(productPage.items);
    } catch (err) {
      if (isNetworkError(err)) {
        const cached = await getCachedCatalog();
        setWarehouses(cached.warehouses);
        setProducts(cached.products);
        setOrders(status && status !== "reserved" ? [] : cached.reservedOrders);
        setNotice("Нет сети: показаны зарезервированные заказы из офлайн-кэша");
        return;
      }
      setError(errorText(err));
    }
  }, [status]);

  useEffect(() => {
    void load();
  }, [load]);

  async function cancelOrder(order: Order) {
    setBusyId(order.id);
    setError(null);
    setNotice(null);
    try {
      await api<Order>(`/orders/${order.id}/cancel`, { method: "POST" });
      setNotice("Заказ отменён, резерв возвращён в доступный остаток");
      await load();
    } catch (err) {
      setError(errorText(err));
    } finally {
      setBusyId(null);
    }
  }

  const warehouseName = (id: string) =>
    warehouses.find((warehouse) => warehouse.id === id)?.name ?? "—";

  const columns = useMemo<ColumnDef<StockFeatures, Order>[]>(
    () => [
      {
        accessorKey: "created_at",
        header: "Создан",
        cell: (info) => (
          <span className="mono">{formatDateTime(String(info.getValue() ?? ""))}</span>
        ),
      },
      {
        id: "status",
        header: "Статус",
        cell: ({ row }) => {
          const labels: Record<string, string> = {
            reserved: "Зарезервирован",
            fulfilled: "Выдан",
            cancelled: "Отменён",
          };
          const classes: Record<string, string> = {
            reserved: "badge-warn",
            fulfilled: "badge-ok",
            cancelled: "badge-neutral",
          };
          return (
            <span className={`badge ${classes[row.original.status] ?? "badge-neutral"}`}>
              {labels[row.original.status] ?? row.original.status}
            </span>
          );
        },
      },
      {
        id: "contents",
        header: "Состав",
        cell: ({ row }) => {
          const qty = row.original.lines.reduce((sum, line) => sum + line.qty, 0);
          const first = row.original.lines[0];
          return (
            <>
              <div>{first ? `${first.article} · ${first.name}` : "—"}</div>
              <div className="cell-sub">
                {row.original.lines.length} поз. · {qty} шт. · {warehouseName(row.original.warehouse_id)}
              </div>
              {row.original.external_ref && (
                <div className="cell-sub mono">ref: {row.original.external_ref}</div>
              )}
            </>
          );
        },
      },
      {
        accessorKey: "total",
        header: "Сумма",
        cell: (info) => (
          <span className="mono">{formatMoney(info.getValue() as string | undefined)} ₽</span>
        ),
      },
      {
        id: "payment",
        header: "Оплата",
        cell: ({ row }) =>
          row.original.payment_method ? (
            <span className="badge badge-info">{row.original.payment_method}</span>
          ) : (
            <span className="muted">—</span>
          ),
      },
      {
        id: "actions",
        header: "",
        cell: ({ row }) =>
          row.original.status === "reserved" ? (
            <div className="actions-cell" style={{ display: "flex", gap: 6, justifyContent: "flex-end" }}>
              {canFulfill && (
                <button
                  className="button button-primary button-small"
                  type="button"
                  onClick={() => setFulfilling(row.original)}
                  disabled={busyId === row.original.id}
                >
                  Выдать
                </button>
              )}
              {canWrite && (
                <button
                  className="button button-ghost button-small"
                  type="button"
                  onClick={() => void cancelOrder(row.original)}
                  disabled={busyId === row.original.id}
                >
                  Отменить
                </button>
              )}
            </div>
          ) : null,
      },
    ],
    [busyId, canFulfill, canWrite, warehouses],
  );

  return (
    <>
      <div className="page-head">
        <div>
          <h2>Заказы</h2>
          <p>
            Заказ из внешнего бота или приложения сразу резервирует товар под выдачу. Резерв
            держится до выдачи или ручной отмены — без автоистечения.
          </p>
        </div>
        {canWrite && (
          <div className="page-actions">
            <button className="button button-primary" type="button" onClick={() => setCreating(true)}>
              <Icon name="plus" />
              Новый заказ
            </button>
          </div>
        )}
      </div>

      <ErrorBanner message={error} />
      <Notice message={notice} />

      <div className="toolbar">
        <div className="segmented">
          {[
            ["", "Все"],
            ["reserved", "Зарезервированные"],
            ["fulfilled", "Выданные"],
            ["cancelled", "Отменённые"],
          ].map(([value, label]) => (
            <button
              key={value}
              type="button"
              className={status === value ? "active" : ""}
              onClick={() => setStatus(value)}
            >
              {label}
            </button>
          ))}
        </div>
        <button className="button button-secondary" type="button" onClick={() => void load()}>
          <Icon name="refresh" />
          Обновить
        </button>
      </div>

      <DataTable columns={columns} data={orders} empty="Заказов пока нет." minWidth={880} />

      {creating && (
        <CreateOrderModal
          warehouses={warehouses}
          products={products}
          onClose={() => setCreating(false)}
          onCreated={() => {
            setCreating(false);
            setNotice("Заказ создан, товар зарезервирован");
            void load();
          }}
        />
      )}
      {fulfilling && (
        <FulfillModal
          order={fulfilling}
          onClose={() => setFulfilling(null)}
          onDone={() => {
            setFulfilling(null);
            setNotice("Заказ выдан, продажа проведена");
            void load();
          }}
          onQueued={() => {
            const orderId = fulfilling.id;
            setFulfilling(null);
            setOrders((current) => current.filter((order) => order.id !== orderId));
            setNotice("Нет сети: выдача заказа поставлена в офлайн-очередь");
          }}
        />
      )}
    </>
  );
}

interface OrderDraftLine {
  key: number;
  productId: string;
  qty: string;
}

let orderLineKey = 1;
function emptyOrderLine(): OrderDraftLine {
  return { key: orderLineKey++, productId: "", qty: "1" };
}

function CreateOrderModal({
  warehouses,
  products,
  onClose,
  onCreated,
}: {
  warehouses: Warehouse[];
  products: Product[];
  onClose: () => void;
  onCreated: () => void;
}) {
  const [warehouseId, setWarehouseId] = useState(warehouses[0]?.id ?? "");
  const [externalRef, setExternalRef] = useState("");
  const [comment, setComment] = useState("");
  const [lines, setLines] = useState<OrderDraftLine[]>([emptyOrderLine()]);
  const [idempotencyKey, setIdempotencyKey] = useState(newIdempotencyKey());
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    setIdempotencyKey(newIdempotencyKey());
  }, [warehouseId, externalRef, comment, lines]);

  function updateLine(key: number, patch: Partial<OrderDraftLine>) {
    setLines((current) =>
      current.map((line) => (line.key === key ? { ...line, ...patch } : line)),
    );
  }

  async function submit(event: FormEvent) {
    event.preventDefault();
    setError(null);
    const prepared = lines
      .filter((line) => line.productId)
      .map((line) => ({
        product_id: line.productId,
        qty: Number.parseInt(line.qty, 10),
      }));
    if (!warehouseId) {
      setError("Выберите склад");
      return;
    }
    if (prepared.length === 0) {
      setError("Добавьте хотя бы один товар");
      return;
    }
    if (prepared.some((line) => !Number.isInteger(line.qty) || line.qty <= 0)) {
      setError("Количество должно быть целым положительным числом");
      return;
    }
    setBusy(true);
    try {
      await api<Order>("/orders", {
        idempotencyKey,
        body: {
          warehouse_id: warehouseId,
          external_ref: externalRef.trim() || null,
          comment: comment.trim() || null,
          lines: prepared,
        },
      });
      onCreated();
    } catch (err) {
      setError(errorText(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <Modal title="Новый заказ" onClose={onClose} wide>
      <form onSubmit={submit} className="stack">
        <ErrorBanner message={error} />
        <div className="form-grid">
          <label className="field">
            <span>Склад</span>
            <select
              className="select"
              value={warehouseId}
              onChange={(event) => setWarehouseId(event.target.value)}
              required
            >
              <option value="">Выберите склад</option>
              {warehouses.map((warehouse) => (
                <option key={warehouse.id} value={warehouse.id}>
                  {warehouse.name}
                </option>
              ))}
            </select>
          </label>
          <label className="field">
            <span>Внешний номер (из бота)</span>
            <input
              className="input mono"
              value={externalRef}
              onChange={(event) => setExternalRef(event.target.value)}
              placeholder="order-123"
            />
          </label>
          <label className="field span-2">
            <span>Комментарий</span>
            <input
              className="input"
              value={comment}
              onChange={(event) => setComment(event.target.value)}
            />
          </label>
        </div>
        <div className="line-editor">
          {lines.map((line, index) => (
            <div className="line-row qty-only" key={line.key}>
              <label className="field">
                <span>Товар {index + 1}</span>
                <select
                  className="select"
                  value={line.productId}
                  onChange={(event) => updateLine(line.key, { productId: event.target.value })}
                >
                  <option value="">Выберите товар</option>
                  {products.map((product) => (
                    <option key={product.id} value={product.id}>
                      {product.article} · {product.name}
                    </option>
                  ))}
                </select>
              </label>
              <label className="field">
                <span>Кол-во</span>
                <input
                  className="input mono"
                  inputMode="numeric"
                  value={line.qty}
                  onChange={(event) => updateLine(line.key, { qty: event.target.value })}
                  required
                />
              </label>
              <button
                className="button button-ghost button-small"
                type="button"
                disabled={lines.length === 1}
                onClick={() => setLines((current) => current.filter((item) => item.key !== line.key))}
              >
                Убрать
              </button>
            </div>
          ))}
        </div>
        <div className="form-actions" style={{ justifyContent: "space-between" }}>
          <button
            className="button button-secondary"
            type="button"
            onClick={() => setLines((current) => [...current, emptyOrderLine()])}
          >
            <Icon name="plus" />
            Ещё строка
          </button>
          <button className="button button-primary" type="submit" disabled={busy}>
            {busy ? "Резервируем…" : "Создать и зарезервировать"}
          </button>
        </div>
      </form>
    </Modal>
  );
}

function FulfillModal({
  order,
  onClose,
  onDone,
  onQueued,
}: {
  order: Order;
  onClose: () => void;
  onDone: () => void;
  onQueued: () => void;
}) {
  const [paymentMethod, setPaymentMethod] = useState("cash");
  const [paymentNote, setPaymentNote] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  async function submit(event: FormEvent) {
    event.preventDefault();
    setBusy(true);
    setError(null);
    try {
      await api<Order>(`/orders/${order.id}/fulfill`, {
        method: "POST",
        body: { payment_method: paymentMethod, payment_note: paymentNote.trim() || null },
      });
      onDone();
    } catch (err) {
      if (isNetworkError(err)) {
        await enqueueOffline("order_fulfill", {
          order_id: order.id,
          payment_method: paymentMethod,
          payment_note: paymentNote.trim() || null,
        });
        onQueued();
      } else {
        setError(errorText(err));
      }
    } finally {
      setBusy(false);
    }
  }

  return (
    <Modal title="Выдать заказ" onClose={onClose}>
      <form onSubmit={submit} className="stack">
        <ErrorBanner message={error} />
        <div className="panel" style={{ padding: 12 }}>
          {order.lines.map((line) => (
            <div className="simple-row" key={line.line_no}>
              <span>
                {line.article} · {line.name}
              </span>
              <span className="mono">
                {line.qty} × {formatMoney(line.unit_price)} ₽
              </span>
            </div>
          ))}
          <div className="cart-total">
            <span>К оплате</span>
            <strong style={{ fontSize: 22 }}>{formatMoney(order.total)} ₽</strong>
          </div>
        </div>
        <div className="field">
          <span>Способ оплаты</span>
          <div className="segmented">
            {PAYMENTS.map(([value, label]) => (
              <button
                key={value}
                type="button"
                className={paymentMethod === value ? "active" : ""}
                onClick={() => setPaymentMethod(value)}
              >
                {label}
              </button>
            ))}
          </div>
        </div>
        <label className="field">
          <span>Комментарий</span>
          <input
            className="input"
            value={paymentNote}
            onChange={(event) => setPaymentNote(event.target.value)}
            placeholder="Необязательно"
          />
        </label>
        <div className="form-actions">
          <button className="button button-secondary" type="button" onClick={onClose}>
            Отмена
          </button>
          <button className="button button-primary" type="submit" disabled={busy}>
            {busy ? "Выдаём…" : "Выдать и провести продажу"}
          </button>
        </div>
      </form>
    </Modal>
  );
}
