import { useCallback, useEffect, useMemo, useRef, useState, type FormEvent } from "react";
import type { ColumnDef, StockFeatures } from "@tanstack/react-table";
import {
  api,
  errorText,
  formatDateTime,
  formatMoney,
  newIdempotencyKey,
  type Brand,
  type Category,
  type Page,
  type Product,
  type SearchProductResult,
  type StockDocument,
  type Warehouse,
} from "../api";
import { BarcodeScanBar } from "../BarcodeScanBar";
import { resolveBarcodeProduct } from "../barcodeLookup";
import { normalizeBarcode } from "../barcode";
import { DataTable, ErrorBanner, Icon } from "../components";
import { ProductForm } from "../ProductForm";
import { ProductPicker } from "../ProductPicker";
import { toast } from "../toast";

interface ReceiptLineDraft {
  key: number;
  product: Product | null;
  qty: string;
  unitPrice: string;
}

let draftKey = 1;
function emptyLine(): ReceiptLineDraft {
  return { key: draftKey++, product: null, qty: "1", unitPrice: "0.00" };
}

function parseQty(value: string): number {
  const parsed = Number.parseInt(value, 10);
  return Number.isFinite(parsed) && parsed > 0 ? parsed : 1;
}

function defaultPrice(product: Product): string {
  return product.purchase_price ?? product.retail_price ?? "0.00";
}

export function ReceiptPage() {
  const [warehouses, setWarehouses] = useState<Warehouse[]>([]);
  const [categories, setCategories] = useState<Category[]>([]);
  const [brands, setBrands] = useState<Brand[]>([]);
  const [documents, setDocuments] = useState<StockDocument[]>([]);
  const [warehouseId, setWarehouseId] = useState("");
  const [lines, setLinesState] = useState<ReceiptLineDraft[]>([emptyLine()]);
  const linesRef = useRef<ReceiptLineDraft[]>([]);
  const [idempotencyKey, setIdempotencyKey] = useState(newIdempotencyKey());
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [productModal, setProductModal] = useState<{ barcode: string; lineKey?: number } | null>(
    null,
  );
  const inFlight = useRef(new Set<string>());

  const setLines = useCallback(
    (next: ReceiptLineDraft[] | ((current: ReceiptLineDraft[]) => ReceiptLineDraft[])) => {
      const resolved = typeof next === "function" ? next(linesRef.current) : next;
      linesRef.current = resolved;
      setLinesState(resolved);
    },
    [],
  );

  const load = useCallback(async () => {
    setError(null);
    try {
      const [warehouseList, categoryList, brandList, receiptPage] = await Promise.all([
        api<Warehouse[]>("/warehouses"),
        api<Category[]>("/categories"),
        api<Brand[]>("/brands"),
        api<Page<StockDocument>>("/receipts?limit=100"),
      ]);
      setWarehouses(warehouseList);
      setCategories(categoryList);
      setBrands(brandList);
      setDocuments(receiptPage.items);
      setWarehouseId(
        (current) =>
          current ||
          warehouseList.find((warehouse) => warehouse.is_active)?.id ||
          warehouseList[0]?.id ||
          "",
      );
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

  function addOrIncrement(product: Product, price = defaultPrice(product)) {
    const current = linesRef.current;
    const existing = current.find((line) => line.product?.id === product.id);
    if (existing) {
      setLines(
        current.map((line) =>
          line.key === existing.key
            ? { ...line, qty: String(parseQty(line.qty) + 1) }
            : line,
        ),
      );
      toast.info(`${product.article} · ${product.name} — количество увеличено`);
      return;
    }
    const empty = current.find((line) => !line.product);
    if (empty) {
      setLines(
        current.map((line) =>
          line.key === empty.key ? { ...line, product, unitPrice: price } : line,
        ),
      );
    } else {
      setLines([...current, { key: draftKey++, product, qty: "1", unitPrice: price }]);
    }
    toast.success(`${product.article} · ${product.name} — добавлен`);
  }

  function selectLineProduct(lineKey: number, product: Product) {
    const duplicate = linesRef.current.find(
      (line) => line.key !== lineKey && line.product?.id === product.id,
    );
    if (duplicate) {
      toast.error("Этот товар уже есть в приходе");
      return;
    }
    setLines((current) =>
      current.map((line) =>
        line.key === lineKey
          ? { ...line, product, unitPrice: defaultPrice(product) }
          : line,
      ),
    );
  }

  async function handleScan(code: string) {
    const clean = normalizeBarcode(code);
    if (!clean || inFlight.current.has(clean)) return;
    inFlight.current.add(clean);
    try {
      const product = await resolveBarcodeProduct(clean, warehouseId);
      if (product) {
        addOrIncrement(product);
      } else {
        toast.info(`Штрихкод ${clean} не найден — заполните карточку нового товара`);
        setProductModal({ barcode: clean });
      }
    } catch (err) {
      toast.error(`Штрихкод ${clean}: ${errorText(err)}`);
    } finally {
      inFlight.current.delete(clean);
    }
  }

  async function submit(event: FormEvent) {
    event.preventDefault();
    setError(null);
    const prepared = lines
      .filter((line) => line.product)
      .map((line) => ({
        product_id: line.product!.id,
        qty: Number.parseInt(line.qty, 10),
        unit_price: line.unitPrice.trim(),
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
      const doc = await api<StockDocument>("/receipts", {
        idempotencyKey,
        body: { warehouse_id: warehouseId, lines: prepared },
      });
      toast.success(`Приход ${doc.id.slice(0, 8)} проведён на сумму ${formatMoney(doc.total)} ₽`);
      setLines([emptyLine()]);
      const receiptPage = await api<Page<StockDocument>>("/receipts?limit=100");
      setDocuments(receiptPage.items);
    } catch (err) {
      toast.error(errorText(err));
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
          <p>Поступление товара на склад.</p>
        </div>
      </div>

      <ErrorBanner message={error} />

      <section className="panel" style={{ marginBottom: 20 }}>
        <header className="panel-head">
          <h3>Новый приход</h3>
          <span className="badge badge-neutral">черновик</span>
        </header>
        <div className="panel-body">
          <form onSubmit={submit}>
            <div className="form-grid" style={{ maxWidth: 820, marginBottom: 16 }}>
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
              <div className="field">
                <span>Сканер штрихкода</span>
                <BarcodeScanBar
                  onDetected={(code) => void handleScan(code)}
                  disabled={busy || Boolean(productModal)}
                />
              </div>
            </div>

            <div className="line-editor">
              {lines.map((line, index) => (
                <div className="line-row" key={line.key}>
                  <div className="field">
                    <span>Товар {index + 1}</span>
                    <div className="picker-row">
                      <ProductPicker
                        value={line.product}
                        warehouseId={warehouseId}
                        onSelect={(product) => selectLineProduct(line.key, product)}
                      />
                      <button
                        className="button button-secondary button-small"
                        type="button"
                        onClick={() => setProductModal({ barcode: "", lineKey: line.key })}
                      >
                        <Icon name="plus" />
                        Новый
                      </button>
                    </div>
                  </div>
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
              <button
                className="button button-primary"
                type="submit"
                disabled={busy || !lines.some((line) => line.product)}
              >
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

      {productModal && (
        <ProductForm
          product={null}
          categories={categories}
          brands={brands}
          initialBarcode={productModal.barcode}
          onClose={() => setProductModal(null)}
          onSaved={(created) => {
            const lineKey = productModal.lineKey;
            setProductModal(null);
            toast.success("Товар создан");
            if (lineKey !== undefined) {
              selectLineProduct(lineKey, created);
            } else {
              addOrIncrement(created);
            }
          }}
        />
      )}
    </>
  );
}
