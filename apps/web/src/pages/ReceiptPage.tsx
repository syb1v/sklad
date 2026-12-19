import { useCallback, useEffect, useMemo, useState, type FormEvent } from "react";
import type { ColumnDef, StockFeatures } from "@tanstack/react-table";
import {
  api,
  errorText,
  formatDateTime,
  formatMoney,
  newIdempotencyKey,
  type Page,
  type Product,
  type StockDocument,
  type Warehouse,
} from "../api";
import { DataTable, ErrorBanner, Icon, Notice } from "../components";

interface ReceiptLineDraft {
  key: number;
  productId: string;
  qty: string;
  unitPrice: string;
}

let draftKey = 1;
function emptyLine(): ReceiptLineDraft {
  return { key: draftKey++, productId: "", qty: "1", unitPrice: "0.00" };
}

export function ReceiptPage() {
  const [warehouses, setWarehouses] = useState<Warehouse[]>([]);
  const [products, setProducts] = useState<Product[]>([]);
  const [documents, setDocuments] = useState<StockDocument[]>([]);
  const [warehouseId, setWarehouseId] = useState("");
  const [lines, setLines] = useState<ReceiptLineDraft[]>([emptyLine()]);
  const [idempotencyKey, setIdempotencyKey] = useState(newIdempotencyKey());
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const load = useCallback(async () => {
    setError(null);
    try {
      const [warehouseList, productPage, receiptPage] = await Promise.all([
        api<Warehouse[]>("/warehouses"),
        api<Page<Product>>("/products?limit=200"),
        api<Page<StockDocument>>("/receipts?limit=100"),
      ]);
      setWarehouses(warehouseList);
      setProducts(productPage.items);
      setDocuments(receiptPage.items);
      setWarehouseId((current) => current || warehouseList[0]?.id || "");
    } catch (err) {
      setError(errorText(err));
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  useEffect(() => {
    setIdempotencyKey(newIdempotencyKey());
  }, [warehouseId, lines]);

  function updateLine(key: number, patch: Partial<ReceiptLineDraft>) {
    setLines((current) =>
      current.map((line) => (line.key === key ? { ...line, ...patch } : line)),
    );
  }

  function selectProduct(key: number, productId: string) {
    const product = products.find((item) => item.id === productId);
    updateLine(key, {
      productId,
      unitPrice: product?.purchase_price ?? product?.retail_price ?? "0.00",
    });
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
        unit_price: line.unitPrice.trim(),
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
      const doc = await api<StockDocument>("/receipts", {
        idempotencyKey,
        body: { warehouse_id: warehouseId, lines: prepared },
      });
      setNotice(`Приход ${doc.id.slice(0, 8)} проведён на сумму ${formatMoney(doc.total)} ₽`);
      setLines([emptyLine()]);
      const receiptPage = await api<Page<StockDocument>>("/receipts?limit=100");
      setDocuments(receiptPage.items);
    } catch (err) {
      setError(errorText(err));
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
      {
        accessorKey: "total",
        header: "Сумма",
        cell: (info) => (
          <span className="mono">{formatMoney(info.getValue() as string | undefined)} ₽</span>
        ),
      },
    ],
    [warehouses],
  );

  return (
    <>
      <div className="page-head">
        <div>
          <h2>Приход</h2>
          <p>
            Поступление товара на склад. Каждая строка увеличивает доступный остаток и попадает
            в журнал движений.
          </p>
        </div>
      </div>

      <ErrorBanner message={error} />
      <Notice message={notice} />

      <section className="panel" style={{ marginBottom: 20 }}>
        <header className="panel-head">
          <h3>Новый приход</h3>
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
                <div className="line-row" key={line.key}>
                  <label className="field">
                    <span>Товар {index + 1}</span>
                    <select
                      className="select"
                      value={line.productId}
                      onChange={(event) => selectProduct(line.key, event.target.value)}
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
                  <label className="field">
                    <span>Закупка, ₽</span>
                    <input
                      className="input mono"
                      inputMode="decimal"
                      value={line.unitPrice}
                      onChange={(event) =>
                        updateLine(line.key, { unitPrice: event.target.value })
                      }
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
                {busy ? "Проводим…" : "Провести приход"}
              </button>
            </div>
          </form>
        </div>
      </section>

      <section>
        <div className="page-head" style={{ marginBottom: 10 }}>
          <div>
            <h3 style={{ fontSize: 20, letterSpacing: "-0.02em" }}>Последние приходы</h3>
          </div>
        </div>
        <DataTable
          columns={columns}
          data={documents}
          empty="Приходов ещё нет."
          minWidth={680}
        />
      </section>
    </>
  );
}
