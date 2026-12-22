import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { ColumnDef, StockFeatures } from "@tanstack/react-table";
import {
  ApiError,
  api,
  errorText,
  formatCents,
  formatDateTime,
  formatMoney,
  moneyToCents,
  newIdempotencyKey,
  type Page,
  type Product,
  type SearchProductResult,
  type StockDocument,
  type Warehouse,
} from "../api";
import { DataTable, ErrorBanner, Icon, Notice } from "../components";
import {
  enqueueOffline,
  getCachedCatalog,
  isNetworkError,
  offlineBarcodeLookup,
  offlineSearch,
} from "../offline";
import {
  addProductToCart,
  applyCartAvailability,
  changeCartQty,
  type CartLine,
} from "../saleCart";
import { useHidScanner } from "../useHidScanner";

export function SalePage() {
  const [warehouses, setWarehouses] = useState<Warehouse[]>([]);
  const [sales, setSales] = useState<StockDocument[]>([]);
  const [warehouseId, setWarehouseId] = useState("");
  const [paymentMethod, setPaymentMethod] = useState("cash");
  const [paymentNote, setPaymentNote] = useState("");
  const [searchQuery, setSearchQuery] = useState("");
  const [searchResults, setSearchResults] = useState<SearchProductResult[]>([]);
  const [searching, setSearching] = useState(false);
  const [lines, setLinesState] = useState<CartLine[]>([]);
  const linesRef = useRef<CartLine[]>([]);
  const [idempotencyKey, setIdempotencyKey] = useState(newIdempotencyKey());
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const scanInputRef = useRef<HTMLInputElement>(null);
  const searchInputRef = useRef<HTMLInputElement>(null);
  const inFlight = useRef(new Set<string>());

  const setLines = useCallback((next: CartLine[] | ((current: CartLine[]) => CartLine[])) => {
    const resolved = typeof next === "function" ? next(linesRef.current) : next;
    linesRef.current = resolved;
    setLinesState(resolved);
  }, []);

  const focusScan = useCallback(() => {
    window.setTimeout(() => scanInputRef.current?.focus(), 0);
  }, []);

  const loadSales = useCallback(async () => {
    const page = await api<Page<StockDocument>>("/sales?limit=50");
    setSales(page.items);
  }, []);

  const load = useCallback(async () => {
    setError(null);
    try {
      const warehouseList = await api<Warehouse[]>("/warehouses");
      const active = warehouseList.filter((warehouse) => warehouse.is_active);
      setWarehouses(active);
      setWarehouseId((current) => current || active[0]?.id || "");
      await loadSales();
    } catch (err) {
      if (isNetworkError(err)) {
        const cached = await getCachedCatalog();
        if (cached.warehouses.length > 0) {
          setWarehouses(cached.warehouses);
          setWarehouseId((current) => current || cached.warehouses[0]?.id || "");
          setNotice("Нет сети: работаем с офлайн-кэшем каталога");
          return;
        }
      }
      setError(errorText(err));
    }
  }, [loadSales]);

  useEffect(() => {
    void load();
    focusScan();
  }, [load, focusScan]);

  useEffect(() => {
    setIdempotencyKey(newIdempotencyKey());
  }, [warehouseId, lines, paymentMethod, paymentNote]);

  useEffect(() => {
    const query = searchQuery.trim();
    if (!query || query.length < 2) {
      setSearchResults([]);
      setSearching(false);
      return;
    }
    let cancelled = false;
    const timer = window.setTimeout(() => {
      setSearching(true);
      const params = new URLSearchParams({ q: query, limit: "8" });
      if (warehouseId) params.set("warehouse_id", warehouseId);
      api<SearchProductResult[]>(`/products/search?${params}`)
        .then((results) => {
          if (!cancelled) setSearchResults(results);
        })
        .catch(async () => {
          const results = await offlineSearch(query, warehouseId, 8);
          if (!cancelled) setSearchResults(results);
        })
        .finally(() => {
          if (!cancelled) setSearching(false);
        });
    }, 220);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [searchQuery, warehouseId]);

  const addProduct = useCallback(
    (product: Product, availableQty: number, focus = true): boolean => {
      if (!warehouseId) {
        setError("Сначала выберите склад");
        return false;
      }
      const outcome = addProductToCart(linesRef.current, product, availableQty);
      setLines(outcome.lines);
      if (outcome.added) {
        setError(null);
        setNotice(outcome.message);
      } else {
        setError(outcome.message);
        setNotice(null);
      }
      if (focus) focusScan();
      return outcome.added;
    },
    [focusScan, setLines, warehouseId],
  );

  const handleDetected = useCallback(
    async (code: string, source: "hid" | "manual") => {
      setError(null);
      setNotice(null);
      if (!warehouseId) {
        setError("Сначала выберите склад");
        focusScan();
        return;
      }
      if (inFlight.current.has(code)) return;
      inFlight.current.add(code);
      try {
        const params = new URLSearchParams({ warehouse_id: warehouseId });
        const product = await api<SearchProductResult>(
          `/barcodes/${encodeURIComponent(code)}?${params}`,
        );
        const added = addProduct(product, product.available_qty ?? 0);
        if (added && source === "manual") {
          setNotice(`${product.article} · ${product.name} — добавлен (ручной ввод)`);
        }
      } catch (err) {
        if (isNetworkError(err)) {
          const offline = await offlineBarcodeLookup(code, warehouseId);
          if (offline) {
            const added = addProduct(offline, offline.available_qty ?? 0);
            if (added && source === "manual") {
              setNotice(`${offline.article} · ${offline.name} — добавлен (офлайн, ручной ввод)`);
            }
            return;
          }
        }
        setError(`Штрихкод ${code}: ${errorText(err)}`);
        focusScan();
      } finally {
        inFlight.current.delete(code);
      }
    },
    [addProduct, focusScan, warehouseId],
  );

  const { buffer, reset } = useHidScanner(true, (code, source) => void handleDetected(code, source));

  const totalCents = useMemo(
    () =>
      lines.reduce(
        (sum, line) => sum + moneyToCents(line.product.retail_price) * BigInt(line.qty),
        0n,
      ),
    [lines],
  );

  function changeQty(productId: string, delta: number) {
    setLines((current) => changeCartQty(current, productId, delta));
    focusScan();
  }

  function removeLine(productId: string) {
    setLines((current) => current.filter((line) => line.product.id !== productId));
    focusScan();
  }

  async function refreshCartAvailability(
    targetWarehouseId: string,
    currentLines: CartLine[],
  ): Promise<{ lines: CartLine[]; adjusted: boolean }> {
    const entries = await Promise.all(
      currentLines.map(async (line) => {
        try {
          const params = new URLSearchParams({ warehouse_id: targetWarehouseId });
          const product = await api<SearchProductResult>(
            `/products/${line.product.id}?${params}`,
          );
          return [line.product.id, product.available_qty ?? 0] as const;
        } catch {
          return null;
        }
      }),
    );
    const availability = new Map(
      entries.filter((entry): entry is readonly [string, number] => entry !== null),
    );
    return applyCartAvailability(currentLines, availability);
  }

  async function checkout() {
    setError(null);
    setNotice(null);
    if (!warehouseId) {
      setError("Выберите склад");
      return;
    }
    if (lines.length === 0) {
      setError("Добавьте товар в продажу");
      return;
    }
    setBusy(true);
    try {
      const doc = await api<StockDocument>("/sales", {
        idempotencyKey,
        body: {
          warehouse_id: warehouseId,
          payment_method: paymentMethod,
          payment_note: paymentNote.trim() || null,
          lines: lines.map((line) => ({ product_id: line.product.id, qty: line.qty })),
        },
      });
      setNotice(
        `Продажа ${doc.id.slice(0, 8)} проведена на ${formatMoney(doc.total)} ₽ (${paymentMethod})`,
      );
      setLines([]);
      setPaymentNote("");
      await loadSales();
    } catch (err) {
      if (isNetworkError(err)) {
        const op = await enqueueOffline("sale", {
          warehouse_id: warehouseId,
          payment_method: paymentMethod,
          payment_note: paymentNote.trim() || null,
          lines: lines.map((line) => ({ product_id: line.product.id, qty: line.qty })),
        });
        setNotice(
          `Нет сети: продажа поставлена в офлайн-очередь (#${op.sequence}). Она синхронизируется автоматически; при нехватке остатка сервер её отклонит.`,
        );
        setLines([]);
        setPaymentNote("");
      } else if (err instanceof ApiError && err.code === "insufficient_stock") {
        const refreshed = await refreshCartAvailability(warehouseId, lines);
        setLines(refreshed.lines);
        setError(
          refreshed.adjusted
            ? "Остаток на складе изменился — корзина обновлена по актуальным данным."
            : errorText(err),
        );
      } else {
        setError(errorText(err));
      }
    } finally {
      setBusy(false);
      focusScan();
    }
  }

  const columns = useMemo<ColumnDef<StockFeatures, StockDocument>[]>(
    () => [
      {
        accessorKey: "created_at",
        header: "Дата",
        cell: (info) => (
          <span className="mono">{formatDateTime(String(info.getValue() ?? ""))}</span>
        ),
      },
      {
        id: "contents",
        header: "Состав",
        cell: ({ row }) => {
          const qty = row.original.lines.reduce((sum, line) => sum + line.qty, 0);
          const first = row.original.lines[0];
          return (
            <>
              <div>{first ? `${first.article} · ${first.model}` : "—"}</div>
              <div className="cell-sub">
                {row.original.lines.length} поз. · {qty} шт.
                {row.original.payment_method ? ` · ${row.original.payment_method}` : ""}
              </div>
            </>
          );
        },
      },
      {
        accessorKey: "total",
        header: "Сумма",
        cell: (info) => (
          <span className="mono">
            {formatMoney(info.getValue() as string | undefined)} ₽
          </span>
        ),
      },
    ],
    [],
  );

  return (
    <>
      <div className="page-head">
        <div>
          <h2>Продажа</h2>
          <p>
            Быстрый поиск по названию или артикулу, сканирование штрихкода, оплата наличными
            или криптой. Цена берётся из карточки товара на сервере.
          </p>
        </div>
      </div>

      <ErrorBanner message={error} />
      <Notice message={notice} />

      <div className="pos-layout">
        <div className="stack">
          <section className="panel">
            <div className="panel-body stack">
              <div className="scan-box" onClick={() => scanInputRef.current?.focus()}>
                <Icon name="scan" size={24} />
                <input
                  ref={scanInputRef}
                  className="scan-input"
                  data-scan-capture="true"
                  value={buffer}
                  readOnly
                  placeholder="Сканируйте штрихкод или введите его и нажмите Enter"
                  aria-label="Поле сканера штрихкода"
                />
                {buffer && (
                  <button
                    type="button"
                    className="icon-button"
                    aria-label="Очистить поле сканера"
                    title="Очистить (Esc)"
                    onClick={(event) => {
                      event.stopPropagation();
                      reset();
                      scanInputRef.current?.focus();
                    }}
                  >
                    <Icon name="close" />
                  </button>
                )}
              </div>
              <div className="scan-hint">
                Штрихкоды — дополнительный быстрый способ. Основной поиск — по названию и
                артикулу ниже.
              </div>
              <label className="field">
                <span>Быстрый поиск товара</span>
                <div className="search-box">
                  <Icon name="product" />
                  <input
                    ref={searchInputRef}
                    className="input"
                    value={searchQuery}
                    onChange={(event) => setSearchQuery(event.target.value)}
                    placeholder="Название, модель или артикул — начните вводить"
                    autoComplete="off"
                  />
                </div>
              </label>
              {(searching || searchResults.length > 0) && (
                <div className="search-results">
                  {searching && <div className="muted">Ищем…</div>}
                  {!searching && searchResults.length === 0 && (
                    <div className="muted">Ничего не найдено.</div>
                  )}
                  {searchResults.map((result) => (
                    <button
                      type="button"
                      className="search-result"
                      key={result.id}
                      disabled={(result.available_qty ?? 0) <= 0}
                      onClick={() => {
                        if (addProduct(result, result.available_qty ?? 0, false)) {
                          setSearchQuery("");
                          setSearchResults([]);
                        }
                      }}
                    >
                      <span>
                        <strong>{result.name}</strong>
                        <span className="cell-sub">
                          {result.article} · {result.model}
                        </span>
                      </span>
                      <span className="search-result-side">
                        <span className="mono">{formatMoney(result.retail_price)} ₽</span>
                        {result.available_qty != null && (
                          <span className="cell-sub">
                            {result.available_qty > 0
                              ? `остаток ${result.available_qty}`
                              : "нет в наличии"}
                          </span>
                        )}
                      </span>
                    </button>
                  ))}
                </div>
              )}
            </div>
          </section>

          <section className="panel">
            <header className="panel-head">
              <h3>Корзина</h3>
              <span className="badge badge-neutral">{lines.length} поз.</span>
            </header>
            <div className="panel-body" style={{ padding: 0 }}>
              <div className="table-wrap" style={{ border: 0, borderRadius: 0 }}>
                <table className="data-table" style={{ minWidth: 620 }}>
                  <thead>
                    <tr>
                      <th>Товар</th>
                      <th>Цена</th>
                      <th>Кол-во</th>
                      <th className="num">Сумма</th>
                      <th />
                    </tr>
                  </thead>
                  <tbody>
                    {lines.length === 0 ? (
                      <tr>
                        <td colSpan={5} className="table-empty">
                          Найдите товар по названию/артикулу или отсканируйте штрихкод.
                        </td>
                      </tr>
                    ) : (
                      lines.map((line) => {
                        const sumCents =
                          moneyToCents(line.product.retail_price) * BigInt(line.qty);
                        return (
                          <tr key={line.product.id}>
                            <td>
                              <div className="cell-title">{line.product.name}</div>
                              <div className="cell-sub mono">
                                {line.product.article} · {line.product.model}
                                {line.product.barcodes[0]
                                  ? ` · ${line.product.barcodes[0]}`
                                  : ""}
                              </div>
                            </td>
                            <td className="mono">{formatMoney(line.product.retail_price)} ₽</td>
                            <td>
                              <div className="qty-control">
                                <button
                                  type="button"
                                  onClick={() => changeQty(line.product.id, -1)}
                                  aria-label="Уменьшить количество"
                                >
                                  −
                                </button>
                                <span>{line.qty}</span>
                                <button
                                  type="button"
                                  onClick={() => changeQty(line.product.id, 1)}
                                  aria-label="Увеличить количество"
                                  disabled={line.qty >= line.availableQty}
                                  title={
                                    line.qty >= line.availableQty
                                      ? `На складе доступно ${line.availableQty} шт.`
                                      : "Увеличить количество"
                                  }
                                >
                                  +
                                </button>
                              </div>
                              <div className="cell-sub">
                                в корзине {line.qty} из {line.availableQty}
                              </div>
                            </td>
                            <td className="num mono">{formatCents(sumCents)} ₽</td>
                            <td className="actions-cell">
                              <button
                                type="button"
                                className="button button-ghost button-small"
                                onClick={() => removeLine(line.product.id)}
                              >
                                Убрать
                              </button>
                            </td>
                          </tr>
                        );
                      })
                    )}
                  </tbody>
                </table>
              </div>
            </div>
          </section>
        </div>

        <aside className="panel" style={{ position: "sticky", top: 82 }}>
          <div className="panel-body stack">
            <label className="field">
              <span>Склад</span>
              <select
                className="select"
                value={warehouseId}
                onChange={(event) => {
                  setWarehouseId(event.target.value);
                  setLines([]);
                }}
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
              <span>Оплата</span>
              <div className="segmented">
                {[
                  ["cash", "Наличные"],
                  ["crypto", "Крипта"],
                  ["other", "Другое"],
                ].map(([value, label]) => (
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
            </label>
            <label className="field">
              <span>Комментарий к оплате</span>
              <input
                className="input"
                value={paymentNote}
                onChange={(event) => setPaymentNote(event.target.value)}
                placeholder="Необязательно"
              />
            </label>

            <div className="cart-total">
              <span>Итого</span>
              <strong>{formatCents(totalCents)} ₽</strong>
            </div>
            <button
              className="button button-primary"
              type="button"
              onClick={() => void checkout()}
              disabled={busy || lines.length === 0 || !warehouseId}
              style={{ width: "100%", minHeight: 46 }}
            >
              {busy ? "Проводим…" : "Провести продажу"}
            </button>
            <div className="pos-tip">
              Количество ограничено доступным остатком выбранного склада. Повторная отправка
              защищена ключом идемпотентности. Без сети продажа попадёт в офлайн-очередь; сервер
              может отклонить её, если остаток успел измениться.
            </div>
          </div>
        </aside>
      </div>

      <section style={{ marginTop: 24 }}>
        <div className="page-head" style={{ marginBottom: 10 }}>
          <div>
            <h3 style={{ fontSize: 20, letterSpacing: "-0.02em" }}>Последние продажи</h3>
          </div>
        </div>
        <DataTable columns={columns} data={sales} empty="Продаж ещё нет." minWidth={620} />
      </section>
    </>
  );
}
