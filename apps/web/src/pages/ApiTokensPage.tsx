import { useCallback, useEffect, useMemo, useState, type FormEvent } from "react";
import type { ColumnDef, StockFeatures } from "@tanstack/react-table";
import { api, errorText, formatDateTime, type ApiToken } from "../api";
import { DataTable, ErrorBanner, Icon, Modal, Notice } from "../components";

const SCOPES: Array<[string, string]> = [
  ["catalog:read", "Каталог, фото и остатки"],
  ["stock:read", "Только остатки"],
  ["orders:read", "Чтение заказов"],
  ["orders:write", "Создание/отмена/выдача заказов"],
  ["sales:write", "Прямые продажи"],
  ["transfers:write", "Перемещения между складами"],
  ["offline:sync", "Синхронизация офлайн-очереди"],
];

export function ApiTokensPage() {
  const [tokens, setTokens] = useState<ApiToken[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [creating, setCreating] = useState(false);
  const [created, setCreated] = useState<{ token: string; name: string } | null>(null);
  const [busyId, setBusyId] = useState<string | null>(null);

  const load = useCallback(async () => {
    setError(null);
    try {
      setTokens(await api<ApiToken[]>("/api-tokens"));
    } catch (err) {
      setError(errorText(err));
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  async function revoke(token: ApiToken) {
    setBusyId(token.id);
    setError(null);
    setNotice(null);
    try {
      await api<ApiToken>(`/api-tokens/${token.id}`, { method: "DELETE" });
      setNotice(`Токен «${token.name}» отозван`);
      await load();
    } catch (err) {
      setError(errorText(err));
    } finally {
      setBusyId(null);
    }
  }

  const columns = useMemo<ColumnDef<StockFeatures, ApiToken>[]>(
    () => [
      {
        accessorKey: "name",
        header: "Интеграция",
        cell: (info) => <span className="cell-title">{String(info.getValue() ?? "")}</span>,
      },
      {
        accessorKey: "prefix",
        header: "Префикс",
        cell: (info) => <span className="mono">{String(info.getValue() ?? "")}…</span>,
      },
      {
        id: "scopes",
        header: "Права",
        cell: ({ row }) => (
          <div className="tag-list">
            {row.original.scopes.map((scope) => (
              <span className="badge badge-neutral mono" key={scope}>
                {scope}
              </span>
            ))}
          </div>
        ),
      },
      {
        id: "status",
        header: "Статус",
        cell: ({ row }) => (
          <span
            className={`badge ${row.original.revoked_at ? "badge-neutral" : "badge-ok"}`}
          >
            {row.original.revoked_at
              ? "Отозван"
              : row.original.last_used_at
                ? `Использован ${formatDateTime(row.original.last_used_at)}`
                : "Активен"}
          </span>
        ),
      },
      {
        id: "actions",
        header: "",
        cell: ({ row }) =>
          row.original.revoked_at ? null : (
            <div className="actions-cell">
              <button
                className="button button-ghost button-small"
                type="button"
                disabled={busyId === row.original.id}
                onClick={() => void revoke(row.original)}
              >
                Отозвать
              </button>
            </div>
          ),
      },
    ],
    [busyId],
  );

  return (
    <>
      <div className="page-head">
        <div>
          <h2>API для интеграций</h2>
          <p>
            Токены для вашего Telegram-бота и других внешних клиентов. Токен показывается один
            раз, в БД хранится только хеш. Права ограничиваются scopes.
          </p>
        </div>
        <div className="page-actions">
          <button className="button button-primary" type="button" onClick={() => setCreating(true)}>
            <Icon name="plus" />
            Новый API-токен
          </button>
        </div>
      </div>

      <ErrorBanner message={error} />
      <Notice message={notice} />
      {created && (
        <div className="token-reveal">
          <div>
            <strong>Токен «{created.name}» создан.</strong> Скопируйте его сейчас — повторно он
            не показывается.
          </div>
          <div className="token-value mono">{created.token}</div>
          <button
            className="button button-secondary button-small"
            type="button"
            onClick={() => {
              void navigator.clipboard?.writeText(created.token);
              setNotice("Токен скопирован в буфер обмена");
            }}
          >
            Скопировать
          </button>
        </div>
      )}

      <DataTable
        columns={columns}
        data={tokens}
        empty="API-токенов пока нет."
        minWidth={780}
      />

      <div className="panel" style={{ marginTop: 20 }}>
        <div className="panel-body">
          <strong>Как подключить бота</strong>
          <div className="cell-sub" style={{ marginTop: 6 }}>
            Передавайте токен в заголовке <span className="mono">Authorization: Bearer sklad_…</span>.
            Для заказов используйте <span className="mono">POST /api/v1/orders</span> с заголовком{" "}
            <span className="mono">Idempotency-Key</span>. Примеры запросов и полное описание —
            в <span className="mono">docs/INTEGRATION.md</span>.
          </div>
        </div>
      </div>

      {creating && (
        <CreateTokenModal
          onClose={() => setCreating(false)}
          onCreated={(result, name) => {
            setCreating(false);
            setCreated({ token: result.token, name });
            setNotice("API-токен создан");
            void load();
          }}
        />
      )}
    </>
  );
}

function CreateTokenModal({
  onClose,
  onCreated,
}: {
  onClose: () => void;
  onCreated: (result: { token: string; api_token: ApiToken }, name: string) => void;
}) {
  const [name, setName] = useState("");
  const [scopes, setScopes] = useState<string[]>(["catalog:read", "orders:read", "orders:write"]);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  function toggle(scope: string) {
    setScopes((current) =>
      current.includes(scope) ? current.filter((item) => item !== scope) : [...current, scope],
    );
  }

  async function submit(event: FormEvent) {
    event.preventDefault();
    setBusy(true);
    setError(null);
    try {
      const result = await api<{ token: string; api_token: ApiToken }>("/api-tokens", {
        body: { name, scopes },
      });
      onCreated(result, name);
    } catch (err) {
      setError(errorText(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <Modal title="Новый API-токен" onClose={onClose}>
      <form onSubmit={submit} className="stack">
        <ErrorBanner message={error} />
        <label className="field">
          <span>Название интеграции</span>
          <input
            className="input"
            value={name}
            onChange={(event) => setName(event.target.value)}
            placeholder="Telegram-бот заказов"
            required
            autoFocus
          />
        </label>
        <div className="field">
          <span>Права токена</span>
          <div className="scope-list">
            {SCOPES.map(([scope, description]) => (
              <label className="scope-item" key={scope}>
                <input
                  type="checkbox"
                  checked={scopes.includes(scope)}
                  onChange={() => toggle(scope)}
                />
                <span>
                  <strong className="mono">{scope}</strong>
                  <span className="cell-sub">{description}</span>
                </span>
              </label>
            ))}
          </div>
        </div>
        <div className="form-actions">
          <button className="button button-secondary" type="button" onClick={onClose}>
            Отмена
          </button>
          <button
            className="button button-primary"
            type="submit"
            disabled={busy || !name.trim() || scopes.length === 0}
          >
            {busy ? "Создаём…" : "Создать токен"}
          </button>
        </div>
      </form>
    </Modal>
  );
}
