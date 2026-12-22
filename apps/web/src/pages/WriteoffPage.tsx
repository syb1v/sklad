import { useCallback, useEffect, useMemo, useRef, useState, type FormEvent } from "react";
import type { ColumnDef, StockFeatures } from "@tanstack/react-table";
import {
  api,
  errorText,
  formatDateTime,
  newIdempotencyKey,
  type Page,
  type Product,
  type SearchProductResult,
  type StockDocument,
  type Warehouse,
} from "../api";
import { BarcodeScanBar } from "../BarcodeScanBar";
import { normalizeBarcode } from "../barcode";
import { resolveBarcodeProduct } from "../barcodeLookup";
import { DataTable, ErrorBanner, Icon } from "../components";
import { ProductPicker } from "../ProductPicker";
import { fetchProductAvailability } from "../productAvailability";
import { enqueueOffline, getCachedCatalog, isNetworkError } from "../offline";
import { toast } from "../toast";

interface WriteoffLineDraft {
  key: number;
  product: Product | null;
  qty: string;
  availableQty: number | null;
}

let writeoffKey = 1;
function emptyLine(): WriteoffLineDraft {
  return { key: writeoffKey++, product: null, qty: "1", availableQty: null };
}

function parseQty(value: string): number {
  const parsed = Number.parseInt(value, 10);
  return Number.isFinite(parsed) && parsed > 0 ? parsed : 1;
}

export function WriteoffPage() {
  const [warehouses, setWarehouses] = useState<Warehouse[]>([]);
  const [documents, setDocuments] = useState<StockDocument[]>([]);
  const [warehouseId, setWarehouseId] = useState("");
  const [lines, setLinesState] = useState<WriteoffLineDraft[]>([emptyLine()]);
  const linesRef = useRef<WriteoffLineDraft[]>([]);
  const [idempotencyKey, setIdempotencyKey] = useState(newIdempotencyKey());
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const inFlight = useRef(new Set<string>());

  const setLines = useCallback(
    (
      next:
        | WriteoffLineDraft[]
        | ((current: WriteoffLineDraft[]) => WriteoffLineDraft[]),
    ) => {
      const resolved = typeof next === "function" ? next(linesRef.current) : next;
      linesRef.current = resolved;
      setLinesState(resolved);
    },
    [],
  );

  const load = useCallback(async () => {
    setError(null);
    try {
      const [warehouseList, docPage] = await Promise.all([
        api<Warehouse[]>("/warehouses"),
        api<Page<StockDocument>>("/writeoffs?limit=100"),
      ]);
      setWarehouses(warehouseList);
      setDocuments(docPage.items);
      setWarehouseId(
        (current) =>
          current ||
          warehouseList.find((warehouse) => warehouse.is_active)?.id ||
          warehouseList[0]?.id ||
          "",
      );
    } catch (err) {
      if (isNetworkError(err)) {
        const cached = await getCachedCatalog();
        if (cached.warehouses.length > 0) {
          setWarehouses(cached.warehouses);
          setWarehouseId((current) => current || cached.warehouses[0]?.id || "");
          toast.warning("Нет связи — показаны сохранённые данные");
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

  function addOrIncrement(product: Product, availableQty: number) {
    if (availableQty <= 0) {
      toast.error(`${product.article} · ${product.name}: нет в наличии на складе`);
      return;
    }
    const current = linesRef.current;
    const existing = current.find((line) => line.product?.id === product.id);
    if (existing) {
      const currentQty = Number.parseInt(existing.qty, 10) || 0;
      if (currentQty >= availableQty) {
        toast.error(`${product.article} · ${product.name}: доступно только ${availableQty} шт.`);
        return;
      }
      setLines(
        current.map((line) =>
          line.key === existing.key
            ? {
                ...line,
                qty: String(Math.min(currentQty + 1, availableQty)),
                availableQty,
              }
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
          line.key === empty.key
            ? { ...line, product, qty: "1", availableQty }
            : line,
        ),
      );
    } else {
      setLines([
        ...current,
        { key: writeoffKey++, product, qty: "1", availableQty },
      ]);
    }
    toast.success(`${product.article} · ${product.name} — добавлен`);
  }

  function selectLineProduct(lineKey: number, product: SearchProductResult) {
    const availableQty = product.available_qty ?? 0;
    if (availableQty <= 0) {
      toast.error(`${product.article} · ${product.name}: нет в наличии на складе`);
      return;
    }
    const duplicate = linesRef.current.find(
      (line) => line.key !== lineKey && line.product?.id === product.id,
    );
    if (duplicate) {
      toast.error("Этот товар уже есть в списании");
      return;
    }
    setLines((current) =>
      current.map((line) =>
        line.key === lineKey ? { ...line, product, qty: "1", availableQty } : line,
      ),
    );
  }

  async function handleScan(code: string) {
    const clean = normalizeBarcode(code);
    if (!clean || inFlight.current.has(clean)) return;
    if (!warehouseId) {
      toast.error("Сначала выберите склад");
      return;
    }
    inFlight.current.add(clean);
    try {
      const product = await resolveBarcodeProduct(clean, warehouseId);
      if (!product) {
        toast.error(`Товар со штрихкодом ${clean} не найден`);
        return;
      }
      addOrIncrement(product, product.available_qty ?? 0);
    } catch (err) {
      toast.error(`Штрихкод ${clean}: ${errorText(err)}`);
    } finally {
      inFlight.current.delete(clean);
    }
  }

  async function changeWarehouse(nextWarehouseId: string) {
    setWarehouseId(nextWarehouseId);
    if (!nextWarehouseId || linesRef.current.every((line) => !line.product)) return;
    const current = linesRef.current;
    const entries = await Promise.all(
      current.map(async (line) => {
        if (!line.product) return null;
        const available = await fetchProductAvailability(line.product.id, nextWarehouseId);
        return [line.product.id, available] as const;
      }),
    );
    const availability = new Map(
      entries.filter(
        (entry): entry is readonly [string, number | null] => entry !== null,
      ),
    );
    let removed = 0;
    setLines((existing) =>
      existing
        .map((line) => {
          if (!line.product) return line;
          const available = availability.get(line.product.id);
          if (available == null) return line;
          const qty = Math.min(parseQty(line.qty), available);
          if (available <= 0 || qty <= 0) removed += 1;
          return { ...line, qty: String(Math.max(qty, 1)), availableQty: available };
        })
        .filter((line) => !line.product || (line.availableQty ?? 0) > 0),
    );
    if (removed > 0) {
      toast.warning("Часть товаров недоступна на выбранном складе и убрана из списания");
    }
  }

  async function submit(event: FormEvent) {
    event.preventDefault();
    setError(null);
    const selected = lines.filter((line) => line.product);
    const prepared = selected.map((line) => ({
      product_id: line.product!.id,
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
    if (
      selected.some(
        (line) =>
          line.availableQty != null &&
          Number.parseInt(line.qty, 10) > line.availableQty,
      )
    ) {
      setError("Количество больше доступного остатка");
      return;
    }
    setBusy(true);
    try {
      const doc = await api<StockDocument>("/writeoffs", {
        idempotencyKey,
        body: { warehouse_id: warehouseId, lines: prepared },
      });
      toast.success(`Списание ${doc.id.slice(0, 8)} проведено`);
      setLines([emptyLine()]);
      const docPage = await api<Page<StockDocument>>("/writeoffs?limit=100");
      setDocuments(docPage.items);
    } catch (err) {
      if (isNetworkError(err)) {
        const op = await enqueueOffline("writeoff", {
          warehouse_id: warehouseId,
          lines: prepared,
        });
        toast.warning(
          "Связи нет. Списание сохранено и отправится автоматически, когда связь появится. Если остатка не хватит, списание не пройдёт.",
        );
        setLines([emptyLine()]);
      } else {
        toast.error(errorText(err));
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
          <p>Списание товара без продажи: бой, утрата, внутренние нужды.</p>
        </div>
      </div>

      <ErrorBanner message={error} />

      <section className="panel" style={{ marginBottom: 20 }}>
        <header className="panel-head">
          <h3>Новое списание</h3>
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
                  onChange={(event) => void changeWarehouse(event.target.value)}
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
                  disabled={busy || !warehouseId}
                />
              </div>
            </div>

            <div className="line-editor">
              {lines.map((line, index) => (
                <div className="line-row qty-only" key={line.key}>
                  <div className="field">
                    <span>Товар {index + 1}</span>
                    <ProductPicker
                      value={line.product}
                      warehouseId={warehouseId}
                      disableOutOfStock
                      onSelect={(product) => selectLineProduct(line.key, product)}
                    />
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
                    {line.product && line.availableQty != null && (
                      <small>Доступно: {line.availableQty}</small>
                    )}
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
