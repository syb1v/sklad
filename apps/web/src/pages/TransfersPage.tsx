import { useCallback, useEffect, useMemo, useRef, useState, type FormEvent } from "react";
import type { ColumnDef, StockFeatures } from "@tanstack/react-table";
import {
  api,
  errorText,
  formatDateTime,
  newIdempotencyKey,
  type Me,
  type Page,
  type Product,
  type SearchProductResult,
  type TransferView,
  type Warehouse,
} from "../api";
import { BarcodeScanBar } from "../BarcodeScanBar";
import { normalizeBarcode } from "../barcode";
import { resolveBarcodeProduct } from "../barcodeLookup";
import { DataTable, ErrorBanner, Icon } from "../components";
import { ProductPicker } from "../ProductPicker";
import { fetchProductAvailability } from "../productAvailability";
import { toast } from "../toast";

interface TransferLineDraft {
  key: number;
  product: Product | null;
  qty: string;
  availableQty: number | null;
}

let transferLineKey = 1;
function emptyLine(): TransferLineDraft {
  return { key: transferLineKey++, product: null, qty: "1", availableQty: null };
}

function parseQty(value: string): number {
  const parsed = Number.parseInt(value, 10);
  return Number.isFinite(parsed) && parsed > 0 ? parsed : 1;
}

export function TransfersPage({ user }: { user: Me }) {
  const canCreate = user.role !== "cashier";
  const [warehouses, setWarehouses] = useState<Warehouse[]>([]);
  const [transfers, setTransfers] = useState<TransferView[]>([]);
  const [fromWarehouseId, setFromWarehouseId] = useState("");
  const [toWarehouseId, setToWarehouseId] = useState("");
  const [comment, setComment] = useState("");
  const [lines, setLinesState] = useState<TransferLineDraft[]>([emptyLine()]);
  const linesRef = useRef<TransferLineDraft[]>([]);
  const [idempotencyKey, setIdempotencyKey] = useState(newIdempotencyKey());
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const inFlight = useRef(new Set<string>());

  const setLines = useCallback(
    (
      next:
        | TransferLineDraft[]
        | ((current: TransferLineDraft[]) => TransferLineDraft[]),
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
      const [warehouseList, transferPage] = await Promise.all([
        api<Warehouse[]>("/warehouses"),
        api<Page<TransferView>>("/transfers?limit=100"),
      ]);
      const active = warehouseList.filter((warehouse) => warehouse.is_active);
      setWarehouses(active);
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

  function addOrIncrement(product: Product, availableQty: number) {
    if (availableQty <= 0) {
      toast.error(`${product.article} · ${product.name}: нет в наличии на складе-источнике`);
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
        { key: transferLineKey++, product, qty: "1", availableQty },
      ]);
    }
    toast.success(`${product.article} · ${product.name} — добавлен`);
  }

  function selectLineProduct(lineKey: number, product: SearchProductResult) {
    const availableQty = product.available_qty ?? 0;
    if (availableQty <= 0) {
      toast.error(`${product.article} · ${product.name}: нет в наличии на складе-источнике`);
      return;
    }
    const duplicate = linesRef.current.find(
      (line) => line.key !== lineKey && line.product?.id === product.id,
    );
    if (duplicate) {
      toast.error("Этот товар уже есть в перемещении");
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
    if (!fromWarehouseId) {
      toast.error("Сначала выберите склад-источник");
      return;
    }
    inFlight.current.add(clean);
    try {
      const product = await resolveBarcodeProduct(clean, fromWarehouseId);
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

  async function changeFromWarehouse(nextWarehouseId: string) {
    setFromWarehouseId(nextWarehouseId);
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
      toast.warning("Часть товаров недоступна на выбранном складе и убрана из перемещения");
    }
  }

  async function submit(event: FormEvent) {
    event.preventDefault();
    setError(null);
    if (!fromWarehouseId || !toWarehouseId) {
      setError("Выберите склады");
      return;
    }
    if (fromWarehouseId === toWarehouseId) {
      setError("Склад-получатель должен отличаться от склада-источника");
      return;
    }
    const selected = lines.filter((line) => line.product);
    const prepared = selected.map((line) => ({
      product_id: line.product!.id,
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
      const transfer = await api<TransferView>("/transfers", {
        idempotencyKey,
        body: {
          from_warehouse_id: fromWarehouseId,
          to_warehouse_id: toWarehouseId,
          comment: comment.trim() || null,
          lines: prepared,
        },
      });
      toast.success(
        `Перемещение ${transfer.id.slice(0, 8)}: ${transfer.from_warehouse_name} → ${transfer.to_warehouse_name}, ${transfer.total_qty} шт.`,
      );
      setLines([emptyLine()]);
      setComment("");
      const transferPage = await api<Page<TransferView>>("/transfers?limit=100");
      setTransfers(transferPage.items);
    } catch (err) {
      toast.error(errorText(err));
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
          <p>Перенос товара с одного склада на другой.</p>
        </div>
      </div>

      <ErrorBanner message={error} />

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
              <div className="form-grid" style={{ maxWidth: 820, marginBottom: 16 }}>
                <label className="field">
                  <span>Откуда</span>
                  <select
                    className="select"
                    value={fromWarehouseId}
                    onChange={(event) => void changeFromWarehouse(event.target.value)}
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
                <div className="field span-2">
                  <span>Сканер штрихкода</span>
                  <BarcodeScanBar
                    onDetected={(code) => void handleScan(code)}
                    disabled={busy || !fromWarehouseId}
                  />
                </div>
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
                    <div className="field">
                      <span>Товар {index + 1}</span>
                      <ProductPicker
                        value={line.product}
                        warehouseId={fromWarehouseId}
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
                  disabled={busy || warehouses.length < 2 || !lines.some((line) => line.product)}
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
