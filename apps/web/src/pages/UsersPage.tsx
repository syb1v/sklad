import { useCallback, useEffect, useMemo, useState, type FormEvent } from "react";
import type { ColumnDef, StockFeatures } from "@tanstack/react-table";
import {
  api,
  errorText,
  formatDateTime,
  roleLabel,
  type Me,
  type Role,
  type User,
} from "../api";
import { DataTable, ErrorBanner, Icon, Modal, Notice } from "../components";

const ROLES: Role[] = ["admin", "manager", "cashier", "storekeeper"];

export function UsersPage({ current }: { current: Me }) {
  const [users, setUsers] = useState<User[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [creating, setCreating] = useState(false);
  const [busyId, setBusyId] = useState<string | null>(null);

  const load = useCallback(async () => {
    setError(null);
    try {
      setUsers(await api<User[]>("/users"));
    } catch (err) {
      setError(errorText(err));
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  async function patchUser(user: User, body: { role?: Role; is_active?: boolean }) {
    setBusyId(user.id);
    setError(null);
    setNotice(null);
    try {
      await api<User>(`/users/${user.id}`, { method: "PATCH", body });
      setNotice("Пользователь обновлён");
      await load();
    } catch (err) {
      setError(errorText(err));
    } finally {
      setBusyId(null);
    }
  }

  const columns = useMemo<ColumnDef<StockFeatures, User>[]>(
    () => [
      {
        accessorKey: "login",
        header: "Логин",
        cell: (info) => <span className="mono">{String(info.getValue() ?? "")}</span>,
      },
      {
        accessorKey: "role",
        header: "Роль",
        cell: ({ row }) => (
          <select
            className="select role-select"
            value={row.original.role}
            disabled={busyId === row.original.id || row.original.id === current.id}
            onChange={(event) =>
              void patchUser(row.original, { role: event.target.value as Role })
            }
          >
            {ROLES.map((role) => (
              <option key={role} value={role}>
                {roleLabel(role)}
              </option>
            ))}
          </select>
        ),
      },
      {
        accessorKey: "is_active",
        header: "Статус",
        cell: ({ row }) => (
          <button
            type="button"
            className={`badge ${row.original.is_active ? "badge-ok" : "badge-neutral"}`}
            style={{ border: 0 }}
            disabled={busyId === row.original.id || row.original.id === current.id}
            onClick={() =>
              void patchUser(row.original, { is_active: !row.original.is_active })
            }
          >
            {row.original.is_active ? "Активен" : "Отключён"}
          </button>
        ),
      },
      {
        accessorKey: "created_at",
        header: "Создан",
        cell: (info) => <span className="mono">{formatDateTime(String(info.getValue() ?? ""))}</span>,
      },
    ],
    [busyId, current.id],
  );

  return (
    <>
      <div className="page-head">
        <div>
          <h2>Пользователи</h2>
          <p>
            Учётные записи сотрудников и роли. Отключение пользователя отзывает его сессии;
            последнего активного администратора отключить нельзя.
          </p>
        </div>
        <div className="page-actions">
          <button className="button button-primary" type="button" onClick={() => setCreating(true)}>
            <Icon name="plus" />
            Добавить пользователя
          </button>
        </div>
      </div>

      <ErrorBanner message={error} />
      <Notice message={notice} />

      <DataTable
        columns={columns}
        data={users}
        empty="Пользователей нет."
        minWidth={620}
      />

      {creating && (
        <CreateUserModal
          onClose={() => setCreating(false)}
          onCreated={() => {
            setCreating(false);
            setNotice("Пользователь создан");
            void load();
          }}
        />
      )}
    </>
  );
}

function CreateUserModal({
  onClose,
  onCreated,
}: {
  onClose: () => void;
  onCreated: () => void;
}) {
  const [login, setLogin] = useState("");
  const [password, setPassword] = useState("");
  const [role, setRole] = useState<Role>("cashier");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  async function submit(event: FormEvent) {
    event.preventDefault();
    setBusy(true);
    setError(null);
    try {
      await api<User>("/users", { body: { login, password, role } });
      onCreated();
    } catch (err) {
      setError(errorText(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <Modal title="Новый пользователь" onClose={onClose}>
      <form onSubmit={submit} className="stack">
        <ErrorBanner message={error} />
        <label className="field">
          <span>Логин</span>
          <input
            className="input mono"
            value={login}
            onChange={(event) => setLogin(event.target.value)}
            autoComplete="off"
            required
            autoFocus
          />
        </label>
        <label className="field">
          <span>Пароль (от 8 символов)</span>
          <input
            className="input"
            type="password"
            value={password}
            onChange={(event) => setPassword(event.target.value)}
            autoComplete="new-password"
            minLength={8}
            required
          />
        </label>
        <label className="field">
          <span>Роль</span>
          <select
            className="select"
            value={role}
            onChange={(event) => setRole(event.target.value as Role)}
          >
            {ROLES.map((item) => (
              <option key={item} value={item}>
                {roleLabel(item)}
              </option>
            ))}
          </select>
        </label>
        <div className="form-actions">
          <button className="button button-secondary" type="button" onClick={onClose}>
            Отмена
          </button>
          <button className="button button-primary" type="submit" disabled={busy}>
            {busy ? "Создаём…" : "Создать"}
          </button>
        </div>
      </form>
    </Modal>
  );
}
