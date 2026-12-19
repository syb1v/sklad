import { useCallback, useEffect, useState } from "react";
import {
  api,
  getCsrfToken,
  roleLabel,
  setCsrfToken,
  type Me,
} from "./api";
import {
  cacheOfflineSnapshot,
  clearOfflineUser,
  discardOfflineOp,
  isNetworkError,
  listOutbox,
  onOfflineChanged,
  readOfflineUser,
  saveOfflineUser,
  syncOfflineOutbox,
  type OutboxOp,
} from "./offline";
import { Icon } from "./components";
import { ApiTokensPage } from "./pages/ApiTokensPage";
import { CatalogPage } from "./pages/CatalogPage";
import { JournalPage } from "./pages/JournalPage";
import { LoginPage } from "./pages/LoginPage";
import { OrdersPage } from "./pages/OrdersPage";
import { PlacesPage } from "./pages/PlacesPage";
import { ReceiptPage } from "./pages/ReceiptPage";
import { SalePage } from "./pages/SalePage";
import { StockPage } from "./pages/StockPage";
import { UsersPage } from "./pages/UsersPage";
import { WriteoffPage } from "./pages/WriteoffPage";

type PageKey =
  | "stock"
  | "orders"
  | "products"
  | "receipt"
  | "writeoff"
  | "sale"
  | "journal"
  | "places"
  | "api"
  | "users";

interface NavItem {
  key: PageKey;
  label: string;
  icon: string;
  roles: Me["role"][];
}

const NAV: NavItem[] = [
  { key: "stock", label: "Остатки", icon: "stock", roles: ["admin", "manager", "cashier", "storekeeper"] },
  { key: "orders", label: "Заказы", icon: "receipt", roles: ["admin", "manager", "cashier", "storekeeper"] },
  { key: "products", label: "Товары", icon: "product", roles: ["admin", "manager", "cashier", "storekeeper"] },
  { key: "sale", label: "Продажа", icon: "sale", roles: ["admin", "manager", "cashier"] },
  { key: "receipt", label: "Приход", icon: "receipt", roles: ["admin", "manager", "storekeeper"] },
  { key: "writeoff", label: "Списание", icon: "writeoff", roles: ["admin", "manager", "storekeeper"] },
  { key: "journal", label: "Журнал", icon: "journal", roles: ["admin", "manager", "storekeeper"] },
  { key: "places", label: "Склады", icon: "places", roles: ["admin", "manager", "cashier", "storekeeper"] },
  { key: "api", label: "API", icon: "journal", roles: ["admin"] },
  { key: "users", label: "Пользователи", icon: "users", roles: ["admin"] },
];

const BARCODE_WIDTHS = [2, 1, 3, 1, 2, 4, 1, 1, 3, 2, 1, 4, 2, 1, 1, 3, 2, 1, 4, 1, 2, 3, 1, 2, 1, 3];

function defaultPage(role: Me["role"]): PageKey {
  return role === "cashier" ? "sale" : "stock";
}

export function App() {
  const [user, setUser] = useState<Me | null>(null);
  const [checking, setChecking] = useState(Boolean(getCsrfToken()));
  const [page, setPage] = useState<PageKey>("stock");

  const [outbox, setOutbox] = useState<OutboxOp[]>([]);

  const refreshOutbox = useCallback(async () => {
    setOutbox(await listOutbox());
  }, []);

  const runBackgroundSync = useCallback(async () => {
    if (typeof navigator !== "undefined" && !navigator.onLine) return;
    await cacheOfflineSnapshot();
    await syncOfflineOutbox().catch(() => undefined);
    await refreshOutbox();
  }, [refreshOutbox]);

  const clearSession = useCallback(() => {
    setCsrfToken("");
    clearOfflineUser();
    setUser(null);
  }, []);

  useEffect(() => {
    if (!getCsrfToken()) return;
    let cancelled = false;
    api<Me>("/auth/me")
      .then((me) => {
        if (cancelled) return;
        saveOfflineUser(me);
        setUser(me);
        setPage(defaultPage(me.role));
      })
      .catch((error) => {
        if (cancelled) return;
        const cached = readOfflineUser<Me>();
        if (isNetworkError(error) && cached) {
          setUser(cached);
          setPage(defaultPage(cached.role));
        } else {
          clearSession();
        }
      })
      .finally(() => {
        if (!cancelled) setChecking(false);
      });
    return () => {
      cancelled = true;
    };
  }, [clearSession]);

  function handleLogin(me: Me, csrf: string) {
    setCsrfToken(csrf);
    saveOfflineUser(me);
    setUser(me);
    setPage(defaultPage(me.role));
  }

  useEffect(() => {
    if (!user) return;
    void runBackgroundSync();
    const handleOnline = () => void runBackgroundSync();
    window.addEventListener("online", handleOnline);
    const unsubscribe = onOfflineChanged(() => void refreshOutbox());
    const timer = window.setInterval(() => void refreshOutbox(), 5000);
    return () => {
      window.removeEventListener("online", handleOnline);
      unsubscribe();
      window.clearInterval(timer);
    };
  }, [user, refreshOutbox, runBackgroundSync]);

  async function logout() {
    try {
      await api<void>("/auth/logout", { method: "POST" });
    } catch {
      // Even if the session is already gone, clear the local state.
    }
    clearSession();
  }

  if (checking) {
    return (
      <div className="login-form-side" style={{ minHeight: "100vh" }}>
        <div className="muted">Проверяем сессию…</div>
      </div>
    );
  }

  if (!user) {
    return <LoginPage onLogin={handleLogin} />;
  }

  const available = NAV.filter((item) => item.roles.includes(user.role));
  const active = available.find((item) => item.key === page) ?? available[0];
  const title = active?.label ?? "СКЛАД";

  return (
    <div className="app-shell">
      <aside className="sidebar">
        <div className="sidebar-brand">
          <span className="brand-mark">С</span>
          <div>
            <strong>СКЛАД</strong>
            <span>BORYAN / учёт</span>
          </div>
        </div>
        <div className="sidebar-label">Рабочее место</div>
        <nav className="nav" aria-label="Разделы">
          {available.map((item) => (
            <button
              key={item.key}
              type="button"
              className={item.key === active?.key ? "active" : ""}
              onClick={() => setPage(item.key)}
            >
              <Icon name={item.icon} />
              {item.label}
            </button>
          ))}
        </nav>
        <div className="sidebar-foot">
          Версия
          <span className="mono">{__APP_VERSION__} · API</span>
          <div className="sidebar-barcode" aria-hidden="true">
            {BARCODE_WIDTHS.map((width, index) => (
              <span key={index} style={{ width: `${width + 1}px`, flex: "none" }} />
            ))}
          </div>
        </div>
      </aside>

      <div className="main">
        <header className="topbar">
          <div className="topbar-title">
            <h1>{title}</h1>
            <span>Локальный сервер · данные в PostgreSQL</span>
          </div>
          <div className="topbar-user">
            <div className="user-chip">
              <span className="user-avatar">{user.login.slice(0, 2).toUpperCase()}</span>
              <div>
                <strong>{user.login}</strong>
                <span>{roleLabel(user.role)}</span>
              </div>
            </div>
            <button
              className="icon-button"
              type="button"
              onClick={() => void logout()}
              aria-label="Выйти"
              title="Выйти"
            >
              <Icon name="logout" />
            </button>
          </div>
        </header>

        <main className="content">
          <OfflineQueueBanner
            ops={outbox}
            onSync={() => void runBackgroundSync()}
            onRefresh={() => void refreshOutbox()}
          />
          {page === "stock" && <StockPage user={user} />}
          {page === "orders" && <OrdersPage user={user} />}
          {page === "products" && <CatalogPage user={user} />}
          {page === "sale" && <SalePage />}
          {page === "receipt" && <ReceiptPage />}
          {page === "writeoff" && <WriteoffPage />}
          {page === "journal" && <JournalPage />}
          {page === "places" && <PlacesPage user={user} />}
          {page === "api" && <ApiTokensPage />}
          {page === "users" && <UsersPage current={user} />}
        </main>
      </div>
    </div>
  );
}


function OfflineQueueBanner({
  ops,
  onSync,
  onRefresh,
}: {
  ops: OutboxOp[];
  onSync: () => void;
  onRefresh: () => void;
}) {
  if (ops.length === 0) return null;
  const pending = ops.filter((op) => op.status === "pending");
  const rejected = ops.filter((op) => op.status === "rejected");
  return (
    <section className="offline-banner">
      <div className="offline-banner-main">
        <strong>Офлайн-очередь</strong>
        <span>
          {pending.length > 0 ? `${pending.length} ждёт синхронизации` : "нет ожидающих"}
          {rejected.length > 0 ? ` · ${rejected.length} отклонено` : ""}
          {typeof navigator !== "undefined" && !navigator.onLine ? " · сеть недоступна" : ""}
        </span>
      </div>
      <div className="offline-banner-actions">
        {pending.length > 0 && (
          <button className="button button-secondary button-small" type="button" onClick={onSync}>
            Синхронизировать
          </button>
        )}
        <button className="button button-ghost button-small" type="button" onClick={onRefresh}>
          Обновить
        </button>
      </div>
      {rejected.length > 0 && (
        <div className="offline-conflicts">
          {rejected.map((op) => (
            <div className="offline-conflict" key={op.id}>
              <div>
                <strong className="mono">{op.kind}</strong>{" "}
                <span className="badge badge-danger">{op.error_code}</span>
                <div className="cell-sub">{op.error_detail}</div>
              </div>
              <button
                className="button button-ghost button-small"
                type="button"
                onClick={() => {
                  void discardOfflineOp(op.id).then(onRefresh);
                }}
              >
                Убрать из очереди
              </button>
            </div>
          ))}
        </div>
      )}
    </section>
  );
}
