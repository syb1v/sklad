import { useCallback, useEffect, useMemo, useState, type FormEvent } from "react";
import type { ColumnDef, StockFeatures } from "@tanstack/react-table";
import {
  api,
  errorText,
  formatDateTime,
  newIdempotencyKey,
  type Page,
  type Product,
  type StockDocument,
  type Warehouse,
} from "../api";
import { DataTable, ErrorBanner, Icon, Notice } from "../components";
import { enqueueOffline, getCachedCatalog, isNetworkError } from "../offline";

interface WriteoffLineDraft {
  key: number;
  productId: string;
  qty: string;
}

let writeoffKey = 1;
function emptyLine(): WriteoffLineDraft {
  return { key: writeoffKey++, productId: "", qty: "1" };
}

export function WriteoffPage() {
  const [warehouses, setWarehouses] = useState<Warehouse[]>([]);
  const [products, setProducts] = useState<Product[]>([]);
  const [documents, setDocuments] = useState<StockDocument[]>([]);
  const [warehouseId, setWarehouseId] = useState("");
  const [lines, setLines] = useState<WriteoffLineDraft[]>([emptyLine()]);
  const [idempotencyKey, setIdempotencyKey] = useState(newIdempotencyKey());
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const load = useCallback(async () => {
    setError(null);
    try {
      const [warehouseList, productPage, docPage] = await Promise.all([
        api<Warehouse[]>("/warehouses"),
        api<Page<Product>>("/products?limit=200"),
        api<Page<StockDocument>>("/writeoffs?limit=100"),
      ]);
      setWarehouses(warehouseList);
      setProducts(productPage.items);
      setDocuments(docPage.items);
      setWarehouseId((current) => current || warehouseList[0]?.id || "");
    } catch (err) {
      if (isNetworkError(err)) {
        const cached = await getCachedCatalog();
        if (cached.warehouses.length > 0 || cached.products.length > 0) {
          setWarehouses(cached.warehouses);
          setProducts(cached.products);
          setWarehouseId((current) => current || cached.warehouses[0]?.id || "");
          setNotice("Нет сети: работаем с офлайн-кэшем каталога");
          return;
        }
      }
      setError(errorText(err));
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  useEffect(() => {
    setIdempotencyKey(newIdempotencyKey());
  }, [warehouseId, lines]);

  function updateLine(key: number, patch: Partial<WriteoffLineDraft>) {
    setLines((current) =>
      current.map((line) => (line.key === key ? { ...line, ...patch } : line)),
    );
  }

  async function submit(event: FormEvent) {
    event.preventDefault();
    setError(null);
    setNotice(null);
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
      setError("Добавьте хотя бы одну строку с товаром");
      return;
    }
    if (prepared.some((line) => !Number.isInteger(line.qty) || line.qty <= 0)) {
      setError("Количество должно быть целым положительным числом");
      return;
    }
    setBusy(true);
    try {
      const doc = await api<StockDocument>("/writeoffs", {
        idempotencyKey,
        body: { warehouse_id: warehouseId, lines: prepared },
      });
      setNotice(`Списание ${doc.id.slice(0, 8)} проведено`);
      setLines([emptyLine()]);
      const docPage = await api<Page<StockDocument>>("/writeoffs?limit=100");
      setDocuments(docPage.items);
    } catch (err) {
      if (isNetworkError(err)) {
        const op = await enqueueOffline("writeoff", {
          warehouse_id: warehouseId,
          lines: prepared,
        });
        setNotice(
          `Нет сети: списание поставлено в офлайн-очередь (#${op.sequence}). При нехватке остатка сервер его отклонит.`,
        );
        setLines([emptyLine()]);
      } else {
        setError(errorText(err));
      }
    } finally {
      setBusy(false);
    }
  }

  const columns = useMemo<ColumnDef<StockFeatures, StockDocument>[]>(
    () => [
      {
        accessorKey: "created_at",
        header: "Дата",
        cell: (info) => <span className="mono">{formatDateTime(String(info.getValue() ?? ""))}</span>,
      },
      {
        id: "warehouse",
        header: "Склад",
        cell: ({ row }) =>
          warehouses.find((warehouse) => warehouse.id === row.original.warehouse_id)?.name ?? "—",
      },
      {
        id: "contents",
        header: "Состав",
        cell: ({ row }) => {
          const totalQty = row.original.lines.reduce((sum, line) => sum + line.qty, 0);
          const first = row.original.lines[0];
          return (
            <>
              <div>{first ? `${first.article} · ${first.model}` : "—"}</div>
              <div className="cell-sub">
                {row.original.lines.length} поз. · {totalQty} шт.
              </div>
            </>
          );
        },
      },
    ],
    [warehouses],
  );

  return (
    <>
      <div className="page-head">
        <div>
          <h2>Списание</h2>
          <p>
            Уменьшение доступного остатка без продажи: бой, утрата, внутренние нужды. Списать
            больше, чем доступно, система не даст.
          </p>
        </div>
      </div>

      <ErrorBanner message={error} />
      <Notice message={notice} />

      <section className="panel" style={{ marginBottom: 20 }}>
        <header className="panel-head">
          <h3>Новое списание</h3>
          <span className="badge badge-neutral">черновик</span>
        </header>
        <div className="panel-body">
          <form onSubmit={submit}>
            <div className="form-grid" style={{ maxWidth: 720, marginBottom: 16 }}>
              <label className="field span-2">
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
                          {product.article} · {product.model}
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
                    onClick={() => setLines((current) => current.filter((item) => item.key !== line.key))}
                    disabled={lines.length === 1}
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
              <button className="button button-primary" type="submit" disabled={busy}>
                {busy ? "Проводим…" : "Провести списание"}
              </button>
            </div>
          </form>
        </div>
      </section>

      <section>
        <div className="page-head" style={{ marginBottom: 10 }}>
          <div>
            <h3 style={{ fontSize: 20, letterSpacing: "-0.02em" }}>Последние списания</h3>
          </div>
        </div>
        <DataTable columns={columns} data={documents} empty="Списаний ещё нет." minWidth={640} />
      </section>
    </>
  );
}
