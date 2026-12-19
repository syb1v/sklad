import { useCallback, useEffect, useMemo, useState, type FormEvent } from "react";
import type { ColumnDef, StockFeatures } from "@tanstack/react-table";
import {
  api,
  errorText,
  formatDateTime,
  newIdempotencyKey,
  type Me,
  type Page,
  type Product,
  type TransferView,
  type Warehouse,
} from "../api";
import { DataTable, ErrorBanner, Icon, Notice } from "../components";

interface TransferLineDraft {
  key: number;
  productId: string;
  qty: string;
}

let transferLineKey = 1;
function emptyLine(): TransferLineDraft {
  return { key: transferLineKey++, productId: "", qty: "1" };
}

export function TransfersPage({ user }: { user: Me }) {
  const canCreate = user.role !== "cashier";
  const [warehouses, setWarehouses] = useState<Warehouse[]>([]);
  const [products, setProducts] = useState<Product[]>([]);
  const [transfers, setTransfers] = useState<TransferView[]>([]);
  const [fromWarehouseId, setFromWarehouseId] = useState("");
  const [toWarehouseId, setToWarehouseId] = useState("");
  const [comment, setComment] = useState("");
  const [lines, setLines] = useState<TransferLineDraft[]>([emptyLine()]);
  const [idempotencyKey, setIdempotencyKey] = useState(newIdempotencyKey());
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const load = useCallback(async () => {
    setError(null);
    try {
      const [warehouseList, productPage, transferPage] = await Promise.all([
        api<Warehouse[]>("/warehouses"),
        api<Page<Product>>("/products?limit=200"),
        api<Page<TransferView>>("/transfers?limit=100"),
      ]);
      const active = warehouseList.filter((warehouse) => warehouse.is_active);
      setWarehouses(active);
      setProducts(productPage.items);
      setTransfers(transferPage.items);
      setFromWarehouseId((current) => current || active[0]?.id || "");
      setToWarehouseId((current) => current || active[1]?.id || "");
    } catch (err) {
      setError(errorText(err));
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  useEffect(() => {
    setIdempotencyKey(newIdempotencyKey());
  }, [fromWarehouseId, toWarehouseId, comment, lines]);

  function updateLine(key: number, patch: Partial<TransferLineDraft>) {
    setLines((current) =>
      current.map((line) => (line.key === key ? { ...line, ...patch } : line)),
    );
  }

  async function submit(event: FormEvent) {
    event.preventDefault();
    setError(null);
    setNotice(null);
    if (!fromWarehouseId || !toWarehouseId) {
      setError("Выберите склады");
      return;
    }
    if (fromWarehouseId === toWarehouseId) {
      setError("Склад-получатель должен отличаться от склада-источника");
      return;
    }
    const prepared = lines
      .filter((line) => line.productId)
      .map((line) => ({
        product_id: line.productId,
        qty: Number.parseInt(line.qty, 10),
      }));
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
      const transfer = await api<TransferView>("/transfers", {
        idempotencyKey,
        body: {
          from_warehouse_id: fromWarehouseId,
          to_warehouse_id: toWarehouseId,
          comment: comment.trim() || null,
          lines: prepared,
        },
      });
      setNotice(
        `Перемещение ${transfer.id.slice(0, 8)}: ${transfer.from_warehouse_name} → ${transfer.to_warehouse_name}, ${transfer.total_qty} шт.`,
      );
      setLines([emptyLine()]);
      setComment("");
      const transferPage = await api<Page<TransferView>>("/transfers?limit=100");
      setTransfers(transferPage.items);
    } catch (err) {
      setError(errorText(err));
    } finally {
      setBusy(false);
    }
  }

  const columns = useMemo<ColumnDef<StockFeatures, TransferView>[]>(
    () => [
      {
        accessorKey: "created_at",
        header: "Дата",
        cell: (info) => (
          <span className="mono">{formatDateTime(String(info.getValue() ?? ""))}</span>
        ),
      },
      {
        id: "route",
        header: "Откуда → куда",
        cell: ({ row }) => (
          <>
            <div className="cell-title">
              {row.original.from_warehouse_name} → {row.original.to_warehouse_name}
            </div>
            {row.original.comment && <div className="cell-sub">{row.original.comment}</div>}
          </>
        ),
      },
      {
        id: "contents",
        header: "Состав",
        cell: ({ row }) => {
          const first = row.original.lines[0];
          return (
            <>
              <div>{first ? `${first.article} · ${first.name}` : "—"}</div>
              <div className="cell-sub">
                {row.original.lines.length} поз. · {row.original.total_qty} шт.
              </div>
            </>
          );
        },
      },
    ],
    [],
  );

  return (
    <>
      <div className="page-head">
        <div>
          <h2>Перемещения между складами</h2>
          <p>
            Атомарное перемещение доступного остатка: списание со склада-источника и оприходование
            на целевой склад в одной операции. Общий остаток компании не меняется.
          </p>
        </div>
      </div>

      <ErrorBanner message={error} />
      <Notice message={notice} />

      {canCreate && (
        <section className="panel" style={{ marginBottom: 20 }}>
          <header className="panel-head">
            <h3>Новое перемещение</h3>
            <span className="badge badge-neutral">черновик</span>
          </header>
          <div className="panel-body">
            {warehouses.length < 2 && (
              <div className="banner banner-error">
                Нужно минимум два активных склада. Добавьте склад в разделе «Настройки → Склады».
              </div>
            )}
            <form onSubmit={submit}>
              <div className="form-grid" style={{ maxWidth: 760, marginBottom: 16 }}>
                <label className="field">
                  <span>Откуда</span>
                  <select
                    className="select"
                    value={fromWarehouseId}
                    onChange={(event) => setFromWarehouseId(event.target.value)}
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
                  <span>Куда</span>
                  <select
                    className="select"
                    value={toWarehouseId}
                    onChange={(event) => setToWarehouseId(event.target.value)}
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
                <label className="field span-2">
                  <span>Комментарий</span>
                  <input
                    className="input"
                    value={comment}
                    onChange={(event) => setComment(event.target.value)}
                    placeholder="Необязательно"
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
                        onChange={(event) =>
                          updateLine(line.key, { productId: event.target.value })
                        }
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
                      onClick={() =>
                        setLines((current) => current.filter((item) => item.key !== line.key))
                      }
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
                  onClick={() => setLines((current) => [...current, emptyLine()])}
                >
                  <Icon name="plus" />
                  Ещё строка
                </button>
                <button
                  className="button button-primary"
                  type="submit"
                  disabled={busy || warehouses.length < 2}
                >
                  {busy ? "Перемещаем…" : "Переместить"}
                </button>
              </div>
            </form>
          </div>
        </section>
      )}

      <section>
        <div className="page-head" style={{ marginBottom: 10 }}>
          <div>
            <h3 style={{ fontSize: 20, letterSpacing: "-0.02em" }}>Последние перемещения</h3>
          </div>
        </div>
        <DataTable
          columns={columns}
          data={transfers}
          empty="Перемещений ещё нет."
          minWidth={700}
        />
      </section>
    </>
  );
}
