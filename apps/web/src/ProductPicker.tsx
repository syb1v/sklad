import { useEffect, useRef, useState } from "react";
import {
  api,
  errorText,
  formatMoney,
  type Product,
  type SearchProductResult,
} from "./api";
import { Icon } from "./components";
import { offlineSearch } from "./offline";

export function ProductPicker({
  value,
  warehouseId,
  placeholder = "Артикул, название или штрихкод",
  disableOutOfStock = false,
  onSelect,
}: {
  value: Product | null;
  warehouseId?: string;
  placeholder?: string;
  disableOutOfStock?: boolean;
  onSelect: (product: SearchProductResult) => void;
}) {
  const [editing, setEditing] = useState(!value);
  const [query, setQuery] = useState("");
  const [results, setResults] = useState<SearchProductResult[]>([]);
  const [searching, setSearching] = useState(false);
  const [open, setOpen] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (!value) setEditing(true);
  }, [value]);

  useEffect(() => {
    if (!editing) return;
    inputRef.current?.focus();
  }, [editing]);

  useEffect(() => {
    if (!editing) return;
    const text = query.trim();
    if (text.length < 2) {
      setResults([]);
      setSearching(false);
      return;
    }
    let cancelled = false;
    const timer = window.setTimeout(() => {
      setSearching(true);
      setError(null);
      const params = new URLSearchParams({ q: text, limit: "10" });
      if (warehouseId) params.set("warehouse_id", warehouseId);
      api<SearchProductResult[]>(`/products/search?${params}`)
        .then((items) => {
          if (!cancelled) setResults(items);
        })
        .catch(async (err) => {
          const cached = await offlineSearch(text, warehouseId, 10);
          if (!cancelled) {
            setResults(cached);
            if (cached.length === 0) setError(errorText(err));
          }
        })
        .finally(() => {
          if (!cancelled) setSearching(false);
        });
    }, 220);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [editing, query, warehouseId]);

  if (value && !editing) {
    return (
      <div className="product-picker">
        <div className="picker-selected">
          <div className="picker-selected-main">
            <strong>{value.name}</strong>
            <div className="cell-sub">
              {value.article} · {value.model}
              {value.brand_name ? ` · ${value.brand_name}` : ""}
              {value.category_name ? ` · ${value.category_name}` : ""}
            </div>
          </div>
          <button
            type="button"
            className="button button-ghost button-small"
            onClick={() => {
              setQuery("");
              setResults([]);
              setEditing(true);
            }}
          >
            Заменить
          </button>
        </div>
      </div>
    );
  }

  return (
    <div className="product-picker">
      <div className="search-box">
        <Icon name="product" />
        <input
          ref={inputRef}
          className="input"
          value={query}
          onChange={(event) => {
            setQuery(event.target.value);
            setOpen(true);
          }}
          onFocus={() => setOpen(true)}
          onBlur={() => window.setTimeout(() => setOpen(false), 160)}
          onKeyDown={(event) => {
            if (event.key === "Escape") {
              setOpen(false);
              if (value) setEditing(false);
            }
            if (event.key === "Enter") {
              event.preventDefault();
              const first = results.find(
                (item) => !disableOutOfStock || (item.available_qty ?? 0) > 0,
              );
              if (first) {
                onSelect(first);
                setQuery("");
                setResults([]);
                setOpen(false);
                setEditing(false);
              }
            }
          }}
          placeholder={placeholder}
          autoComplete="off"
        />
      </div>
      {open && query.trim().length >= 2 && (
        <div className="picker-results">
          {searching && <div className="picker-empty">Ищем…</div>}
          {!searching && results.length === 0 && (
            <div className="picker-empty">{error ?? "Ничего не найдено."}</div>
          )}
          {!searching &&
            results.map((result) => {
              const outOfStock = (result.available_qty ?? 0) <= 0;
              return (
                <button
                  type="button"
                  className="picker-result"
                  key={result.id}
                  disabled={disableOutOfStock && outOfStock}
                  onMouseDown={(event) => event.preventDefault()}
                  onClick={() => {
                    onSelect(result);
                    setQuery("");
                    setResults([]);
                    setOpen(false);
                    setEditing(false);
                  }}
                >
                  <span>
                    <strong>{result.name}</strong>
                    <span className="cell-sub">
                      {result.article} · {result.model}
                      {result.brand_name ? ` · ${result.brand_name}` : ""}
                      {result.category_name ? ` · ${result.category_name}` : ""}
                    </span>
                  </span>
                  <span className="picker-result-side">
                    <span className="mono">{formatMoney(result.retail_price)} ₽</span>
                    {result.available_qty != null && (
                      <span className="cell-sub">
                        {outOfStock ? "нет в наличии" : `остаток ${result.available_qty}`}
                      </span>
                    )}
                  </span>
                </button>
              );
            })}
        </div>
      )}
    </div>
  );
}
