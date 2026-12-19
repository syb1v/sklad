import { useCallback, useEffect, useState } from "react";
import {
  api,
  getCsrfToken,
  roleLabel,
  setCsrfToken,
  type Me,
} from "./api";
import { Icon } from "./components";
import { CatalogPage } from "./pages/CatalogPage";
import { JournalPage } from "./pages/JournalPage";
import { LoginPage } from "./pages/LoginPage";
import { PlacesPage } from "./pages/PlacesPage";
import { ReceiptPage } from "./pages/ReceiptPage";
import { SalePage } from "./pages/SalePage";
import { StockPage } from "./pages/StockPage";
import { UsersPage } from "./pages/UsersPage";
import { WriteoffPage } from "./pages/WriteoffPage";

type PageKey =
  | "stock"
  | "products"
  | "receipt"
  | "writeoff"
  | "sale"
  | "journal"
  | "places"
  | "users";

interface NavItem {
  key: PageKey;
  label: string;
  icon: string;
  roles: Me["role"][];
}

const NAV: NavItem[] = [
  { key: "stock", label: "Остатки", icon: "stock", roles: ["admin", "manager", "cashier", "storekeeper"] },
  { key: "products", label: "Товары", icon: "product", roles: ["admin", "manager", "cashier", "storekeeper"] },
  { key: "sale", label: "Продажа", icon: "sale", roles: ["admin", "manager", "cashier"] },
  { key: "receipt", label: "Приход", icon: "receipt", roles: ["admin", "manager", "storekeeper"] },
  { key: "writeoff", label: "Списание", icon: "writeoff", roles: ["admin", "manager", "storekeeper"] },
  { key: "journal", label: "Журнал", icon: "journal", roles: ["admin", "manager", "storekeeper"] },
  { key: "places", label: "Склады и кассы", icon: "places", roles: ["admin", "manager", "cashier", "storekeeper"] },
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

  const clearSession = useCallback(() => {
    setCsrfToken("");
    setUser(null);
  }, []);

  useEffect(() => {
    if (!getCsrfToken()) return;
    let cancelled = false;
    api<Me>("/auth/me")
      .then((me) => {
        if (cancelled) return;
        setUser(me);
        setPage(defaultPage(me.role));
      })
      .catch(() => {
        if (!cancelled) clearSession();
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
    setUser(me);
    setPage(defaultPage(me.role));
  }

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
          <span className="mono">{__APP_VERSION__} · M1</span>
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
          {page === "stock" && <StockPage user={user} />}
          {page === "products" && <CatalogPage user={user} />}
          {page === "sale" && <SalePage />}
          {page === "receipt" && <ReceiptPage />}
          {page === "writeoff" && <WriteoffPage />}
          {page === "journal" && <JournalPage />}
          {page === "places" && <PlacesPage user={user} />}
          {page === "users" && <UsersPage current={user} />}
        </main>
      </div>
    </div>
  );
}
