import { useCallback, useEffect, useState } from "react";
import {
  api,
  getCsrfToken,
  getDesktopToken,
  roleLabel,
  setCsrfToken,
  setDesktopToken,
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
import { Icon, ThemeToggle, Toaster } from "./components";
import { CatalogPage } from "./pages/CatalogPage";
import { LoginPage } from "./pages/LoginPage";
import { OrdersPage } from "./pages/OrdersPage";
import { SalePage } from "./pages/SalePage";
import { SettingsPage } from "./pages/SettingsPage";
import { WarehousePage } from "./pages/WarehousePage";

type PageKey = "sale" | "orders" | "catalog" | "warehouse" | "settings";

interface NavItem {
  key: PageKey;
  label: string;
  icon: string;
  roles: Me["role"][];
}

const NAV: NavItem[] = [
  { key: "sale", label: "Касса", icon: "sale", roles: ["admin", "manager", "cashier"] },
  { key: "orders", label: "Заказы", icon: "receipt", roles: ["admin", "manager", "cashier", "storekeeper"] },
  { key: "catalog", label: "Каталог", icon: "product", roles: ["admin", "manager", "cashier", "storekeeper"] },
  { key: "warehouse", label: "Склад", icon: "stock", roles: ["admin", "manager", "cashier", "storekeeper"] },
  { key: "settings", label: "Настройки", icon: "places", roles: ["admin", "manager", "cashier", "storekeeper"] },
];

const BARCODE_WIDTHS = [2, 1, 3, 1, 2, 4, 1, 1, 3, 2, 1, 4, 2, 1, 1, 3, 2, 1, 4, 1, 2, 3, 1, 2, 1, 3];

function defaultPage(role: Me["role"]): PageKey {
  return role === "cashier" ? "sale" : "warehouse";
}

export function App() {
  const [user, setUser] = useState<Me | null>(null);
  const [checking, setChecking] = useState(Boolean(getCsrfToken() || getDesktopToken()));
  const [page, setPage] = useState<PageKey>("warehouse");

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
    setDesktopToken("");
    clearOfflineUser();
    setUser(null);
  }, []);

  useEffect(() => {
    if (!getCsrfToken() && !getDesktopToken()) return;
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
      <>
        <div className="login-form-side" style={{ minHeight: "100vh" }}>
          <div className="muted">Проверяем сессию…</div>
        </div>
        <Toaster />
      </>
    );
  }

  if (!user) {
    return (
      <>
        <LoginPage onLogin={handleLogin} />
        <Toaster />
      </>
    );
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
          <span className="mono">{__APP_VERSION__}</span>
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
            <h1>СКЛАД</h1>
            <span>{title}</span>
          </div>
          <div className="topbar-user">
            <div className="user-chip">
              <span className="user-avatar">{user.login.slice(0, 2).toUpperCase()}</span>
              <div>
                <strong>{user.login}</strong>
                <span>{roleLabel(user.role)}</span>
              </div>
            </div>
            <ThemeToggle />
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
          {page === "sale" && <SalePage />}
          {page === "orders" && <OrdersPage user={user} />}
          {page === "catalog" && <CatalogPage user={user} />}
          {page === "warehouse" && <WarehousePage user={user} />}
          {page === "settings" && <SettingsPage user={user} />}
        </main>
      </div>
      <Toaster />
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
        <strong>Неотправленные операции</strong>
        <span>
          {pending.length > 0 ? `${pending.length} ждёт отправки` : "нет ожидающих"}
          {rejected.length > 0 ? ` · ${rejected.length} не отправлено` : ""}
          {typeof navigator !== "undefined" && !navigator.onLine ? " · нет связи" : ""}
        </span>
      </div>
      <div className="offline-banner-actions">
        {pending.length > 0 && (
          <button className="button button-secondary button-small" type="button" onClick={onSync}>
            Отправить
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
                <strong>{offlineKindLabel(op.kind)}</strong>{" "}
                <span className="badge badge-danger">Не отправлено</span>
                <div className="cell-sub">{op.error_detail}</div>
              </div>
              <button
                className="button button-ghost button-small"
                type="button"
                onClick={() => {
                  void discardOfflineOp(op.id).then(onRefresh);
                }}
              >
                Удалить
              </button>
            </div>
          ))}
        </div>
      )}
    </section>
  );
}

function offlineKindLabel(kind: string): string {
  if (kind === "sale") return "Продажа";
  if (kind === "order_fulfill") return "Выдача заказа";
  if (kind === "writeoff") return "Списание";
  return "Операция";
}
