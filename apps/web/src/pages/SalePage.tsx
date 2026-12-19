import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { ColumnDef, StockFeatures } from "@tanstack/react-table";
import {
  api,
  errorText,
  formatCents,
  formatDateTime,
  formatMoney,
  moneyToCents,
  newIdempotencyKey,
  type Page,
  type Product,
  type Register,
  type StockDocument,
} from "../api";
import { DataTable, ErrorBanner, Icon, Notice } from "../components";
import { useHidScanner } from "../useHidScanner";

interface CartLine {
  product: Product;
  qty: number;
}

export function SalePage() {
  const [registers, setRegisters] = useState<Register[]>([]);
  const [products, setProducts] = useState<Product[]>([]);
  const [sales, setSales] = useState<StockDocument[]>([]);
  const [registerId, setRegisterId] = useState("");
  const [manualProductId, setManualProductId] = useState("");
  const [lines, setLines] = useState<CartLine[]>([]);
  const [idempotencyKey, setIdempotencyKey] = useState(newIdempotencyKey());
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const scanInputRef = useRef<HTMLInputElement>(null);
  const inFlight = useRef(new Set<string>());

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
      const [registerList, productPage] = await Promise.all([
        api<Register[]>("/registers"),
        api<Page<Product>>("/products?limit=200"),
      ]);
      const activeRegisters = registerList.filter((register) => register.is_active);
      setRegisters(activeRegisters);
      setProducts(productPage.items);
      setRegisterId((current) => current || activeRegisters[0]?.id || "");
      await loadSales();
    } catch (err) {
      setError(errorText(err));
    }
  }, [loadSales]);

  useEffect(() => {
    void load();
    focusScan();
  }, [load, focusScan]);

  useEffect(() => {
    setIdempotencyKey(newIdempotencyKey());
  }, [registerId, lines]);

  useEffect(() => {
    focusScan();
  }, [registerId, focusScan]);

  const addProduct = useCallback(
    (product: Product) => {
      setLines((current) => {
        const existing = current.find((line) => line.product.id === product.id);
        if (existing) {
          return current.map((line) =>
            line.product.id === product.id ? { ...line, qty: line.qty + 1 } : line,
          );
        }
        return [...current, { product, qty: 1 }];
      });
      setNotice(`${product.article} · ${product.model} — добавлен`);
      focusScan();
    },
    [focusScan],
  );

  const handleDetected = useCallback(
    async (code: string, source: "hid" | "manual") => {
      setError(null);
      setNotice(null);
      if (inFlight.current.has(code)) return;
      inFlight.current.add(code);
      try {
        const product = await api<Product>(`/barcodes/${encodeURIComponent(code)}`);
        addProduct(product);
        if (source === "manual") {
          setNotice(`${product.article} · ${product.model} — добавлен (ручной ввод)`);
        }
      } catch (err) {
        setError(`Штрихкод ${code}: ${errorText(err)}`);
        focusScan();
      } finally {
        inFlight.current.delete(code);
      }
    },
    [addProduct, focusScan],
  );

  const { buffer } = useHidScanner(true, (code, source) => void handleDetected(code, source));

  const totalCents = useMemo(
    () =>
      lines.reduce(
        (sum, line) => sum + moneyToCents(line.product.retail_price) * BigInt(line.qty),
        0n,
      ),
    [lines],
  );

  function changeQty(productId: string, delta: number) {
    setLines((current) =>
      current
        .map((line) =>
          line.product.id === productId ? { ...line, qty: line.qty + delta } : line,
        )
        .filter((line) => line.qty > 0),
    );
    focusScan();
  }

  function removeLine(productId: string) {
    setLines((current) => current.filter((line) => line.product.id !== productId));
    focusScan();
  }

  function addManual() {
    const product = products.find((item) => item.id === manualProductId);
    if (!product) return;
    addProduct(product);
    setManualProductId("");
  }

  async function checkout() {
    setError(null);
    setNotice(null);
    if (!registerId) {
      setError("Выберите кассу");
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
          register_id: registerId,
          lines: lines.map((line) => ({ product_id: line.product.id, qty: line.qty })),
        },
      });
      setNotice(`Продажа ${doc.id.slice(0, 8)} проведена на ${formatMoney(doc.total)} ₽`);
      setLines([]);
      await loadSales();
    } catch (err) {
      setError(errorText(err));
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
        cell: (info) => <span className="mono">{formatDateTime(String(info.getValue() ?? ""))}</span>,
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
    [],
  );

  return (
    <>
      <div className="page-head">
        <div>
          <h2>Продажа</h2>
          <p>
            Касса онлайн: отсканируйте штрихкод или добавьте товар вручную. Цена берётся из
            карточки товара на сервере.
          </p>
        </div>
      </div>

      <ErrorBanner message={error} />
      <Notice message={notice} />

      <div className="pos-layout">
        <div className="stack">
          <section className="panel">
            <div className="panel-body">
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
              </div>
              <div className="scan-hint">
                HID-сканер определяется по скорости ввода. Повторный код в течение 500 мс
                игнорируется. Enter в поле не отправляет форму.
              </div>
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
                          Отсканируйте штрихкод, чтобы добавить товар.
                        </td>
                      </tr>
                    ) : (
                      lines.map((line) => {
                        const sumCents =
                          moneyToCents(line.product.retail_price) * BigInt(line.qty);
                        return (
                          <tr key={line.product.id}>
                            <td>
                              <div className="cell-title">{line.product.model}</div>
                              <div className="cell-sub mono">
                                {line.product.article}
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
                                >
                                  +
                                </button>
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
              <span>Касса</span>
              <select
                className="select"
                value={registerId}
                onChange={(event) => {
                  setRegisterId(event.target.value);
                  setLines([]);
                }}
              >
                <option value="">Выберите кассу</option>
                {registers.map((register) => (
                  <option key={register.id} value={register.id}>
                    {register.name}
                  </option>
                ))}
              </select>
            </label>

            <div className="field">
              <span>Добавить без сканера</span>
              <div style={{ display: "flex", gap: 8 }}>
                <select
                  className="select"
                  value={manualProductId}
                  onChange={(event) => setManualProductId(event.target.value)}
                >
                  <option value="">Выберите товар</option>
                  {products.map((product) => (
                    <option key={product.id} value={product.id}>
                      {product.article} · {product.model}
                    </option>
                  ))}
                </select>
                <button
                  className="button button-secondary"
                  type="button"
                  onClick={addManual}
                  disabled={!manualProductId}
                >
                  +
                </button>
              </div>
            </div>

            <div className="cart-total">
              <span>Итого</span>
              <strong>{formatCents(totalCents)} ₽</strong>
            </div>
            <button
              className="button button-primary"
              type="button"
              onClick={() => void checkout()}
              disabled={busy || lines.length === 0 || !registerId}
              style={{ width: "100%", minHeight: 46 }}
            >
              {busy ? "Проводим…" : "Провести продажу"}
            </button>
            <div className="pos-tip">
              Повторная отправка защищена ключом идемпотентности. Нехватка остатка откатит
              продажу целиком.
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
