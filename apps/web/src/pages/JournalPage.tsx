import { useCallback, useEffect, useMemo, useState } from "react";
import type { ColumnDef, StockFeatures } from "@tanstack/react-table";
import {
  api,
  documentLabel,
  errorText,
  formatDateTime,
  type Movement,
  type Page,
} from "../api";
import { DataTable, Delta, ErrorBanner, Icon } from "../components";

export function JournalPage() {
  const [items, setItems] = useState<Movement[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const page = await api<Page<Movement>>("/stock/movements?limit=200");
      setItems(page.items);
    } catch (err) {
      setError(errorText(err));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  const columns = useMemo<ColumnDef<StockFeatures, Movement>[]>(
    () => [
      {
        accessorKey: "created_at",
        header: "Время",
        cell: (info) => <span className="mono">{formatDateTime(String(info.getValue() ?? ""))}</span>,
      },
      {
        accessorKey: "document_kind",
        header: "Операция",
        cell: (info) => (
          <span className="badge badge-neutral">{documentLabel(String(info.getValue() ?? ""))}</span>
        ),
      },
      {
        id: "product",
        header: "Товар",
        cell: ({ row }) => (
          <>
            <div className="cell-title">{row.original.model}</div>
            <div className="cell-sub mono">{row.original.article}</div>
          </>
        ),
      },
      {
        accessorKey: "qty_delta",
        header: "Движение",
        cell: (info) => <Delta value={Number(info.getValue())} />,
      },
      {
        id: "direction",
        header: "Откуда → куда",
        cell: ({ row }) => {
          const from = row.original.from_kind === "available"
            ? "Доступный остаток"
            : row.original.from_kind === "register"
              ? "Резерв кассы"
              : null;
          const to = row.original.to_kind === "available" ? "Доступный остаток" : null;
          if (from && to) return `${from} → ${to}`;
          if (from) return `− ${from}`;
          if (to) return `+ ${to}`;
          return "—";
        },
      },
    ],
    [],
  );

  return (
    <>
      <div className="page-head">
        <div>
          <h2>Журнал движений</h2>
          <p>
            Неизменяемая история складских операций. Остаток меняется только здесь — прямой
            правки баланса нет.
          </p>
        </div>
        <div className="page-actions">
          <button className="button button-secondary" type="button" onClick={() => void load()}>
            <Icon name="refresh" />
            Обновить
          </button>
        </div>
      </div>
      <ErrorBanner message={error} />
      {loading && <div className="loading-line" />}
      <DataTable
        columns={columns}
        data={items}
        empty={loading ? "Загрузка…" : "Движений ещё нет."}
        minWidth={720}
      />
    </>
  );
}
